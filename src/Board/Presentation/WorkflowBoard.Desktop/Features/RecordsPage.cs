using System.Text.Json.Nodes;
using Avalonia.Controls;
using WorkRecords.Applications;

namespace WorkflowBoard.Desktop;

internal sealed class RecordsPage(DesktopWorkspace workspace, Guid productId, Action<string, bool> notify)
    : FeaturePage(workspace, productId, notify)
{
    private string? _selected;
    private RecordScope Scope => new(Product, true, "personal");

    protected override async Task ReloadAsync()
    {
        var records = await Workspace.RunAsync(storage => storage.Records.List(Scope).OfType<JsonObject>()
            .OrderByDescending(item => (string?)item["updated_at"], StringComparer.Ordinal).ToArray());
        var create = ButtonFor("新增人工紀錄", () => Edit(null), true);
        if (records.Length == 0)
        {
            Show("尚無人工紀錄", Card(Title("記下工作與交接資訊"),
                Body("這裡可獨立追蹤人工任務、日誌和文件版本。儲存紀錄不會變更協作工作流或待辦卡片。"), create));
            return;
        }
        var index = Math.Max(0, Array.FindIndex(records, item => (string?)item["id"] == _selected));
        var record = records[index];
        _selected = (string)record["id"]!;
        var picker = Choice(records.Select(item =>
            $"{Status((string?)item["status"])}  ·  {item["title"]}  /  {Short((string)item["id"]!)}").ToArray(), index);
        var actions = Row(Navigate("開啟所選紀錄", () =>
        {
            _selected = (string?)records[picker.SelectedIndex]["id"];
            return ReloadAsync();
        }), create);
        var done = (string?)record["status"] == "completed";
        var header = Stack(Field("人工紀錄", picker), actions, Title($"{record["title"]}  ·  {Status((string?)record["status"])}"),
            Body((string)record["goal"]!), Note($"授權範圍　{record["authorized_scope"]}　／　主責　{record["owner_skill"]}"));
        if (done)
            header.Children.Add(Body($"結果　{record["result_summary"]}  ·  {Finding(record)}"));
        else
        {
            header.Children.Add(Body($"下一步　{record["next_step"]}　／　負責人　{record["next_owner"]}"));
            header.Children.Add(Row(ButtonFor("編輯資料", () => Edit(record)), ButtonFor("記錄交接", () => Handoff(record))));
        }
        Show($"共 {records.Length} 份  ·  修訂 {RevisionOf(record)}  ·  更新於 {LocalTime((string?)record["updated_at"])}",
            Card(header), Tasks(record, done), Journal(record), Documents(record));
    }

    private Task Submit(JsonObject record, string command, JsonObject data, string description) =>
        SaveAsync(FeatureCommand.Record((string)record["id"]!, RevisionOf(record), command, data, description));

    private void Edit(JsonObject? original)
    {
        var id = (string?)original?["id"] ?? NewId();
        var title = Input(value: (string?)original?["title"]);
        var goal = Input(value: (string?)original?["goal"], lines: 2);
        var scope = Input(value: (string?)original?["authorized_scope"]);
        var owner = Input(value: (string?)original?["owner_skill"] ?? "本人");
        var next = Input(value: (string?)original?["next_step"]);
        var nextOwner = Input(value: (string?)original?["next_owner"] ?? "本人");
        Show(original is null ? "新增人工紀錄" : "編輯人工紀錄",
            Card(Title("工作內容與下一步"), Field("標題", title), Field("目標", goal),
                Pair(Field("授權範圍", scope), Field("主責角色", owner)), Pair(Field("下一步", next), Field("下一位負責人", nextOwner)),
                Row(ActionButton("儲存紀錄", () =>
                {
                    var data = new JsonObject
                    {
                        ["title"] = Required(title, "標題"), ["goal"] = Required(goal, "目標"),
                        ["authorized_scope"] = Required(scope, "授權範圍"), ["owner_skill"] = Required(owner, "主責角色"),
                        ["next_step"] = Required(next, "下一步"), ["next_owner"] = Required(nextOwner, "下一位負責人")
                    };
                    if (original is not null) return Submit(original, "update_workflow", data, "更新人工紀錄");
                    data["workflow_kind"] = "manual";
                    return SaveAsync(FeatureCommand.Record(id, 0, "create_workflow", data, "新增人工紀錄"), () => _selected = id);
                }, true), ActionButton("取消", ReloadAsync))));
    }

    private Control Tasks(JsonObject record, bool done)
    {
        var steps = record["steps"]!.AsObject().Select(pair => pair.Value!.AsObject()).OrderBy(t => (int)t["order"]!).ToArray();
        var active = steps.FirstOrDefault(t => (string?)t["status"] == "in_progress");
        var panel = Stack(Title($"人工任務  ·  {steps.Count(t => (string?)t["status"] == "completed")} / {steps.Length} 已完成"));
        foreach (var task in steps)
        {
            var name = (string)task["title"]!;
            panel.Children.Add(Body($"{task["order"]}.  {name}　／　{task["owner_skill"]}  ·  {Status((string?)task["status"])}"));
            if ((string?)task["status"] == "completed")
                panel.Children.Add(Note($"{task["result_summary"]}  ·  {Finding(task)}"));
            else if (active == task)
                panel.Children.Add(ButtonFor("填寫結果並完成任務", () => Complete(record, task), true));
            else if (active is null && !done)
                panel.Children.Add(Navigate("開始這項任務", () => Submit(record, "transition",
                    new() { ["task_id"] = (string)task["id"]!, ["status"] = "in_progress" }, "開始任務")));
        }
        if (done) return Card(panel);
        var title = Input("例如，核對公告中的工作時段");
        var owner = Input(value: (string?)record["owner_skill"]);
        panel.Children.Add(Pair(Field("新任務", title), Field("執行角色", owner)));
        panel.Children.Add(ActionButton("新增任務", () => Submit(record, "add_task", new()
        {
            ["id"] = NewId(), ["title"] = Required(title, "任務"), ["owner_skill"] = Required(owner, "執行角色")
        }, "新增任務")));
        if (steps.Length > 0 && steps.All(t => (string?)t["status"] == "completed"))
            panel.Children.Add(ButtonFor("結案並記錄成果", () => Complete(record, null), true));
        return Card(panel);
    }

    private static string Finding(JsonObject item) =>
        (string?)item["finding_status"] == "addressed" ? "已處理發現的問題" : "未發現問題";

    private void Complete(JsonObject record, JsonObject? task)
    {
        var title = task is null ? "結案" : "完成任務";
        var summary = Input(lines: 3);
        var findings = ValueChoice(new[] { "請確認處理情況", "未發現問題", "發現的問題均已處理" });
        Show(title, Card(Title((string)(task ?? record)["title"]!), Field("成果摘要", summary), Field("問題處理", findings),
            Note("完成後無法重新開啟，請先核對成果。"),
            Row(ActionButton($"確認{title}", () =>
            {
                if (findings.SelectedIndex < 1) throw new FormError("請確認問題處理情況。");
                var data = RecordChanges.Complete((string?)task?["id"], Required(summary, "成果摘要"), findings.SelectedIndex == 2);
                return Submit(record, "transition", data, title);
            }, true), ActionButton("取消", ReloadAsync))));
    }

    private Control Journal(JsonObject record)
    {
        var note = Input("新增一則工作進度或補充說明", lines: 2);
        var logs = record["logs"]!.AsArray();
        var panel = Stack(Title($"工作日誌  ·  {logs.Count}"), Field("日誌內容", note),
            Row(ActionButton("新增日誌", () => Submit(record, "log", new() { ["text"] = Required(note, "日誌內容") }, "新增日誌"), true),
                ButtonFor("查看日誌與交接歷程", () => History(record))));
        if (logs.LastOrDefault() is JsonObject last)
        {
            panel.Children.Add(Note($"最近一則  ·  {LocalTime((string?)last["at"])}"));
            panel.Children.Add(Body((string)last["text"]!));
        }
        return Card(panel);
    }

    private void History(JsonObject record)
    {
        var rows = record["logs"]!.AsArray().OfType<JsonObject>().Concat(record["handoffs"]!.AsArray().OfType<JsonObject>());
        var sections = new List<Control> { ActionButton("返回紀錄", ReloadAsync) };
        foreach (var row in rows.OrderByDescending(r => (string?)r["at"], StringComparer.Ordinal))
        {
            var time = LocalTime((string?)row["at"]);
            if (row["text"] is { } text) sections.Add(Card(Title($"日誌  ·  {time}"), Body(text.ToString())));
            else
            {
                var panel = Stack(Title($"交接  ·  {time}"), Body($"{row["next_owner"]}　／　{row["next_step"]}"));
                foreach (var (key, label) in new[] { ("blockers", "阻礙"), ("failures", "失敗"), ("limitations", "限制") })
                    foreach (var item in row[key]!.AsArray()) panel.Children.Add(Note($"{label}　{item}"));
                sections.Add(Card(panel));
            }
        }
        if (sections.Count == 1) sections.Add(Note("尚無日誌或交接。"));
        Show($"{record["title"]}  /  歷程", sections.ToArray());
    }

    private void Handoff(JsonObject record)
    {
        var next = Input(value: (string?)record["next_step"]);
        var owner = Input(value: (string?)record["next_owner"]);
        var blockers = Input(lines: 2);
        var failures = Input(lines: 2);
        var limitations = Input(lines: 2);
        static JsonArray Lines(TextBox text) => new((text.Text ?? "").Split('\n', StringSplitOptions.TrimEntries | StringSplitOptions.RemoveEmptyEntries)
            .Select(line => (JsonNode)JsonValue.Create(line)!).ToArray());
        Show("記錄交接", Card(Title((string)record["title"]!), Note("只儲存在本機。下列補充欄位可留空，每行一項。"),
            Pair(Field("下一步", next), Field("下一位負責人", owner)), Field("阻礙", blockers), Field("失敗", failures), Field("限制", limitations),
            Row(ActionButton("儲存交接", () => Submit(record, "handoff", new()
            {
                ["next_step"] = Required(next, "下一步"), ["next_owner"] = Required(owner, "下一位負責人"),
                ["blockers"] = Lines(blockers), ["failures"] = Lines(failures), ["limitations"] = Lines(limitations)
            }, "儲存交接"), true), ActionButton("取消", ReloadAsync))));
    }

    private Control Documents(JsonObject record)
    {
        var documents = record["documents"]!.AsObject().Select(pair => pair.Value!.AsObject()).ToArray();
        var panel = Stack(Title($"文件  ·  {documents.Length}"), ButtonFor("新增文件", () => DocumentEditor(record, null, null)));
        if (documents.Length > 0)
        {
            var options = Choice(documents.Select(doc => $"{doc["name"]}  ·  {doc["revisions"]!.AsArray().Count} 個版本").ToArray());
            panel.Children.Add(Field("文件清單", options));
            panel.Children.Add(Navigate("檢視或修訂", () =>
            {
                var doc = documents[options.SelectedIndex];
                return ReadDocumentAsync(record, doc, doc["revisions"]!.AsArray().Count);
            }));
        }
        return Card(panel);
    }

    private async Task ReadDocumentAsync(JsonObject record, JsonObject metadata, int version)
    {
        var document = await Workspace.RunAsync(storage => storage.Records.Document(Scope,
            (string)record["id"]!, (string)metadata["id"]!, version));
        if (document is null) throw new FormError("找不到這個文件版本，請重新讀取。");
        var count = metadata["revisions"]!.AsArray().Count;
        var versions = Choice(Enumerable.Range(1, count).Select(n => $"第 {n} 版").ToArray(), version - 1);
        var text = (string)document["content"]!;
        var content = Input(value: text, lines: 10);
        content.IsReadOnly = true;
        var actions = Row(ActionButton("讀取所選版本", () => ReadDocumentAsync(record, metadata, versions.SelectedIndex + 1)),
            ActionButton("返回紀錄", ReloadAsync));
        if (version == count && (bool?)document["final"] != true)
            actions.Children.Add(ButtonFor("修訂最新版本", () => DocumentEditor(record, metadata, text), true));
        Show($"文件  /  第 {version} 版", Card(Title((string)metadata["name"]!), Field("版本", versions), actions, Field("內容", content)));
    }

    private void DocumentEditor(JsonObject record, JsonObject? doc, string? previous)
    {
        var name = Input(value: (string?)doc?["name"]);
        name.IsReadOnly = doc is not null;
        var content = Input("支援 Markdown 純文字", previous, 10);
        Show(doc is null ? "新增文件" : "修訂文件", Card(Field("名稱", name), Field("內容", content),
            Row(ActionButton("儲存新版本", () =>
            {
                if (string.IsNullOrWhiteSpace(content.Text)) throw new FormError("請填寫文件內容。");
                var data = new JsonObject { ["id"] = (string?)doc?["id"] ?? NewId(), ["content"] = content.Text,
                    ["action"] = doc is null ? "create" : "revise" };
                if (doc is null) data["name"] = Required(name, "文件名稱");
                return Submit(record, "document", data, "儲存文件");
            }, true), ActionButton("取消", ReloadAsync))));
    }
}

internal static class RecordChanges
{
    public static JsonObject Complete(string? taskId, string summary, bool addressed)
    {
        var outcome = addressed ? "addressed" : "no_findings";
        return taskId is null
            ? new() { ["workflow_status"] = "completed", ["workflow_result"] = summary, ["workflow_finding_status"] = outcome }
            : new()
            {
                ["task_id"] = taskId, ["status"] = "completed", ["result_summary"] = summary,
                ["finding_status"] = outcome, ["workflow_status"] = "pending"
            };
    }
}
