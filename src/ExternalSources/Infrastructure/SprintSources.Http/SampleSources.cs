using SourceObservation.Applications.Sprints;

namespace SprintSources.Http;

// Both processes read this same synthetic project. No HTTP client or token is constructed in mock mode.
internal sealed class SampleAzure(SprintProfile profile) : IAzureSprintBoard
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
        new(101, 3, "User Story", "查詢可預約的時段", "Active", "alex@example.test", Current, Area, Parent: 91, AssignedName: "陳小明"),
        new(102, 2, "Bug", "取消預約後仍占用名額", "New", "sam@example.test", Current, Area),
        new(103, 5, "User Story", "寄送預約確認通知", "Resolved", "alex@example.test", Current, Area, AssignedName: "陳小明"),
        new(104, 1, "User Story", "匯出每日預約清單", "New", "", Next, Area),
        new(201, 2, "Task", "[BE] 開發", "Closed", "alex@example.test", Current, @"澄河\通知服務", "BE", 103, "陳小明"),
        new(202, 1, "Task", "[FE] 時段選擇器", "Active", "lee@example.test", Current, @"澄河\預約服務\前端", "FE", 101),
        new(90, 1, "Epic", "線上預約體驗", "Active", "", "澄河", Area),
        new(91, 1, "Feature", "時段管理", "Active", "alex@example.test", "澄河", Area, Parent: 90, AssignedName: "陳小明")
    ];

    public string Scope => "mock://澄河/預約服務";
    public bool CanWrite => true;
    private AzureItem[] All() => profile.Read<AzureItem[]>(FileName) ?? [.. Seed];

    public Task<Iteration[]> IterationsAsync(CancellationToken token) => Task.FromResult(Iterations.ToArray());

    public Task<AzureItem[]> SprintAsync(string iterationId, CancellationToken token)
    {
        var sprint = Iterations.SingleOrDefault(i => i.Id == iterationId) ?? throw new SprintFault("查無此迭代。");
        var all = All();
        var selected = all.Where(i => i.Iteration == sprint.Path).Select(i => i.Id).ToHashSet();
        for (int depth = 0; depth < 3; depth++)
            selected.UnionWith(all.Where(i => selected.Contains(i.Id) && i.Parent.HasValue).Select(i => i.Parent!.Value).ToArray());
        return Task.FromResult(all.Where(i => selected.Contains(i.Id)).ToArray());
    }

    public Task<AzureItem[]> PortfolioAsync(CancellationToken token) =>
        Task.FromResult(All().Where(i => i.Type is "Epic" or "Feature").ToArray());

    public async Task<AzureParent> ParentAsync(int id, CancellationToken token)
    {
        var found = await InspectAsync(id, token);
        if (!TaskTemplates.IsParent(found.Item.Type)) throw new SprintFault("請選取此專案的 User Story 或 Bug。");
        return found;
    }

    public Task<AzureParent> InspectAsync(int id, CancellationToken token)
    {
        var all = All();
        var parent = all.SingleOrDefault(r => r.Id == id)
            ?? throw new SprintFault("查無此工作項目。模擬可試 #90、#91、#101 或 #102。");
        return Task.FromResult(new AzureParent(parent, all.Where(c => c.Parent == id).ToArray()));
    }

    public async Task<AzureCard> CardAsync(int id, CancellationToken token)
    {
        var parent = await InspectAsync(id, token);
        var description = id switch
        {
            90 => "從查詢空位、完成預約到取消，讓顧客隨時掌握名額。",
            91 => "依日期顯示營業時段，並在預約異動時更新剩餘名額。",
            101 => "顧客選擇日期後，可以查看當天可預約的時段與剩餘名額。",
            102 => "取消已成立的預約後，時段清單仍顯示額滿。",
            103 => "預約成立時寄出日期、時段與取消連結。",
            104 => "提供櫃台人員下載指定日期的預約明細。",
            201 => "在預約成立的交易完成後，排入寄送通知的工作。",
            202 => "依本地時間排列時段，額滿時停用選取並加上文字提示。",
            _ => ""
        };
        return new(parent, description, id == 102 ? "預約最後一席，再取消預約。重新開啟同一天的時段清單。" : "",
            id == 101 ? "時段依時間排序。額滿的時段不可選取，並顯示「已額滿」。" : "");
    }

    public async Task<CommentPage> CommentsAsync(int id, string? cursor, CancellationToken token)
    {
        await InspectAsync(id, token);
        AzureComment[] comments = id switch
        {
            101 or 202 => [new("李小華", "2026-09-18T06:30:00Z", "已補上額滿提示。請再確認無可用時段的畫面。"),
                new("陳小明", "2026-09-18T01:05:00Z", "查詢已回傳剩餘名額，前端可以直接使用。")],
            102 => [new("王小安", "2026-09-17T08:10:00Z", "重新整理後仍可重現，請一併檢查取消時的快取更新。")],
            _ => []
        };
        return new(comments, null);
    }

    public Task<string[]> StatesAsync(string type, CancellationToken token) =>
        Task.FromResult<string[]>(["New", "Active", "Resolved", "Closed"]);

    public async Task MoveAsync(AzureItem before, SprintMove move, CancellationToken token)
    {
        token.ThrowIfCancellationRequested();
        var items = All().ToList();
        int original = items.FindIndex(i => i.Id == before.Id);
        SprintMoves.Check(before, items.FirstOrDefault(i => i.Id == before.Id));
        SprintMoves.Validate(before, move);
        var card = items[original] with { Revision = checked(before.Revision + 1) };
        int destination = original;
        switch (move)
        {
            case SetState target when (await StatesAsync(before.Type, token)).Contains(target.State):
                card = card with { State = target.State };
                break;
            case SetIteration target when Iterations.Contains(target.Iteration):
                card = card with { Iteration = target.Iteration.Path };
                break;
            case SetParent target:
                if (target.Target is { } parent) SprintMoves.Check(parent, items.FirstOrDefault(i => i.Id == parent.Id));
                card = card with { Parent = target.Target?.Id };
                break;
            case SetOrder order when Iterations.Contains(order.Iteration):
                SprintMoves.Position(before, order, [.. items]);
                destination = items.FindIndex(i => i.Id == order.Neighbor.Id) + (order.After ? 1 : 0);
                if (destination > original) destination--;
                break;
            default: throw new SprintFault("找不到移動目標，請重新整理。");
        }
        items.RemoveAt(original);
        items.Insert(destination, card);
        profile.Write(FileName, items.ToArray());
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
