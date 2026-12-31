using Avalonia.Controls;
using Avalonia.Media;
using ProductBacklog.Domains;
using static WorkflowBoard.Desktop.Ui;

namespace WorkflowBoard.Desktop;

public sealed partial class MainWindow
{
    private static TextBox Memo(string hint, string id, string? text = null)
    {
        var box = Field(hint, id, text);
        box.TextWrapping = TextWrapping.Wrap;
        box.AcceptsReturn = true;
        box.MinHeight = 76;
        box.MaxHeight = 146;
        return box;
    }

    private static string? ParentOf(string kind) => kind switch
    {
        "Feature" => "Epic", "User Story" => "Feature", "Task" => "User Story", _ => null
    };

    private async void EditCard(Item? existing, Item? parent = null)
    {
        if (_current is not { } data || !await CanLeaveAsync()) return;
        var dialog = new EditDialog(existing == null ? "新增待辦" : "編輯待辦");
        var cards = data.Backlog.Items;
        var type = Choice(Kinds, "ItemKind", "類型");
        type.SelectedItem = existing?.Kind ?? (parent == null ? "Epic" : Kinds.First(k => ParentOf(k) == parent.Kind));
        type.IsEnabled = existing == null && parent == null;
        var title = Field("用一句話描述工作", "ItemTitle", existing?.Title);
        var details = Memo("補充說明或驗收條件", "ItemDescription", existing?.Description);
        var expected = Memo("應該發生什麼？", "ExpectedBehavior", existing?.ExpectedBehavior);
        var actual = Memo("實際發生什麼？", "ActualBehavior", existing?.ActualBehavior);
        var parents = Identify(new ComboBox { HorizontalAlignment = Avalonia.Layout.HorizontalAlignment.Stretch }, "Parent", "上層需求");
        var stories = Choice(new[] { new Option<Guid?>(null, "無關聯") }.Concat(cards.Where(i => i.Kind == "User Story")
            .Select(i => new Option<Guid?>(i.Id, i.Title + " · " + Short(i.Id)))), "RelatedStory", "關聯 Story");
        var periods = Choice(new[] { new Option<Guid?>(null, "尚未排期") }.Concat(data.Backlog.Sprints
            .Select(s => new Option<Guid?>(s.Id, $"{s.Name}  ·  {s.StartDate:yyyy/MM/dd}"))), "AssignSprint", "安排 Sprint");
        Select(stories, existing?.RelatedStoryId);
        var inherited = existing == null && parent?.Kind == "User Story" ? parent.SprintId?.Value : null;
        Select(periods, existing?.SprintId?.Value ?? inherited);
        dialog.Add(Paragraph(data.Product.Name + "   ·   " + Short(data.Product.Id)));
        dialog.AddField("類型", type);
        var parentBox = dialog.AddField("上層需求", parents);
        var hint = Paragraph("");
        dialog.Add(hint);
        dialog.AddField("標題", title, true);
        dialog.AddField("說明", details);
        var expectedBox = dialog.AddField("預期行為", expected);
        var actualBox = dialog.AddField("實際行為", actual);
        var related = dialog.AddField("關聯 Story", stories);
        dialog.AddField("Sprint", periods);
        var compare = Ui.Button("讀取目前版本並保留輸入", "link", "ReloadCard");
        var current = Paragraph("");
        compare.IsVisible = current.IsVisible = false;
        dialog.Add(compare);
        dialog.Add(current);
        compare.Click += async (_, _) =>
        {
            compare.IsEnabled = false;
            try
            {
                var latest = await _workspace.ReadAsync(data.Product.Id);
                var description = $"最新待辦修訂 {latest.Backlog.Revision}。";
                if (existing != null)
                {
                    var saved = latest.Backlog.Items.Single(i => i.Id == existing.Id);
                    var sprintName = latest.Backlog.Sprints.FirstOrDefault(s => s.Id == saved.SprintId?.Value)?.Name;
                    description += $"目前標題「{saved.Title}」，{sprintName ?? "未排期"}。\n{saved.Description}";
                    if (saved.Kind == "Bug") description += $"\n預期行為 {saved.ExpectedBehavior}\n實際行為 {saved.ActualBehavior}\n關聯 Story {saved.RelatedStoryId?.ToString() ?? "無"}";
                    existing = saved;
                }
                data = latest;
                current.Text = description + "\n儲存會使用上方各欄位的內容，請先確認。";
                compare.IsVisible = false;
            }
            catch (Exception error) { current.Text = error.Message; }
            finally { current.IsVisible = compare.IsEnabled = true; }
        };
        void UpdateKind()
        {
            if (type.SelectedItem is not string selected) return;
            var required = ParentOf(selected);
            var options = cards.Where(i => i.Kind == required).Select(i =>
                new Option<Guid?>(i.Id, i.Title + " · " + Short(i.Id))).ToArray();
            parents.ItemsSource = options;
            parents.SelectedItem = options.FirstOrDefault(i => i.Value == (parent?.Id ?? existing?.ParentId)) ?? options.FirstOrDefault();
            parents.IsEnabled = existing == null && parent == null;
            parentBox.IsVisible = required != null && options.Length > 0;
            hint.IsVisible = required != null && options.Length == 0;
            hint.Text = $"請先建立 {required}，才能新增 {selected}。";
            related.IsVisible = expectedBox.IsVisible = actualBox.IsVisible = selected == "Bug";
        }
        UpdateKind();
        type.SelectionChanged += (_, _) => UpdateKind();
        var id = existing?.Id ?? Guid.NewGuid();
        dialog.Submit = async () =>
        {
            if (compare.IsVisible) return "請先讀取目前版本。";
            if (type.SelectedItem is not string kind || string.IsNullOrWhiteSpace(title.Text)) return "請選擇類型並填寫標題。";
            if (ParentOf(kind) is { } required && parents.SelectedItem == null) return $"請先建立 {required}。";
            var story = kind == "Bug" ? Selected(stories) : null;
            var want = kind == "Bug" ? expected.Text ?? "" : "";
            var got = kind == "Bug" ? actual.Text ?? "" : "";
            var sprint = Selected(periods);
            PlanningChange change = existing == null
                ? new CreateBacklogItem(id, kind, title.Text, details.Text ?? "", Selected(parents), story, want, got, sprint)
                : new EditBacklogItem(id, title.Text, details.Text ?? "", story, want, got, sprint,
                    existing.SprintId?.Value != sprint);
            return await SubmitChange(data, change, () =>
            {
                current.IsVisible = false;
                compare.IsVisible = true;
                Avalonia.Threading.Dispatcher.UIThread.Post(() => compare.BringIntoView());
            });
        };
        if (await dialog.ShowDialog<bool>(this))
        {
            if (_view == View.Product) _productSelection = id;
            else
            {
                ResetFilters();
                _rememberItem = id;
                _section = "backlog";
            }
            await LoadAsync(data.Product.Id, false, existing == null ? "待辦已建立" : "待辦已更新");
        }
    }

