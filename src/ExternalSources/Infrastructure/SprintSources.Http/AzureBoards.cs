using System.Net;
using System.Net.Http.Headers;
using System.Net.Http.Json;
using System.Text;
using System.Text.Json;
using SourceObservation.Applications.Sprints;

namespace SprintSources.Http;

internal sealed class AzureBoards(AzureSettings settings, string pat, HttpClient client, SprintLog? log = null,
    Func<bool>? stillConfigured = null) : IAzureBoards
{
    private readonly Uri _root = settings.Root();
    private readonly string _project = Uri.EscapeDataString(settings.Project);
    private readonly string _team = Uri.EscapeDataString(settings.Team);
    private readonly AuthenticationHeaderValue _auth = new("Basic", Convert.ToBase64String(Encoding.UTF8.GetBytes(":" + pat)));
    private string IterationsPath => $"{_team}/_apis/work/teamsettings/iterations";

    public string Scope => _root.AbsoluteUri + _project;
    public bool CanWrite => settings.Mode == "Write";

    private Task<JsonElement> Send(SprintOperation operation, string path, CancellationToken token, HttpContent? body = null)
    {
        var url = new Uri(_root, $"{_project}/{path}{(path.Contains('?') ? '&' : '?')}api-version={settings.Version}");
        var request = new HttpRequestMessage(body == null ? HttpMethod.Get : HttpMethod.Post, url) { Content = body };
        request.Headers.Authorization = _auth;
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
        return iterations;
    }

    public async Task<AzureItem[]> SprintAsync(string iterationId, CancellationToken token)
    {
        if (!Guid.TryParse(iterationId, out var id)) throw new SprintFault("請指定團隊的迭代識別碼。");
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
        if (id <= 0) throw new SprintFault("單號必須是正整數。");
        var response = await Send(SprintOperation.AzureParent, $"_apis/wit/workitems/{id}?$expand=Relations", token);
        var item = ReadItem(response);
        if (item.Id != id || !TaskTemplates.IsParent(item.Type))
            throw new SprintFault("請選取此專案的 User Story 或 Bug。");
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
        return new(item, await Batch(ids, token));
    }

    private async Task<AzureItem[]> Batch(IEnumerable<int> ids, CancellationToken token)
    {
        var items = new List<AzureItem>();
        foreach (var chunk in ids.Chunk(200))
        {
            var response = await Send(SprintOperation.AzureBatch, "_apis/wit/workitemsbatch", token,
                JsonContent.Create(new { ids = chunk, errorPolicy = "Fail", fields = new[] {
                    "System.TeamProject", "System.WorkItemType", "System.Title", "System.State", "System.AssignedTo",
                    "System.IterationPath", "System.AreaPath", "System.Tags", "System.Parent" } }));
            var rows = response.At("value").Rows().Select(ReadItem).ToArray();
            if (!rows.Select(i => i.Id).Order().SequenceEqual(chunk.Order())) throw ProviderHttp.Invalid();
            items.AddRange(rows);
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
                ? fields.Positive("System.Parent") : null);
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
