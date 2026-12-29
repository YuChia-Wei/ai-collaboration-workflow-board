using SourceObservation.Applications.Sprints;

namespace SprintSources.Http;

// Both processes read this same synthetic project. No HTTP client or token is constructed in mock mode.
internal sealed class SampleAzure(SprintProfile profile) : IAzureBoards
{
    private const string FileName = "azure.mock.json";
    private const string Current = @"澄河\Sprint 24";
    private const string Next = @"澄河\Sprint 25";
    private const string Area = @"澄河\預約服務";
    private static readonly Iteration[] Iterations =
    [
        new("22222222-2222-2222-2222-222222222224", "Sprint 24", Current, true),
        new("22222222-2222-2222-2222-222222222225", "Sprint 25", Next, false)
    ];
    private static readonly AzureItem[] Seed =
    [
        new(101, 3, "User Story", "查詢可預約的時段", "Active", "alex@example.test", Current, Area),
        new(102, 2, "Bug", "取消預約後仍占用名額", "New", "sam@example.test", Current, Area),
        new(103, 5, "User Story", "寄送預約確認通知", "Resolved", "alex@example.test", Current, Area),
        new(104, 1, "User Story", "匯出每日預約清單", "New", "", Next, Area),
        new(201, 2, "Task", "[BE] 開發", "Closed", "alex@example.test", Current, Area, "BE", 103),
        new(202, 1, "Task", "[FE] 時段選擇器", "Active", "lee@example.test", Current, Area, "FE", 101)
    ];

    public string Scope => "mock://澄河/預約服務";
    public bool CanWrite => true;
    private AzureItem[] All() => profile.Read<AzureItem[]>(FileName) ?? [.. Seed];

    public Task<Iteration[]> IterationsAsync(CancellationToken token) => Task.FromResult(Iterations.ToArray());

    public Task<AzureItem[]> SprintAsync(string iterationId, CancellationToken token)
    {
        var sprint = Iterations.SingleOrDefault(i => i.Id == iterationId) ?? throw new SprintFault("查無此迭代。");
        var all = All();
        var rows = all.Where(i => i.Iteration == sprint.Path).ToArray();
        var parents = rows.Select(c => c.Parent).ToHashSet();
        return Task.FromResult(rows.Union(all.Where(p => parents.Contains(p.Id))).ToArray());
    }

    public Task<AzureParent> ParentAsync(int id, CancellationToken token)
    {
        var all = All();
        var parent = all.SingleOrDefault(r => r.Id == id && TaskTemplates.IsParent(r.Type))
            ?? throw new SprintFault("查無這張 User Story 或 Bug。請試用 #101 或 #102。");
        return Task.FromResult(new AzureParent(parent, all.Where(c => c.Parent == id).ToArray()));
    }

    public Task ValidateAsync(int parentId, TaskFields task, CancellationToken token)
    {
        if (!Iterations.Any(i => i.Path == task.Iteration)) throw new SprintFault("模擬資料中沒有這個迭代。");
        return Task.CompletedTask;
    }

    public Task<int> CreateAsync(int parentId, TaskFields task, CancellationToken token)
    {
        var all = All();
        int id = all.Max(r => r.Id) + 1;
        var child = new AzureItem(id, 1, "Task", task.Title, "New", task.AssignedTo, task.Iteration, task.Area, task.Tags, parentId);
        profile.Write<AzureItem[]>(FileName, [.. all, child]);
        return Task.FromResult(id);
    }
}

internal sealed class SampleGitHub : IGitHubBoards
{
    public Task<GitHubBoard> ReadAsync(CancellationToken token) => Task.FromResult(new GitHubBoard(
        "demo/reservations", "澄河 · 預約平台", [
            new("I_11", 11, "調整預約頁時區", "open", "alex", "In Progress", "Sprint 24", "", true),
            new("I_12", 12, "匯出預約清單", "open", "lee", "Todo", "Sprint 25", "", true),
            new("I_13", 13, "顯示無障礙場地說明", "closed", "sam", "Done", "Sprint 24", "", true),
            new("I_14", 14, "補充取消預約說明", "open", "", null, null, "", false)
        ], false));
}
