using Avalonia;
using Avalonia.Controls;
using Avalonia.Layout;
using Avalonia.Media;
using Avalonia.Threading;
using SourceObservation.Applications.Sprints;
using static WorkflowBoard.Desktop.SprintVisuals;
using static WorkflowBoard.Desktop.Ui;

namespace WorkflowBoard.Desktop;

internal sealed partial class ExternalSprintView
{
    private AzureItem[] _items = [];
    private Iteration? _sprint;

    private static string Label(Destination kind) => kind switch
    {
        Destination.Order => "調整順序", Destination.Parent => "更換父項",
        Destination.Sprint => "移至 Sprint", _ => "變更狀態"
    };

    private IEnumerable<string> KnownStates() => (_source?.Scope.StartsWith("mock:", StringComparison.Ordinal) == true
        ? new[] { "New", "Active", "Resolved", "Closed" } : []).Concat(_items.Select(i => i.State)).Distinct();

    private Button MoveButton(AzureItem item)
    {
        var move = Ui.Button("移動…", "link", "Move-" + item.Id, () => _ = MoveAsync(item, Destination.State));
        Identify(move, "Move-" + item.Id, "移動 #" + item.Id);
        move.Tag = item;
        move.Padding = new Thickness(5, 2);
        move.MinHeight = 28;
        move.IsEnabled = _source?.CanWrite == true;
        ToolTip.SetTip(move, move.IsEnabled ? "拖曳卡片或選擇移動方式" : "目前連線為唯讀");
        return move;
    }

    private async Task MoveAsync(AzureItem item, Destination kind, SprintMove? change = null)
    {
        if (_busy || _source is not { CanWrite: true } source) return;
        bool mock = source.Scope.StartsWith("mock:", StringComparison.Ordinal);
        if (!mock || change == null)
        {
            string[] states = [];
            string? warning = null;
            await RunAsync(async () =>
            {
                try { states = await Task.Run(() => source.StatesAsync(item.Type, _lifetime.Token)); }
                catch (Exception) { warning = "無法取得流程狀態，僅列出已載入的狀態。"; }
            });
            if (_lifetime.IsCancellationRequested) return;
            if (states.Length == 0) states = KnownStates().ToArray();
            var editor = MoveDialog(item, kind, change, mock, states, warning);
            change = await editor.ShowDialog<SprintMove?>(_host);
            if (change == null) return;
        }

        var offset = _scroll.Offset;
        bool moved = false;
        _moving = true;
        await RunAsync(async () =>
        {
            Status($"正在移動 #{item.Id}，請勿關閉…");
            try { await Task.Run(() => _profile.MoveAsync(source, item, change, _lifetime.Token)); }
            catch (SprintFault error) when (error.Uncertain)
            {
                throw new SprintFault("無法確認是否寫入，請先重新整理並到來源核對，勿重複送出。", true);
            }
            moved = true;
        });
        _moving = false;
        if (!moved || _lifetime.IsCancellationRequested) return;
        await LoadAsync();
        if (_source == null || _items.Length == 0 && _board.Children.Count == 0)
            Status($"#{item.Id} 已送出，重新整理失敗。請先核對來源。", true);
        else
        {
            Status($"已移動 #{item.Id}   ·   {Summary(change)}");
            Dispatcher.UIThread.Post(() => _scroll.Offset = offset, DispatcherPriority.Loaded);
        }
    }

    private static string Summary(SprintMove move) => move switch
    {
        SetState s => "狀態改為 " + s.State,
        SetIteration i => "移至 " + i.Iteration.Path + "，不連帶移動子項",
        SetParent p => p.Target == null ? "解除父項關聯" : $"父項改為 #{p.Target.Id}  {p.Target.Title}",
        SetOrder o => $"移到 #{o.Neighbor.Id} 的{(o.After ? "後面" : "前面")}",
        _ => ""
    };

