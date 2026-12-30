using System.Net;
using System.Net.Http.Headers;
using System.Net.Http.Json;
using System.Text;
using System.Text.Json;
using SourceObservation.Applications.Sprints;

namespace SprintSources.Http;

internal sealed partial class AzureBoards(AzureSettings settings, string pat, HttpClient client, SprintLog? log = null,
    Func<bool>? stillConfigured = null, bool projectQuery = false, Func<string>? sessionPat = null) : IAzureSprintBoard
{
    private readonly Uri _root = settings.Root();
    private readonly string _project = Uri.EscapeDataString(settings.Project);
    private readonly string _team = Uri.EscapeDataString(settings.Team);
    private readonly AuthenticationHeaderValue? _auth = sessionPat == null ? Basic(pat) : null;
    private static AuthenticationHeaderValue Basic(string value) => new("Basic", Convert.ToBase64String(Encoding.UTF8.GetBytes(":" + value)));
    private string IterationsPath => (_team.Length == 0 ? "" : _team + "/") + "_apis/work/teamsettings/iterations";

    private Iteration[] _known = [];
    public string Scope => _root.AbsoluteUri + _project;
    public bool CanWrite => settings.Mode == "Write";

    private Task<JsonElement> Send(SprintOperation operation, string path, CancellationToken token, HttpContent? body = null, string? version = null, HttpMethod? method = null)
    {
        if (stillConfigured?.Invoke() == false) throw new SprintFault("連線已變更，請重新整理。");
        var url = new Uri(_root, $"{_project}/{path}{(path.Contains('?') ? '&' : '?')}api-version={version ?? settings.Version}");
        var request = new HttpRequestMessage(method ?? (body == null ? HttpMethod.Get : HttpMethod.Post), url) { Content = body };
        request.Headers.Authorization = _auth ?? Basic(sessionPat!());
        request.Headers.Accept.ParseAdd("application/json");
        request.Headers.Add("X-TFS-FedAuthRedirect", "Suppress");
        return ProviderHttp.SendAsync(client, request, token, operation, log);
    }

    public async Task<Iteration[]> IterationsAsync(CancellationToken token)
    {
        static JsonElement.ArrayEnumerator List(JsonElement json) =>
            (json.At("value").ValueKind == JsonValueKind.Undefined ? json.At("values") : json.At("value")).Rows();
        static string Id(JsonElement row) =>
            Guid.TryParse(row.Required("id"), out var id) ? id.ToString() : throw ProviderHttp.Invalid();
        var response = await Send(SprintOperation.AzureIterations, IterationsPath, token);
        var today = DateOnly.FromDateTime(DateTime.Today);
        var needCurrent = false;
        var iterations = List(response).Select(row =>
        {
            var attributes = row.At("attributes");
            var start = attributes.Text("startDate");
            var finish = attributes.Text("finishDate");
            var timeframe = attributes.Text("timeFrame");
            needCurrent |= timeframe == "";
            var current = timeframe.Equals("current", StringComparison.OrdinalIgnoreCase) ||
                (timeframe == "" && start.Length >= 10 && finish.Length >= 10 &&
                 DateOnly.TryParseExact(start[..10], "yyyy-MM-dd", out var from) &&
                 DateOnly.TryParseExact(finish[..10], "yyyy-MM-dd", out var to) &&
                 from <= today && today <= to);
            return new Iteration(Id(row), row.Required("name"), row.Text("path"), current, start, finish);
        }).ToArray();

        // Some Server responses contain only a shallow iteration reference. Do not guess a
        // nested path from the display name or make one extra request per historical sprint.
        if (needCurrent && !iterations.Any(i => i.Current))
        {
            var filtered = await Send(SprintOperation.AzureIterations, IterationsPath + "?$timeframe=current", token);
            var ids = List(filtered).Select(Id).ToHashSet();
            for (int i = 0; i < iterations.Length; i++)
                if (ids.Contains(iterations[i].Id)) iterations[i] = iterations[i] with { Current = true };
        }
        int currentIndex = Array.FindIndex(iterations, i => i.Current);
        if (currentIndex >= 0 && string.IsNullOrWhiteSpace(iterations[currentIndex].Path))
        {
            var current = iterations[currentIndex];
            var detail = await Send(SprintOperation.AzureIterations, $"{IterationsPath}/{current.Id}", token);
            if (Id(detail) != current.Id) throw ProviderHttp.Invalid();
            iterations[currentIndex] = current with { Path = detail.Required("path") };
        }
        _known = iterations;
        return iterations;
    }

    public async Task<AzureItem[]> SprintAsync(string iterationId, CancellationToken token)
    {
        if (!Guid.TryParse(iterationId, out var id)) throw new SprintFault("請指定迭代識別碼。");
        if (_team.Length == 0 || projectQuery) return await ProjectSprintAsync(id, token);
        var response = await Send(SprintOperation.AzureSprint, $"{IterationsPath}/{id}/workitems", token);
        var ids = new HashSet<int>();
        var parents = new Dictionary<int, int>();
        foreach (var relation in response.At("workItemRelations").Rows())
        {
            int target = relation.At("target").Positive();
            ids.Add(target);
            if (relation.At("source").ValueKind != JsonValueKind.Object) continue;
            int parent = relation.At("source").Positive();
            ids.Add(parent);
            if (relation.Text("rel") == "System.LinkTypes.Hierarchy-Forward") parents[target] = parent;
        }
        if (ids.Count > 10000) throw new SprintFault("此迭代超過 10,000 張，請改用單號查詢。");
        var items = await Batch(ids, token);
        return items.Select(row => row.Parent == null && parents.TryGetValue(row.Id, out int p)
            ? row with { Parent = p } : row).ToArray();
    }

    public async Task<AzureParent> ParentAsync(int id, CancellationToken token)
    {
        var result = await InspectAsync(id, token);
        if (!TaskTemplates.IsParent(result.Item.Type)) throw new SprintFault("請選取此專案的 User Story 或 Bug。");
        return result;
    }

    public async Task<AzureParent> InspectAsync(int id, CancellationToken token) =>
        (await CardAsync(id, token)).Parent;

    public async Task<AzureCard> CardAsync(int id, CancellationToken token)
    {
        if (id <= 0) throw new SprintFault("單號必須是正整數。");
        var response = await Send(SprintOperation.AzureParent, $"_apis/wit/workitems/{id}?$expand=Relations", token);
        var item = ReadItem(response);
        if (item.Id != id) throw ProviderHttp.Invalid();
        var links = response.At("relations");
        var ids = new HashSet<int>();
        if (links.ValueKind is not (JsonValueKind.Null or JsonValueKind.Undefined))
        {
            foreach (var link in links.Rows().Where(l => l.Text("rel") == "System.LinkTypes.Hierarchy-Forward"))
            {
                // Use only the numeric ID. Never dereference a provider-supplied URL with our credential.
                if (!Uri.TryCreate(link.Required("url"), UriKind.Absolute, out var url) ||
                    !int.TryParse(url.Segments.LastOrDefault()?.TrimEnd('/'), out int child) || child <= 0)
                    throw ProviderHttp.Invalid();
                ids.Add(child);
            }
        }
        if (ids.Count > 2000) throw new SprintFault("此父項超過 2,000 個子項，無法完整核對，已停止開單。");
        var parent = new AzureParent(item, await Batch(ids, token, context: !TaskTemplates.IsParent(item.Type)));
        var fields = response.At("fields");
        return new(parent, PlainText(fields.Text("System.Description")),
            PlainText(fields.Text("Microsoft.VSTS.TCM.ReproSteps")),
            PlainText(fields.Text("Microsoft.VSTS.Common.AcceptanceCriteria")));
    }

    private async Task<AzureItem[]> Batch(IEnumerable<int> ids, CancellationToken token, bool context = false)
    {
        var items = new List<AzureItem>();
        long textSize = 0;
        foreach (var chunk in ids.Chunk(200))
        {
            var response = await Send(SprintOperation.AzureBatch, "_apis/wit/workitemsbatch", token,
                JsonContent.Create(new { ids = chunk, errorPolicy = context ? "Omit" : "Fail", fields = new[] {
                    "System.TeamProject", "System.WorkItemType", "System.Title", "System.State", "System.AssignedTo",
                    "System.IterationPath", "System.AreaPath", "System.Tags", "System.Parent" } }));
            // Only optional context may omit rows. Task duplicate checks require every child.
            var missing = chunk.ToHashSet();
            foreach (var row in response.At("value").Rows())
            {
                if (!missing.Remove(row.Positive())) throw ProviderHttp.Invalid();
                if (context && !settings.Project.Equals(row.At("fields").Required("System.TeamProject"), StringComparison.OrdinalIgnoreCase)) continue;
                var item = ReadItem(row);
                textSize += item.Title.Length + item.Area.Length + item.Iteration.Length + item.Tags.Length +
                    item.AssignedTo.Length + (item.AssignedName?.Length ?? 0) + item.State.Length + item.Type.Length;
                if (textSize > 8 * 1024 * 1024) throw new SprintFault("資料過大，請使用單號查詢。");
                items.Add(item);
            }
            if (!context && missing.Count != 0) throw ProviderHttp.Invalid();
        }
        return items.ToArray();
    }

    private AzureItem ReadItem(JsonElement row)
    {
        var fields = row.At("fields");
        if (!settings.Project.Equals(fields.Required("System.TeamProject"), StringComparison.OrdinalIgnoreCase))
            throw new SprintFault("讀到其他專案的項目，請確認專案名稱及父子關聯。");
        var assigned = fields.At("System.AssignedTo");
        var person = assigned.Text("uniqueName");
        if (person == "") person = assigned.Text("displayName");
        if (person == "") person = fields.Text("System.AssignedTo");
        return new(row.Positive(), row.Positive("rev"), fields.Required("System.WorkItemType"),
            fields.Required("System.Title"), fields.Required("System.State"), person,
            fields.Required("System.IterationPath"), fields.Required("System.AreaPath"),
            fields.Text("System.Tags"), fields.At("System.Parent").ValueKind == JsonValueKind.Number
                ? fields.Positive("System.Parent") : null, assigned.Text("displayName") is { Length: > 0 } display ? display : null);
    }

    public async Task ValidateAsync(int parentId, TaskFields task, CancellationToken token)
    {
        var result = await PostTask(parentId, task, true, token);
        if (result.At("fields").Text("System.WorkItemType") != "Task") throw ProviderHttp.Invalid();
    }

    public async Task<int> CreateAsync(int parentId, TaskFields task, CancellationToken token)
    {
        var result = await PostTask(parentId, task, false, token);
        try { return result.Positive(); }
        catch (SprintFault error)
        {
            log?.Record(SprintOperation.AzureMissingTaskId, error: error);
            throw new SprintFault("來源沒有回傳 Task 編號，請先核對子項。", true);
        }
    }

    private Task<JsonElement> PostTask(int parentId, TaskFields task, bool validate, CancellationToken token)
    {
        if (!CanWrite || stillConfigured?.Invoke() == false) throw new SprintFault("Azure DevOps 連線已變更或為唯讀，請重新整理。");
        var operations = new List<object>();
        void Add(string field, object? value)
        {
            if (value == null || value is string text && string.IsNullOrWhiteSpace(text)) return;
            operations.Add(new { op = "add", path = "/fields/" + field, value });
        }
        Add("System.Title", task.Title);
        Add("System.AssignedTo", task.AssignedTo);
        Add("System.IterationPath", task.Iteration);
        Add("System.AreaPath", task.Area);
        Add("System.Tags", task.Tags);
        Add("Microsoft.VSTS.Scheduling.RemainingWork", task.RemainingWork);
        Add("Microsoft.VSTS.Common.Activity", task.Activity);
        Add("System.Description", WebUtility.HtmlEncode(task.Description)?.ReplaceLineEndings("<br>"));
        operations.Add(new
        {
            op = "add", path = "/relations/-",
            value = new { rel = "System.LinkTypes.Hierarchy-Reverse", url = new Uri(_root, $"_apis/wit/workItems/{parentId}").AbsoluteUri }
        });
        var content = new StringContent(JsonSerializer.Serialize(operations), Encoding.UTF8, "application/json-patch+json");
        return Send(validate ? SprintOperation.AzureValidate : SprintOperation.AzureCreate,
            "_apis/wit/workitems/$Task" + (validate ? "?validateOnly=true" : ""), token, content);
    }
}
