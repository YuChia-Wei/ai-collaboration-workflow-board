using System.Net.Http.Json;
using SourceObservation.Applications.Sprints;

namespace SprintSources.Http;

internal sealed partial class AzureBoards
{
    private const string TooMany = "查詢超過 10,000 張，請改用單號查詢。";

    public Task<AzureItem[]> PortfolioAsync(CancellationToken token) =>
        QueryAsync("[System.WorkItemType] IN ('Epic', 'Feature')", null, token);

    private async Task<AzureItem[]> ProjectSprintAsync(Guid id, CancellationToken token)
    {
        var path = _known.FirstOrDefault(it => it.Id == id.ToString())?.Path;
        if (string.IsNullOrWhiteSpace(path))
        {
            var detail = await Send(SprintOperation.AzureIterations, $"{IterationsPath}/{id}", token);
            if (!Guid.TryParse(detail.Required("id"), out var actual) || actual != id) throw ProviderHttp.Invalid();
            path = detail.Required("path");
        }
        // Use a double-quoted WIQL literal. Local filter text never enters the request.
        var parts = path.Split('\\');
        if (path.Length > 4096 || path.Contains('"') || path.Any(char.IsControl) ||
            parts.Any(string.IsNullOrWhiteSpace) || !parts[0].Equals(settings.Project, StringComparison.OrdinalIgnoreCase))
            throw new SprintFault("迭代路徑無效或屬於其他專案。");
        return await QueryAsync($"[System.IterationPath] = \"{path}\"", path, token);
    }

    private async Task<AzureItem[]> QueryAsync(string clause, string? iteration, CancellationToken token)
    {
        var query = $"SELECT [System.Id] FROM WorkItems WHERE [System.TeamProject] = @project AND {clause}";
        var response = await Send(SprintOperation.AzureQuery, "_apis/wit/wiql?$top=10001", token,
            JsonContent.Create(new { query }));
        var ids = new HashSet<int>();
        foreach (var item in response.At("workItems").Rows())
        {
            if (!ids.Add(item.Positive())) throw ProviderHttp.Invalid();
            if (ids.Count > 10000) throw new SprintFault(TooMany);
        }
        var page = await Batch(ids, token);
        if (iteration == null)
        {
            if (page.Any(i => i.Type is not ("Epic" or "Feature"))) throw ProviderHttp.Invalid();
            return page;
        }
        if (page.Any(i => !iteration.Equals(i.Iteration, StringComparison.OrdinalIgnoreCase)))
            throw new SprintFault("迭代項目已變更，請重新整理。");
        // Task → Story/Bug → Feature → Epic. Never issue a request for each row.
        var items = page.ToList();
        for (int depth = 0; depth < 3; depth++)
        {
            var parents = page.Select(i => i.Parent).OfType<int>().Where(ids.Add).ToArray();
            if (parents.Length == 0) break;
            if (ids.Count > 10000) throw new SprintFault(TooMany);
            page = await Batch(parents, token, context: true);
            items.AddRange(page);
        }
        return [.. items];
    }
}
