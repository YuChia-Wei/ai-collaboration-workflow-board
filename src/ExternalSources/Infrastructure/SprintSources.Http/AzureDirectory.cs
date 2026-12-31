using System.Net.Http.Headers;
using System.Text;
using SourceObservation.Applications.Sprints;

namespace SprintSources.Http;

public sealed record AzureChoice(Guid Id, string Name)
{
    public override string ToString() => Name;
}

// Draft discovery uses only the entered PAT. Calendar discovery runs on explicit request with the configured connection.
public static class AzureDirectory
{
    public static Task<AzureChoice[]> LoadAsync(AzureSettings draft, string pat, Guid? project,
        SprintLog log, CancellationToken token) => ListAsync(draft, pat, project, ProviderHttp.Client, log, token);

    internal static async Task<AzureChoice[]> ListAsync(AzureSettings draft, string pat, Guid? project,
        HttpClient client, SprintLog? log, CancellationToken token, Func<bool>? configured = null)
    {
        var root = draft.CollectionRoot();
        if (pat.Length is < 1 or > 1024 || pat.Any(c => c < 33 || c > 126))
            throw new SprintFault("請輸入有效的 PAT，不含空白或換行。");
        const int size = 100;
        var auth = new AuthenticationHeaderValue("Basic", Convert.ToBase64String(Encoding.UTF8.GetBytes(":" + pat)));
        Task<System.Text.Json.JsonElement> Read(string relative, SprintOperation op)
        {
            token.ThrowIfCancellationRequested();
            if (configured?.Invoke() == false) throw new SprintFault("連線已變更，請重新整理。");
            var request = new HttpRequestMessage(HttpMethod.Get, new Uri(root, relative));
            request.Headers.Authorization = auth;
            request.Headers.Accept.ParseAdd("application/json");
            request.Headers.Add("X-TFS-FedAuthRedirect", "Suppress");
            return ProviderHttp.SendAsync(client, request, token, op, log);
        }
        if (configured != null)
        {
            draft.Root();
            var row = await Read($"_apis/projects/{Uri.EscapeDataString(draft.Project)}?api-version={draft.Version}",
                SprintOperation.AzureProjects).ConfigureAwait(false);
            if (!Guid.TryParse(row.Required("id"), out var id) || id == Guid.Empty ||
                !row.Required("name").Equals(draft.Project, StringComparison.OrdinalIgnoreCase))
                throw ProviderHttp.Invalid();
            project = id;
        }
        var operation = project == null ? SprintOperation.AzureProjects : SprintOperation.AzureTeams;
        var path = project == null ? "_apis/projects" : $"_apis/projects/{project:D}/teams";
        var entries = new List<AzureChoice>();
        var ids = new HashSet<Guid>();
        var names = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        while (entries.Count < 10000)
        {
            var page = await Read($"{path}?$top={size}&$skip={entries.Count}&api-version={draft.Version}", operation)
                .ConfigureAwait(false);
            var rows = page.At("value");
            foreach (var row in rows.Rows())
            {
                var name = row.Required("name");
                if (!Guid.TryParse(row.Required("id"), out var id) || id == Guid.Empty || !ids.Add(id) ||
                    !AzureSettings.Segment(name) || name.Trim() != name || name.Length > 512 || !names.Add(name))
                    throw ProviderHttp.Invalid();
                entries.Add(new(id, name));
            }
            if (rows.GetArrayLength() < size)
                return entries.OrderBy(item => item.Name, StringComparer.OrdinalIgnoreCase).ToArray();
            if (rows.GetArrayLength() > size) throw ProviderHttp.Invalid();
        }
        throw new SprintFault("清單過大，請改用手動輸入。");
    }
}
