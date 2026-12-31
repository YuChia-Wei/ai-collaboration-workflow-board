using Avalonia;
using Avalonia.Controls;
using Avalonia.Layout;
using Avalonia.Media;
using SourceObservation.Applications.Sprints;
using static WorkflowBoard.Desktop.SprintVisuals;
using static WorkflowBoard.Desktop.Ui;

namespace WorkflowBoard.Desktop;

internal sealed partial class ExternalSprintView
{
    private Button WorkAction(AzureItem item, bool fromTask = false)
    {
        var parent = TaskTemplates.IsParent(item.Type);
        var text = parent ? _source?.CanWrite == true ? "＋ 快速開 Task" : "查看與預覽" : $"查看 #{item.Id}";
        if (fromTask) text += "  ·  父項 #" + item.Id;
        var button = Ui.Button(text, parent ? "sprintQuick" : "", (parent ? "Quick-" : "Inspect-") + item.Id,
            () => _ = parent ? OpenParentAsync(item.Id) : InspectAsync(item.Id));
        if (parent && !fromTask) Identify(button, "Quick-" + item.Id, text + "  #" + item.Id);
        if (!parent) button.Tag = item;
        ToolTip.SetTip(button, parent ? $"開啟 #{item.Id} 並核對既有 Task" : item.Title);
        return button;
    }

    private Border WorkCard(AzureItem item, Dictionary<int, AzureItem> byId, IEnumerable<AzureItem> tasks,
        bool outside, bool context)
    {
        var heading = Row(8, WithGrip(TypeLabel(item), _source?.CanWrite == true), State(item.State));
        if (context) heading.Children.Add(Text("父項參考", 12, Muted));
        if (outside) heading.Children.Add(Tag("跨迭代上層", "#76500D", "#FFF0CE"));
        var title = Paragraph(item.Title, 18, Ink);
        title.FontWeight = FontWeight.SemiBold;
        var commands = Row(8);
        commands.Children.Add(MoveButton(item));
        if (TaskTemplates.IsParent(item.Type)) commands.Children.Add(DetailsButton(item));
        commands.Children.Add(WorkAction(item));
        var info = Column(6, Across("*,Auto", heading, commands), LinkedTitle(title, item));
        if (item.Parent != null) info.Children.Add(Paragraph(Ancestors(item, byId), 13, Purple));
        var location = item.Area + (outside || _iteration == PortfolioId ? "   ·   " + item.Iteration : "");
        if (item.Tags.Length > 0) location += "   ·   " + item.Tags;
        var area = Text(location, 13, Muted);
        ToolTip.SetTip(area, $"{item.Area}   ·   {item.Iteration}   ·   {item.Tags}");
        var owner = Assignee(item);
        owner.MaxWidth = 340;
        info.Children.Add(Across("Auto,12,1,12,*", owner, new Border(),
            new Border { Background = Paint(Rule) }, new Border(), area));
        if (tasks.Any()) info.Children.Add(ChildRows(item.Id, tasks.ToArray()));
        return CardZone(Section(info), item);
    }

    private Button DetailsButton(AzureItem item)
    {
        var button = Ui.Button($"查看 #{item.Id}", "link", "Inspect-" + item.Id, () => _ = InspectAsync(item.Id));
        button.Tag = item;
        return button;
    }

    private Button LinkedTitle(TextBlock title, AzureItem item)
    {
        var link = Ui.Button(item.Title, "link", "Title-" + item.Id, () => _ = InspectAsync(item.Id));
        link.Tag = item;
        link.Content = title;
        link.HorizontalAlignment = HorizontalAlignment.Stretch;
        link.HorizontalContentAlignment = HorizontalAlignment.Left;
        link.Padding = new Thickness(0);
        return link;
    }

    private Button TaskLink(AzureItem task)
    {
        var details = Ui.Button("Task  #" + task.Id, "link", "Inspect-" + task.Id, () => _ = InspectAsync(task.Id));
        details.Tag = task;
        details.Content = TaskBadge(task.Id.ToString());
        details.Padding = new Thickness(0);
        details.MinHeight = 30;
        ToolTip.SetTip(details, "查看 Task 詳情");
        return details;
    }

