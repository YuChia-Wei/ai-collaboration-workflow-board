using System.Text.Json.Nodes;
using Avalonia.Controls;
using SourceObservation.Domains;

namespace WorkflowBoard.Desktop;

internal sealed class WorkflowPage(DesktopWorkspace workspace, Guid productId, Action<string, bool> notify)
    : FeaturePage(workspace, productId, notify)
{
    private string? _workflow;
    private string? _task;

    protected override async Task ReloadAsync()
    {
        var (all, catalog, sources) = await Workspace.RunAsync(storage =>
        {
            var flows = storage.Collaboration.Overview(Product)["items"]!.AsArray().OfType<JsonObject>()
                .OrderByDescending(flow => (string?)flow["updated_at"], StringComparer.Ordinal).ToArray();
            var observations = storage.Catalog.Read(Product);
            var items = storage.Backlog.Get(Product).Items
                .Select(card => new WorkSource(card.Title, card.Id.ToString(), card.SourceVersion))
                .Concat(observations.Pbis.Select(p => new WorkSource(p.Title, p.IssueId, p.SourceVersion, p.RepositoryId)))
                .ToArray();
            return (flows, observations, items);
        });

        var buttons = Row(ButtonFor("新增工作流", () => CreateFlow(sources), true),
            ButtonFor($"外部觀察  ·  {catalog.Pbis.Count}", () => Observations(catalog)));
        if (all.Length == 0)
        {
            Show("尚未建立工作流", Card(Title("從工作目標開始"), Body("建立工作流後，可關聯本機卡片或外部觀察，再規劃任務、紀錄進度與結果。"), buttons));
            return;
        }

        var index = Math.Max(0, Array.FindIndex(all, item => (string?)item["workflow_id"] == _workflow));
        var flow = all[index];
        _workflow = (string)flow["workflow_id"]!;
        var picker = Choice(all.Select(item => $"{Status((string?)item["status"])}  ·  {item["title"]}  /  {Short((string)item["workflow_id"]!)}").ToArray(), index);
        buttons.Children.Insert(0, Navigate("開啟選定工作流", () =>
        {
            _workflow = (string)all[picker.SelectedIndex]["workflow_id"]!;
            _task = null;
            return ReloadAsync();
        }));
        var revision = RevisionOf(flow);
        var id = _workflow;
        var (detail, task, report) = await Workspace.RunAsync(storage =>
        {
            var data = WorkflowOperations.Detail(storage.Collaboration, Product, id, revision);
            var selected = data.Tasks.FirstOrDefault(t => (string?)t["id"] == _task)
                ?? data.Tasks.FirstOrDefault(t => (string?)t["status"] != "completed") ?? data.Tasks.FirstOrDefault();
            var report = selected is null ? null : WorkflowOperations.TaskDetail(storage.Collaboration, Product, id, revision, selected);
            return (data, selected, report);
        });
        var status = (string)flow["status"]!;
        var goal = (string)flow["goal"]!;
        var header = Card(Field("工作流", picker), buttons, Title((string)flow["title"]!), Body(goal),
            Note($"{Status(status)}  ·  修訂 {revision}  ·  更新於 {LocalTime((string?)flow["updated_at"])}"));
        var sections = new List<Control> { header };
        if (task is not null)
            sections.Add(TaskPanel(id, revision, status, detail.Tasks, task, report!));
        sections.Add(Lifecycle(id, revision, status, goal, detail));
        sections.Add(Links(id, revision, flow, sources));
        Show($"共 {all.Length} 個工作流  ·  目前任務 {detail.Tasks.Count(t => (string?)t["status"] == "completed")} / {detail.Tasks.Count} 已完成",
            sections.ToArray());
    }

    private void CreateFlow(WorkSource[] sources)
    {
        var title = Input("例如，確認新版排班");
        var goal = Input("描述預期成果", lines: 2);
        var choices = Multiple(sources);
        var id = NewId();
        Show("新增工作流", Card(Title("目標與範圍"), Field("工作流名稱", title), Field("目標", goal),
            sources.Length == 0 ? Note("尚無來源，之後仍可加入需求。") : Field("關聯需求（選填，可點選多項，最多 30 項）", choices),
            Row(ActionButton("建立工作流", () => SaveAsync(WorkflowOperations.Links(id, 0,
                Selected<WorkSource>(choices, optional: true), Required(title, "名稱"), Required(goal, "目標")),
                () => { _workflow = id; _task = null; }), true), ActionButton("取消", ReloadAsync))));
    }

    private Control Links(string id, long revision, JsonObject flow, WorkSource[] sources)
    {
        var linked = flow["pbis"]!.AsArray().OfType<JsonObject>().Select(WorkSource.FromLink).ToArray();
        var keys = linked.Select(s => (s.Repository, s.Id)).ToHashSet();
        var available = sources.Where(s => !keys.Contains((s.Repository, s.Id))).ToArray();
        var panel = Stack(Title($"已關聯需求  ·  {linked.Length}"),
            Note("這裡保留關聯當下的標題與版本。來源更新後，請解除關聯再加入新版。"));
        if (linked.Length > 0)
        {
            var remove = Multiple(linked);
            panel.Children.Add(Field("選取要解除的關聯（可多選）", remove));
            panel.Children.Add(ActionButton("解除所選關聯", () =>
                SaveAsync(WorkflowOperations.Links(id, revision, Selected<WorkSource>(remove), remove: true))));
        }
        if (available.Length > 0)
        {
            var add = Multiple(available);
            panel.Children.Add(Field("可加入的需求（可多選）", add));
            panel.Children.Add(ActionButton("加入所選需求", () => SaveAsync(WorkflowOperations.Links(id, revision, Selected<WorkSource>(add)))));
        }
        else if (linked.Length == 0) panel.Children.Add(Note("請先新增本機卡片或登錄外部觀察。"));
        panel.Children.Add(ButtonFor("查看關聯歷程", () => LinkHistory(flow)));
        return Card(panel);
    }

    private void LinkHistory(JsonObject flow)
    {
        var sections = new List<Control> { ActionButton("返回工作流", ReloadAsync) };
        foreach (var item in flow["history"]!.AsArray().OfType<JsonObject>().Reverse())
        {
            var action = (string?)item["action"] switch { "linked" => "加入", "unlinked" => "解除", _ => "建立工作流" };
            var sources = item["pbis"]!.AsArray().OfType<JsonObject>().Select(WorkSource.FromLink);
            sections.Add(Card(Title($"{action}  ·  修訂 {item["revision"]}"), Note(LocalTime((string?)item["at"])),
                Body(string.Join("\n", sources))));
        }
        Show($"{flow["title"]}  /  關聯歷程", sections.ToArray());
    }

    private Control Lifecycle(string id, long revision, string status, string goal, WorkflowDetail detail)
    {
        if (status == "draft" && detail.Header["plan"] is null)
        {
            var titles = Input("每行一項，最多 20 項", lines: 3);
            var criterion = Input("每項任務都必須達成的條件，例如，測試通過並已記錄結果");
            return Card(Title("建立工作計畫"), Note("首次儲存後，任務和共同條件將固定，請先核對內容。"),
                Field("任務清單", titles), Field("共同完成條件", criterion),
                ActionButton("儲存計畫", () =>
                {
                    var tasks = Required(titles, "任務").Split('\n', StringSplitOptions.TrimEntries | StringSplitOptions.RemoveEmptyEntries);
                    if (tasks.Length is < 1 or > 20 || tasks.Any(name => name.Length > 160))
                        throw new FormError("請列出 1 至 20 項任務，每項最多 160 個字元。");
                    return SaveAsync(WorkflowOperations.FirstPlan(id, revision, goal, tasks, Required(criterion, "完成條件")));
                }, true));
        }

        Task Change(string name, string label, JsonObject data) =>
            SaveAsync(WorkflowOperations.Action(id, revision, "workflow." + name, label, data));
        if (status == "draft")
            return Card(Title("計畫已備妥"), ActionButton("開始工作流", () => Change("start", "開始工作流", new()), true));
        if (status == "paused")
            return Card(Title("已暫停"), Note("繼續工作流後才能更新任務進度。"),
                ActionButton("繼續工作流", () => Change("resume", "繼續工作流", new()), true));
        if (status != "active")
            return Card(Title(Status(status)), Body((string?)detail.Header["result"]?["summary"] ?? ""));
        var note = Input(lines: 2);
        if (detail.Tasks.All(t => (string?)t["status"] == "completed"))
            return Card(Title("所有任務已完成"), Field("工作流成果摘要", note),
                ActionButton("完成工作流", () => Change("complete", "完成工作流", new()
                {
                    ["summary"] = Required(note, "成果摘要"), ["document_refs"] = new JsonArray()
                }), true));
        return Card(Field("暫停原因", note), ActionButton("暫停工作流", () =>
            Change("pause", "暫停工作流", new() { ["reason"] = Required(note, "暫停原因") })));
    }

    private Control TaskPanel(string id, long revision, string status, IReadOnlyList<JsonObject> tasks, JsonObject task, JsonObject report)
    {
        var options = Choice(tasks.Select(t => $"{t["id"]}  ·  {Status((string?)t["status"])}  ·  {t["title"]}").ToArray(),
            tasks.TakeWhile(t => t != task).Count());
        var panel = Stack(Title($"{task["id"]}  ·  {task["title"]}"), Field("計畫任務", options),
            Navigate("檢視所選任務", () => { _task = (string?)tasks[options.SelectedIndex]["id"]; return ReloadAsync(); }));
        var criteria = report["definition"]!["completion_criteria"]!.AsArray();
        panel.Children.Add(Body("完成條件　" + string.Join("、", criteria.Select(c => c?.ToString()))));
        if (report["progress"] is { } progress)
            panel.Children.Add(Body($"最近進度　{progress["summary"]}（{progress["actor"]?["subject_id"]}）"));
        if (report["result"] is { } result)
            panel.Children.Add(Body($"成果　{result["summary"]}（{result["actor"]?["subject_id"]}）"));
        if ((bool?)task["claimable"] == true)
            panel.Children.Add(ActionButton("認領這項任務", () => SaveAsync(WorkflowOperations.Claim(id, revision, task)), true));
        if (status == "active" && (string?)task["assignment"]?["actor"]?["subject_id"] == "local-owner")
        {
            var summary = Input("說明進度或如何符合完成條件", lines: 2);
            var actions = Row(ActionButton("儲存進度", () =>
                SaveAsync(WorkflowOperations.Progress(id, revision, task, Required(summary, "進度"), false))));
            if (criteria.Count == 1 && report["definition"]!["expected_artifacts"]!.AsArray().Count == 0)
                actions.Children.Add(ActionButton("確認符合條件並完成任務", () =>
                    SaveAsync(WorkflowOperations.Progress(id, revision, task, Required(summary, "成果說明"), true),
                        () => _task = null), true));
            panel.Children.Add(Field("進度或成果說明", summary));
            panel.Children.Add(actions);
        }
        return Card(panel);
    }

    private void Observations(CatalogSnapshot catalog)
    {
        var rows = catalog.Pbis.OrderByDescending(x => x.ObservedAt, StringComparer.Ordinal).ToArray();
        var panel = Stack(Title("本機外部觀察"), Note("手動抄錄外部項目，不會連線。儲存時保留其他項目，並將目錄標記為部分觀察。"),
            Row(ButtonFor("新增觀察", () => Observe(catalog, null), true), ActionButton("返回工作流", ReloadAsync)));
        if (rows.Length > 0)
        {
            var options = Choice(rows.Select(p => $"{p.RepositoryId}  #{p.Number}  ·  {p.Title}  /  {p.SourceVersion}").ToArray());
            panel.Children.Add(Field("已觀察的項目", options));
            panel.Children.Add(ButtonFor("檢視或更新", () => Observe(catalog, rows[options.SelectedIndex])));
        }
        Show($"目錄修訂 {catalog.Revision}  ·  共 {rows.Length} 項", Card(panel));
    }

    private void Observe(CatalogSnapshot catalog, ObservedPbi? previous)
    {
        var repository = Input(value: previous?.RepositoryId);
        var issue = Input(value: previous?.IssueId);
        repository.IsReadOnly = issue.IsReadOnly = previous is not null;
        var number = Input(value: previous?.Number.ToString());
        var title = Input(value: previous?.Title);
        var version = Input("例如，修訂編號或最後更新時間", previous?.SourceVersion);
        var state = ValueChoice(new[] { "開啟", "已關閉" }, previous?.IssueState == "closed" ? 1 : 0);
        var project = Input(value: previous?.ProjectStatus);
        Show("外部觀察", Card(Title(previous is null ? "新增觀察" : $"上次觀察於 {LocalTime(previous.ObservedAt)}"),
            Pair(Field("儲存庫識別碼", repository), Field("議題識別碼", issue)),
            Pair(Field("議題編號", number), Field("狀態", state)), Field("標題", title),
            Pair(Field("來源版本", version), Field("專案狀態（選填）", project)),
            Row(ActionButton("以目前時間儲存觀察", () =>
            {
                var repo = Required(repository, "儲存庫識別碼");
                var key = Required(issue, "議題識別碼");
                if (previous is null && catalog.Pbis.Any(x => x.RepositoryId == repo && x.IssueId == key))
                    throw new FormError("已有這個項目。請從觀察清單選擇更新。");
                if (!long.TryParse(number.Text, out var n) || n <= 0) throw new FormError("議題編號必須是正整數。");
                var entry = new ObservedPbi(repo, key, n, Required(title, "標題"), Required(version, "來源版本"),
                    UtcNow(), state.SelectedIndex == 1 ? "closed" : "open", string.IsNullOrWhiteSpace(project.Text) ? null : project.Text.Trim());
                return SaveAsync(FeatureCommand.Observation(catalog, entry));
            }, true), ButtonFor("取消", () => Observations(catalog)))));
    }
}