    private Window MoveDialog(AzureItem item, Destination initial, SprintMove? suggested, bool mock, string[] states, string? warning)
    {
        var editor = new Window { Title = $"移動 #{item.Id} · Workflow Board", Width = 616, Height = 532,
            MinWidth = 480, MinHeight = 400, WindowStartupLocation = WindowStartupLocation.CenterOwner, Background = Paint(Surface) };
        NavigationInput.Bind(editor, editor.Close);
        var label = mock ? Tag("離線模擬", "#76500D", "#FFF0CE") : Tag("即將寫入 Azure DevOps", "#A32E23", "#FFE6E8");
        var header = new Border { Padding = new Thickness(20, 14), Background = Paint(Night),
            Child = Row(10, Logo(), Text($"移動 #{item.Id}", 18, "#FFFFFF", true), label) };
        var action = Choice(Enum.GetValues<Destination>().Select(kind => new Option<Destination>(kind, Label(kind))), "MoveAction", "移動方式");
        action.SelectedIndex = (int)initial;
        var target = Choice(Array.Empty<Option<SprintMove>>(), "MoveTarget", "移動目標");
        var position = Choice(new[] { "前面", "後面" }, "MovePosition", "相對位置");
        position.Width = 100;
        var preview = Paragraph("", 15, Green);
        var note = Paragraph("", 13, Muted);
        var apply = Ui.Button(mock ? "確認移動" : "確認寫入 Azure DevOps", "sprintQuick", "ApplyMove");
        var cancel = Ui.Button("取消移動", "", "CancelMove", editor.Close);
        var confirm = new CheckBox { IsVisible = !mock, Content = "我已核對專案、單號與變更內容，允許這次寫入" };
        var selection = Across("*,10,Auto", target, new Border(), position);
        var card = Column(8, Row(8, TypeLabel(item), State(item.State)), Paragraph(item.Title, 17, Ink),
            Paragraph($"{item.Iteration}   ·   {(item.Parent is int parent ? $"父項 #{parent}" : "無父項")}   ·   版本 {item.Revision}", 13));
        var body = Column(12, Section(card), FieldLabel("移動方式", action), FieldLabel("目標", selection), preview, note, confirm);
        body.Margin = new Thickness(22, 18);
        var commands = Row(10, cancel, apply);
        commands.HorizontalAlignment = HorizontalAlignment.Right;
        commands.Margin = new Thickness(20, 10);
        editor.Content = Down("Auto,*,Auto", header, new ScrollViewer { Content = body }, commands);
        SprintMove? Selected() => target.SelectedItem is Option<SprintMove> choice
            ? choice.Value is SetOrder order ? order with { After = position.SelectedIndex == 1 } : choice.Value : null;
        void Update()
        {
            var choice = Selected();
            var order = choice is SetOrder;
            position.IsVisible = order;
            preview.Text = choice == null ? "沒有相符的目標。請先確認迭代、狀態和父項。" : Summary(choice);
            note.Text = choice switch
            {
                SetOrder => "同層排序會保留篩選外的項目。伺服器排序沒有版本鎖，請避免同時調整。",
                SetParent => "只修改父子關聯，保留原有迭代、Area 與其他連結。",
                SetIteration => "只移動這張卡片，不連帶移動子項。",
                SetState => warning ?? "狀態轉換仍須符合專案流程與必填欄位。",
                _ => ""
            };
            apply.IsEnabled = choice != null && (mock || confirm.IsChecked == true);
        }
        void Populate()
        {
            confirm.IsChecked = false;
            var selected = ((Option<Destination>)action.SelectedItem!).Value;
            List<Option<SprintMove>> choices = [];
            switch (selected)
            {
                case Destination.State:
                    choices.AddRange(states.Where(state => state != item.State).Select(state => new Option<SprintMove>(new SetState(state), state)));
                    break;
                case Destination.Sprint:
                    choices.AddRange(_iterations.Where(i => i.Path.Length != 0 && i.Path != item.Iteration)
                        .Select(i => new Option<SprintMove>(new SetIteration(i), i.Path)));
                    break;
                case Destination.Parent:
                    foreach (var parent in _items.Where(p => p.Id != item.Parent && SprintMoves.Accepts(item, p)))
                        choices.Add(new(new SetParent(parent), $"#{parent.Id}  {parent.Title}"));
                    if (item.Parent != null) choices.Add(new(new SetParent(null), "解除父項關聯"));
                    break;
                case Destination.Order when _sprint != null && _sprint.Path == item.Iteration:
                    foreach (var sibling in _items.Where(i => i.State == item.State && SprintMoves.Siblings(item, i)))
                        choices.Add(new(new SetOrder(_sprint, sibling, false), $"#{sibling.Id}  {sibling.Title}"));
                    break;
            }
            var desired = suggested is SetOrder targetOrder ? targetOrder with { After = false } : suggested;
            int index = choices.FindIndex(c => c.Value == desired);
            target.ItemsSource = choices;
            target.SelectedIndex = index >= 0 ? index : choices.Count == 0 || selected == initial && desired != null ? -1 : 0;
            position.SelectedIndex = suggested is SetOrder { After: true } ? 1 : 0;
            Update();
        }
        Populate();
        action.SelectionChanged += (_, _) => Populate();
        target.SelectionChanged += (_, _) => { confirm.IsChecked = false; Update(); };
        position.SelectionChanged += (_, _) => { confirm.IsChecked = false; Update(); };
        confirm.IsCheckedChanged += (_, _) => Update();
        apply.Click += (_, _) => { if (apply.IsEnabled && Selected() is { } selected) editor.Close(selected); };
        editor.KeyDown += (_, e) => { if (e.Key == Avalonia.Input.Key.Escape && !e.Handled) editor.Close(); };
        return editor;
    }
}