    private Border ChildRows(int parent, AzureItem[] tasks)
    {
        const int step = 3;
        var rows = Column(5);
        var index = 0;
        void Show()
        {
            rows.Children.Clear();
            foreach (var task in tasks.Skip(index).Take(step))
            {
                var details = TaskLink(task);
                var title = Paragraph(task.Title, 14, Ink);
                title.VerticalAlignment = VerticalAlignment.Center;
                var location = Text(task.Area + (task.Tags.Length == 0 ? "" : "   ·   " + task.Tags), 12, Muted);
                ToolTip.SetTip(location, $"{task.Area}   ·   {task.Iteration}   ·   {task.Tags}");
                var person = Text(SprintFilterIndex.Identity(task), 13, Muted);
                ToolTip.SetTip(person, person.Text);
                var row = Across("Auto,8,2*,10,Auto,10,*,10,*,4,Auto",
                    WithGrip(details, _source?.CanWrite == true), new Border(), LinkedTitle(title, task), new Border(), State(task.State), new Border(), person,
                    new Border(), location, new Border(), MoveButton(task));
                rows.Children.Add(CardZone(new Border { Child = row, Background = Brushes.White,
                    Padding = new Thickness(9, 6), CornerRadius = new CornerRadius(7),
                    BorderBrush = Paint(Rule), BorderThickness = new Thickness(1) }, task));
            }
        }
        var block = Column(6, rows);
        if (tasks.Length > step)
        {
            var back = Ui.Button("上一組 Task", "link", "EarlierTasks-" + parent);
            var next = Ui.Button("下一組 Task", "link", "MoreTasks-" + parent);
            var range = Text("", 13, Muted);
            void Navigate(int offset)
            {
                if (offset < 0 || offset >= tasks.Length) return;
                index = offset;
                var reachedEnd = index + step >= tasks.Length;
                var keepBack = next.IsFocused && reachedEnd;
                var keepNext = back.IsFocused && index == 0;
                back.IsEnabled = index > 0;
                next.IsEnabled = !reachedEnd;
                range.Text = $"{index + 1}–{Math.Min(tasks.Length, index + step)} / {tasks.Length}";
                if (keepBack) back.Focus();
                if (keepNext) next.Focus();
                Show();
            }
            back.Click += (_, _) => Navigate(index - step);
            next.Click += (_, _) => Navigate(index + step);
            Navigate(0);
            block.Children.Add(Row(8, back, range, next));
        }
        else Show();
        return new Border { Background = Paint(Surface), Child = block, Padding = new Thickness(10, 7),
            CornerRadius = new CornerRadius(7), Margin = new Thickness(0, 3, 0, 0) };
    }

    private sealed record LaneEntry(AzureItem Card, AzureItem? Parent, string State);

    private void ShowLanes(List<LaneEntry> items, int offset, int pageSize)
    {
        if (items.Count == 0) return;
        var totals = items.CountBy(x => x.State).ToDictionary();
        var page = items.Skip(offset).Take(pageSize).ToLookup(x => x.State);
        var lanes = page.Select(g => g.Key).Concat(KnownStates().Take(12)).Distinct()
            .OrderBy(StateOrder).ThenBy(s => s).ToArray();
        _board.MinWidth = lanes.Length * 228;
        var columns = new List<Control>();
        foreach (var lane in lanes)
        {
            var count = Identify(Text($"{totals.GetValueOrDefault(lane)} 筆", 13, Muted, true), "Lane-" + lane, lane + " 筆數");
            var column = Column(9, Row(8, State(lane), count));
            foreach (var entry in page[lane])
            {
                var card = entry.Card;
                var content = Column(8);
                var badge = WithGrip(entry.Parent == null ? TypeLabel(card) : TaskLink(card), _source?.CanWrite == true);
                content.Children.Add(Across("*,Auto", badge, MoveButton(card)));
                var name = Paragraph(card.Title, 16, Ink);
                name.FontWeight = FontWeight.SemiBold;
                content.Children.Add(LinkedTitle(name, card));
                if (entry.Parent is { } parent)
                    content.Children.Add(Paragraph($"父項 #{parent.Id}  {parent.Title}", 13, Muted));
                if (card.Type is "User Story" or "Bug") content.Children.Add(DetailsButton(card));
                content.Children.Add(Assignee(card));
                content.Children.Add(Paragraph(card.Area, 12));
                if (!string.IsNullOrWhiteSpace(card.Tags)) content.Children.Add(Paragraph(card.Tags, 12, Green));
                if (entry.Parent == null)
                {
                    var action = WorkAction(card);
                    action.HorizontalAlignment = HorizontalAlignment.Stretch;
                    content.Children.Add(action);
                }
                column.Children.Add(CardZone(Section(content, 11), card));
            }
            if (!page[lane].Any())
                column.Children.Add(Paragraph(totals.ContainsKey(lane) ? "項目在其他頁" : "此狀態沒有項目", 13));
            columns.Add(LaneZone(column, lane));
        }
        var grid = Across(string.Join(",", Enumerable.Repeat("*", lanes.Length)), [.. columns]);
        grid.MaxWidth = 440 * lanes.Length;
        if (lanes.Length < 2) { grid.Width = 400; grid.HorizontalAlignment = HorizontalAlignment.Left; }
        _board.Children.Add(grid);
    }
}
