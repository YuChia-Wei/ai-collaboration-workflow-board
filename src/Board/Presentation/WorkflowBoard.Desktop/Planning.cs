using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.Primitives;
using Avalonia.Controls.Templates;
using Avalonia.Layout;
using Avalonia.Media;
using ProductBacklog.Domains;
using static WorkflowBoard.Desktop.Ui;

namespace WorkflowBoard.Desktop;

public sealed partial class MainWindow
{
    private readonly TextBox _itemSearch = Field("搜尋標題、說明或識別碼", "ItemSearch");
    private readonly ListBox _cards = Identify(new ListBox(), "BacklogList", "需求待辦");
    private readonly TextBlock _itemCount = Text("", 13, Muted);
    private readonly ComboBox _stateFilter = Choice(new[] { "所有狀態", "未完成", "已完成" }, "StateFilter", "依狀態篩選");
    private readonly ComboBox _period = new() { HorizontalAlignment = HorizontalAlignment.Stretch };
    private readonly Border _details = Card(new Border());
    private readonly TextBlock _noItems = Paragraph("");
    private readonly HashSet<Guid> _folded = [];
    private bool _updating;
    private sealed record ItemRow(Item Card, int Level, bool HasChildren);
    private static readonly string[] Kinds = ["Epic", "Feature", "User Story", "Task", "Bug"];

    private Control BuildPlanning()
    {
        _cards.Classes.Add("backlog");
        // Avalonia clears the data context while recycling a container.
        _cards.ItemTemplate = new FuncDataTemplate<ItemRow>((row, _) => row == null ? null : BuildRow(row));
        _cards.SelectionChanged += (_, _) =>
        {
            if (!_updating) ShowDetails((_cards.SelectedItem as ItemRow)?.Card);
        };
        _cards.DoubleTapped += (_, _) =>
        {
            if (_cards.SelectedItem is ItemRow row) EditCard(row.Card);
        };
        Identify(_period, "SprintFilter", "依 Sprint 篩選");
        _itemSearch.TextChanged += (_, _) => Filter();
        _stateFilter.SelectionChanged += (_, _) => Filter();
        _period.SelectionChanged += (_, _) => Filter();
        var reset = Ui.Button("清除", "link", "ClearFilters", () =>
        {
            ResetFilters();
            Filter();
        });
        var bar = Across("*,8,130,8,175,Auto", _itemSearch, new Border(), _stateFilter, new Border(), _period, reset);
        bar.Margin = new Thickness(0, 0, 0, 15);
        _itemCount.Margin = new Thickness(8, 0, 8, 10);
        _noItems.HorizontalAlignment = HorizontalAlignment.Center;
        _noItems.VerticalAlignment = VerticalAlignment.Center;
        _noItems.Margin = new Thickness(20);
        var center = new Panel { Children = { _cards, _noItems } };
        var contents = Across("3*,14,2*", Card(Down("Auto,*", _itemCount, center), 10), new Border(), _details);
        return Down("Auto,*", bar, contents);
    }

    private void ResetFilters()
    {
        _updating = true;
        _itemSearch.Text = "";
        _stateFilter.SelectedIndex = 0;
        _period.SelectedIndex = 0;
        _folded.Clear();
        _rememberItem = null;
        _updating = false;
    }

    private Control PopulateList(DesktopSnapshot data)
    {
        _updating = true;
        var periodId = (_period.SelectedItem as Option<Guid?>)?.Value;
        Option<Guid?>[] periods =
        [
            new(null, "所有 Sprint"), new(Guid.Empty, "尚未排期"),
            ..data.Backlog.Sprints.Select(s => new Option<Guid?>(s.Id, s.Name))
        ];
        _period.ItemsSource = periods;
        _period.SelectedItem = periods.FirstOrDefault(p => p.Value == periodId) ?? periods[0];
        _updating = false;
        Filter();
        return _planning;
    }