    private static Guid? Selected(ComboBox box) => (box.SelectedItem as Option<Guid?>)?.Value;

    private static void Select(ComboBox box, Guid? id)
    {
        box.SelectedItem = box.Items.OfType<Option<Guid?>>().FirstOrDefault(x => x.Value == id);
    }

    private async void Transition(DesktopSnapshot data, Item item, int? column = null)
    {
        var flow = data.Backlog.Flows[item.Kind];
        var edges = flow.Transitions.Where(edge => edge.From == item.StateId &&
            (column == null || StageColumn(flow, edge.To) == column)).ToArray();
        if (edges.Length == 0)
        {
            Notify("依這張卡片的流程，無法直接移到該欄。請開啟卡片確認下一階段。", true);
            return;
        }
        var dialog = new EditDialog("變更階段", "確認變更");
        var next = Choice(edges.Select(edge =>
            new Option<FlowTransition>(edge, flow.States.Single(s => s.Id == edge.To).Label)), "NextState", "新階段");
        var reason = Memo("說明變更原因", "Reason");
        var resolution = Choice(new[] { new Option<string>("wont_fix", "不修"), new Option<string>("duplicate", "重複回報") },
            "Resolution", "處置");
        var original = Choice(data.Backlog.Items.Where(x => x.Kind == "Bug" && x.Id != item.Id)
            .Select(x => new Option<Guid?>(x.Id, x.Title + " · " + Short(x.Id))), "OriginalBug", "原始 Bug");
        dialog.Add(Paragraph($"{item.Title}   ·   {State(data, item)}"));
        dialog.AddField("移至", next);
        var disposition = dialog.AddField("處置", resolution);
        var duplicate = dialog.AddField("原始 Bug", original);
        dialog.AddField("原因（Bug 分流結案必填）", reason);
        void Update()
        {
            disposition.IsVisible = (next.SelectedItem as Option<FlowTransition>)?.Value.Mode == "bug_resolution";
            duplicate.IsVisible = disposition.IsVisible && resolution.SelectedIndex == 1;
        }
        Update();
        resolution.SelectionChanged += (_, _) => Update();
        next.SelectionChanged += (_, _) => Update();
        dialog.Submit = async () =>
        {
            if (next.SelectedItem is not Option<FlowTransition> selected) return "請指定目標階段。";
            var action = disposition.IsVisible ? (resolution.SelectedItem as Option<string>)?.Value : null;
            return await SubmitChange(data, new TransitionBacklogItem(item.Id, selected.Value.To, reason.Text ?? "",
                action, duplicate.IsVisible ? Selected(original) : null));
        };
        if (await dialog.ShowDialog<bool>(this)) await LoadAsync(data.Product.Id, false, "階段已變更");
    }
}
