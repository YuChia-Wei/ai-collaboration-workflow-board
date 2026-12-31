using System.Net.Http.Headers;
using System.Net.Http.Json;
using System.Text.Json;
using SourceObservation.Applications.Sprints;

namespace SprintSources.Http;

internal sealed class GitHubBoards(GitHubSettings settings, string pat, HttpClient client, SprintLog? log = null,
    Func<bool>? stillConfigured = null) : IGitHubBoards
{
    private const int PageLimit = 20;
    private const string Query = """
        query SprintItems($login:String!, $number:Int!, $after:String, $status:String!, $iteration:String!) {
          owner: OWNER_TYPE(login:$login) {
            projectV2(number:$number) {
              title
              items(first:100, after:$after) {
                pageInfo { hasNextPage endCursor }
                nodes {
                  content { ... on Issue { id } }
                  status: fieldValueByName(name:$status) { ... on ProjectV2ItemFieldSingleSelectValue { name } }
                  sprint: fieldValueByName(name:$iteration) { ... on ProjectV2ItemFieldIterationValue { title } }
                }
              }
            }
          }
        }
        """;

    private Task<JsonElement> Send(string path, CancellationToken token, object? query = null)
    {
        if (stillConfigured?.Invoke() == false) throw new SprintFault("GitHub 連線已變更，請重新整理。");
        var request = new HttpRequestMessage(query == null ? HttpMethod.Get : HttpMethod.Post, "https://api.github.com/" + path);
        request.Headers.UserAgent.ParseAdd("WorkflowBoard/1.0");
        request.Headers.Authorization = new AuthenticationHeaderValue("Bearer", pat);
        request.Headers.Accept.ParseAdd("application/vnd.github+json");
        if (query != null) request.Content = JsonContent.Create(query);
        else request.Headers.Add("X-GitHub-Api-Version", "2022-11-28");
        return ProviderHttp.SendAsync(client, request, token,
            query == null ? SprintOperation.GitHubIssues : SprintOperation.GitHubProject, log);
    }

    public async Task<GitHubBoard> ReadAsync(CancellationToken token)
    {
        var (kind, login, number) = settings.Check();
        var issues = new Dictionary<string, GitHubIssue>();
        var partial = false;
        for (int page = 1; page <= PageLimit; page++)
        {
            try
            {
                var response = await Send($"repos/{settings.Repository}/issues?state=all&per_page=100&page={page}", token);
                foreach (var row in response.Rows())
                {
                    if (row.At("pull_request").ValueKind != JsonValueKind.Undefined) continue;
                    var id = row.Required("node_id");
                    var n = row.Positive("number");
                    var assignees = string.Join(", ", row.At("assignees").Rows().Select(p => p.Required("login")));
                    issues[id] = new(id, n, row.Required("title"), row.Required("state"), assignees,
                        null, null, $"https://github.com/{settings.Repository}/issues/{n}", false);
                }
                if (response.GetArrayLength() < 100) break;
                if (page == PageLimit) partial = true;
            }
            catch (SprintFault) when (page > 1) { partial = true; break; }
        }

        string? project = null;
        if (kind != null)
        {
            string? after = null;
            for (int page = 1; page <= PageLimit; page++)
            {
                try
                {
                    var response = await Send("graphql", token, new
                    {
                        query = Query.Replace("OWNER_TYPE", kind),
                        variables = new { login, number, after, status = settings.StatusField, iteration = settings.IterationField }
                    });
                    if (response.At("errors").ValueKind == JsonValueKind.Array && response.At("errors").GetArrayLength() != 0)
                        throw new SprintFault("請檢查 GitHub Project 網址和 Projects 讀取權限。");
                    var data = response.At("data").At("owner").At("projectV2");
                    project = data.Required("title");
                    var items = data.At("items");
                    foreach (var row in items.At("nodes").Rows())
                    {
                        var id = row.At("content").Text("id");
                        if (!issues.TryGetValue(id, out var issue)) continue;
                        issues[id] = issue with
                        {
                            InProject = true, ProjectStatus = row.At("status").Text("name"),
                            Iteration = row.At("sprint").Text("title")
                        };
                    }
                    var paging = items.At("pageInfo");
                    if (paging.At("hasNextPage").ValueKind == JsonValueKind.False) break;
                    if (paging.At("hasNextPage").ValueKind != JsonValueKind.True) throw ProviderHttp.Invalid();
                    after = paging.Required("endCursor");
                    if (page == PageLimit) partial = true;
                }
                catch (SprintFault) when (page > 1) { partial = true; break; }
            }
        }
        return new(settings.Repository, project, issues.Values.ToArray(), partial);
    }
}