    private void Filter()
    {
        if (_updating || _current is not { } snapshot || _section != "backlog") return;
        var items = snapshot.Backlog.Items;
        var previous = _rememberItem ?? (_cards.SelectedItem as ItemRow)?.Card.Id;
        var q = _itemSearch.Text?.Trim() ?? "";
        var sprint = (_period.SelectedItem as Option<Guid?>)?.Value;
        bool filtering = q.Length > 0 || _stateFilter.SelectedIndex > 0 || sprint != null;
        bool Match(Item item) =>
            (q.Length == 0 || item.Title.Contains(q, StringComparison.OrdinalIgnoreCase) ||
                item.Description.Contains(q, StringComparison.OrdinalIgnoreCase) ||
                item.Id.ToString().Contains(q, StringComparison.OrdinalIgnoreCase)) &&
            (_stateFilter.SelectedIndex switch { 1 => item.Status != "closed", 2 => item.Status == "closed", _ => true }) &&
            (sprint == null || (item.SprintId?.Value ?? Guid.Empty) == sprint);
        var tree = items.ToLookup(i => i.ParentId);
        var results = new List<ItemRow>();
        void Visit(Guid? parent, int level)
        {
            foreach (var item in tree[parent])
            {
                var children = tree.Contains(item.Id);
                if (Match(item)) results.Add(new ItemRow(item, level, children && !filtering));
                if (children && (filtering || !_folded.Contains(item.Id))) Visit(item.Id, level + 1);
            }
        }
        Visit(null, 0);
        _updating = true;
        _cards.ItemsSource = results;
        _cards.SelectedItem = results.FirstOrDefault(row => row.Card.Id == previous) ?? results.FirstOrDefault();
        _updating = false;
        _noItems.IsVisible = results.Count == 0;
        _noItems.Text = items.Count == 0 ? "還沒有待辦。請用右上角的「新增待辦」建立第一張卡片。" : "沒有符合條件的待辦。請調整篩選或搜尋文字。";
        _itemCount.Text = $"顯示 {results.Count} / {items.Count} 項    ·    已完成 {items.Count(x => x.Status == "closed")} 項";
        ShowDetails((_cards.SelectedItem as ItemRow)?.Card);
    }

    private static Border KindBadge(string kind)
    {
        var (label, fg, bg) = kind switch
        {
            "Epic" => ("Epic", "#7244A4", "#F1EBFA"),
            "Feature" => ("Feature", "#2D599F", "#E9F0FC"),
            "User Story" => ("Story", "#086D61", "#DAF1EB"),
            "Bug" => ("Bug", "#A5392D", "#FDEAE6"),
            _ => ("Task", "#825D18", "#F9F0D5")
        };
        return Tag(label, fg, bg);
    }

    private static string State(DesktopSnapshot data, Item item) =>
        data.Backlog.Flows[item.Kind].States.Single(s => s.Id == item.StateId).Label;

    private Control BuildRow(ItemRow row)
    {
        var item = row.Card;
        var data = _current!;
        var kind = KindBadge(item.Kind);
        var label = Text(item.Title, 14, Ink, true);
        ToolTip.SetTip(label, item.Title);
        var sub = Text(State(data, item) + (item.SprintId == null ? "" :
            "   ·   " + data.Backlog.Sprints.FirstOrDefault(s => s.Id == item.SprintId.Value)?.Name), 12,
            item.Status == "closed" ? Green : Muted);
        var branch = new Border { Width = 28 };
        if (row.HasChildren)
        {
            var toggle = Ui.Button(_folded.Contains(item.Id) ? "▸" : "▾", "link", click: () =>
            {
                if (!_folded.Add(item.Id)) _folded.Remove(item.Id);
                _rememberItem = item.Id;
                Filter();
            });
            toggle.Padding = new Thickness(1);
            toggle.MinWidth = 20;
            ToolTip.SetTip(toggle, "展開或收合子項目");
            branch.Child = toggle;
        }
        var line = Across("Auto,*,8,Auto", branch, Column(3, label, sub), new Border(), kind);
        line.Margin = new Thickness(row.Level * 14 + 2, 9, 10, 9);
        return line;
    }

    private void SelectItem(Guid id)
    {
        if (_section != "backlog" || _rememberItem != id) Remember();
        ResetFilters();
        _rememberItem = id;
        ShowSection("backlog");
        if (_cards.SelectedItem != null) _cards.ScrollIntoView(_cards.SelectedItem);
        _cards.Focus();
    }

    private void ShowDetails(Item? item)
    {
        if (item == null || _current is not { } data)
        {
            _details.Child = Column(10, Text("待辦內容", 17, bold: true), Paragraph("選取卡片後可編輯內容、追蹤階段與查看歷史。"));
            return;
        }
        _rememberItem = item.Id;
        var heading = Paragraph(item.Title, 19, Ink);
        heading.FontWeight = FontWeight.SemiBold;
        var flow = data.Backlog.Flows[item.Kind];
        var panel = Column(11,
            Across("*,Auto", Row(9, KindBadge(item.Kind), Text(Short(item.Id), 12, Muted)),
                Ui.Button("編輯", "link", "EditItem", () => EditCard(item))),
            heading, Row(8, Tag(State(data, item)), Text($"修訂 {item.SourceVersion}", 12, Muted)));
        var lookup = data.Backlog.Items.ToDictionary(i => i.Id);
        if ((item.ParentId ?? item.RelatedStoryId) is Guid parent && lookup.TryGetValue(parent, out var relative))
        {
            var jump = Ui.Button((item.Kind == "Bug" ? "關聯 " : "上層 ") + relative.Title, "link", click: () => SelectItem(parent));
            jump.Padding = new Thickness(0);
            panel.Children.Add(jump);
        }
        if (item.SprintId != null) panel.Children.Add(Paragraph("Sprint  ·  " + data.Backlog.Sprints.First(s => s.Id == item.SprintId.Value).Name));
        panel.Children.Add(Paragraph(string.IsNullOrWhiteSpace(item.Description) ? "尚未填寫說明" : item.Description));
        if (item.Kind == "Bug")
        {
            panel.Children.Add(Paragraph("預期行為  " + item.ExpectedBehavior));
            panel.Children.Add(Paragraph("實際行為  " + item.ActualBehavior));
        }
        if (flow.Transitions.Any(x => x.From == item.StateId))
            panel.Children.Add(Ui.Button("變更階段", "primary", "Transition", () => Transition(data, item)));
        if (item.Kind is "Epic" or "Feature" or "User Story")
            panel.Children.Add(Ui.Button("＋ 新增子項目", "", "AddChild", () => EditCard(null, item)));
        var siblings = data.Backlog.Items.Where(i => i.ParentId == item.ParentId).ToList();
        var index = siblings.IndexOf(item);
        if (siblings.Count > 1)
        {
            var up = Ui.Button("上移", "", "MoveUp", async () =>
                await SavePlanningAsync(data, new MoveBacklogItem(item.Id, siblings[index - 1].Id)));
            var down = Ui.Button("下移", "", "MoveDown", async () =>
                await SavePlanningAsync(data, new MoveBacklogItem(item.Id, siblings.ElementAtOrDefault(index + 2)?.Id)));
            up.IsEnabled = index > 0;
            down.IsEnabled = index < siblings.Count - 1;
            panel.Children.Add(Row(8, up, down, Text("同層排序", 12, Muted)));
        }
        panel.Children.Add(new Border { Height = 1, Background = Paint(Line), Margin = new Thickness(0, 5) });
        panel.Children.Add(Text("狀態歷史", 14, bold: true));
        foreach (var entry in item.History.Reverse())
        {
            panel.Children.Add(Paragraph($"{entry.At.ToLocalTime():yyyy-MM-dd HH:mm}    {entry.From?.Label ?? "建立"} → {entry.To.Label}" +
                (entry.Reason.Length > 0 ? Environment.NewLine + entry.Reason : ""), 12));
        }
        _details.Child = new ScrollViewer { Content = panel, Padding = new Thickness(0, 0, 6, 0) };
    }

    private Control StatusBoard(DesktopSnapshot data)
    {
        var grid = new Grid { ColumnDefinitions = new ColumnDefinitions("*,*,*"), ColumnSpacing = 12 };
        var columns = new[] { ("待處理", "#56789A"), ("進行中", "#B97811"), ("已完成", Green) };
        var items = data.Backlog.Items;
        for (int i = 0; i < columns.Length; i++)
        {
            var (caption, color) = columns[i];
            var column = items.Where(c => (c.Status == "closed" ? 2 :
                c.StateId == data.Backlog.Flows[c.Kind].Initial ? 0 : 1) == i).ToList();
            var heading = Row(9, Text(caption, 16, color, true), Tag(column.Count.ToString(), color, "#EDF2F4"));
            heading.Margin = new Thickness(0, 0, 0, 14);
            var rows = Column(9);
            if (column.Count == 0) rows.Children.Add(Paragraph("尚無項目", 13));
            foreach (var item in column)
            {
                var card = Ui.Button(item.Title, "", click: () => SelectItem(item.Id));
                card.HorizontalAlignment = HorizontalAlignment.Stretch;
                card.HorizontalContentAlignment = HorizontalAlignment.Stretch;
                card.Content = Column(11, Across("*,Auto", KindBadge(item.Kind), Text(State(data, item), 12, Muted)),
                    Paragraph(item.Title, 15, Ink), Text(item.SprintId == null ? "未排期" :
                        data.Backlog.Sprints.First(s => s.Id == item.SprintId.Value).Name, 12, Muted));
                rows.Children.Add(card);
            }
            var section = Card(Down("Auto,*", heading, new ScrollViewer { Content = rows }), 12);
            Grid.SetColumn(section, i);
            grid.Children.Add(section);
        }
        return grid;
    }
}
