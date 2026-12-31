using System.Text.Json.Nodes;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.Primitives;
using Avalonia.Layout;

namespace WorkflowBoard.Desktop;

internal sealed partial class WorkflowPage
{
    private const int PageSize = 6;
    private readonly Dictionary<string, int> _pages = new(StringComparer.Ordinal);
    private string _filter = "";
    private bool _byStatus;

    private Control Directory(JsonObject[] all, Control actions, IReadOnlyList<Control> details)
    {
        const string prompt = "篩選工作名稱或識別碼";
        var search = Ui.Field(prompt, "WorkflowSearch", _filter);
        search.Width = 242;
        search.Classes.Add("view-filter");
        var list = Ui.Button("依清單", "sprintView", "WorkflowList");
        var board = Ui.Button("狀態看板", "sprintView", "WorkflowBoard");
        var clear = Ui.Button("清除工作篩選", "link", "ClearWorkflowSearch", () => search.Text = "");
        var message = Note("");
        var groups = new ContentControl { HorizontalContentAlignment = HorizontalAlignment.Stretch };
        var controls = Row(list, board, search, clear);
        var header = SprintVisuals.Section(Stack(Row(Title("AI 工作面板"), Ui.Tag($"工作流  ·  {all.Length}"), actions), controls));
        list.Click += (_, _) => SetView(false);
        board.Click += (_, _) => SetView(true);
        search.TextChanged += (_, _) =>
        {
            if (_filter == (search.Text ?? "")) return;
            _filter = search.Text ?? "";
            _pages.Clear();
            Render();
        };
        Render();
        return Stack(header, groups, message);

        void SetView(bool lanes)
        {
            if (_byStatus == lanes) return;
            _byStatus = lanes;
            Render();
        }

        void Render()
        {
            var query = _filter.Trim();
            list.Classes.Set("current", !_byStatus);
            board.Classes.Set("current", _byStatus);
            clear.IsEnabled = _filter.Length > 0;
            var visible = false;
            var rows = new StackPanel { Spacing = 10, Orientation = _byStatus ? Orientation.Horizontal : Orientation.Vertical };
            foreach (var group in all.Where(item => ((string)item["title"]!).Contains(query, StringComparison.OrdinalIgnoreCase) ||
                         ((string)item["workflow_id"]!).Contains(query, StringComparison.OrdinalIgnoreCase))
                     .GroupBy(item => (string)item["status"]!).OrderBy(group => Phase(group.Key)))
            {
                var status = group.Key;
                var label = Status(status);
                var count = group.Count();
                var pages = (count + PageSize - 1) / PageSize;
                var page = Math.Clamp(_pages.GetValueOrDefault(status), 0, pages - 1);
                var heading = Row(SprintVisuals.State(label), Note($"{count} 筆"));
                var cards = Stack(heading);
                if (_byStatus) cards.Width = 288;
                if (pages > 1)
                {
                    void Jump(int number) { _pages[status] = number; Render(); }
                    var previous = Ui.Button("上一頁", "link", click: () => Jump(page - 1));
                    var next = Ui.Button("下一頁", "link", click: () => Jump(page + 1));
                    previous.IsEnabled = page > 0;
                    next.IsEnabled = page + 1 < pages;
                    heading.Children.Add(Row(previous, Note($"{page + 1} / {pages}"), next));
                }
                foreach (var item in group.Skip(page * PageSize).Take(PageSize))
                {
                    var selected = (string)item["workflow_id"]! == _workflow;
                    visible |= selected;
                    cards.Children.Add(WorkflowCard(item, selected));
                }
                rows.Children.Add(cards);
            }
            groups.Content = _byStatus
                ? new ScrollViewer { HorizontalScrollBarVisibility = ScrollBarVisibility.Auto,
                    VerticalScrollBarVisibility = ScrollBarVisibility.Disabled, Content = rows }
                : rows;
            // A hidden selection never leaves its submit controls available. Keep drafts in memory.
            foreach (var section in details) section.IsVisible = visible;
            message.IsVisible = !visible;
            message.Text = rows.Children.Count == 0 ? "沒有相符的工作流。請調整或清除篩選。" : "請從本頁選擇工作流。";
        }
    }

    private Button WorkflowCard(JsonObject flow, bool selected)
    {
        var id = (string)flow["workflow_id"]!;
        var title = (string)flow["title"]!;
        var button = Navigate($"{title} · {id}", () =>
        {
            _workflow = id;
            _task = null;
            return ReloadAsync();
        });
        var counts = $"關聯 {Size("pbis")} · 受阻 {Size("blocked_tasks")} · 待決 {Size("pending_decisions")}";
        var caption = $"修訂 {RevisionOf(flow)} · {LocalTime((string?)flow["updated_at"])}";
        button.Content = Ui.Column(6, Ui.Text(title, 16, Ui.Ink, true), _byStatus
            ? Note(counts) : Ui.Across("*,Auto", Note(counts), Note(caption)));
        button.HorizontalAlignment = HorizontalAlignment.Stretch;
        button.HorizontalContentAlignment = HorizontalAlignment.Stretch;
        button.Padding = new Thickness(13, 10);
        button.CornerRadius = new CornerRadius(9);
        button.BorderBrush = Ui.Paint(selected ? Ui.Green : SprintVisuals.Rule);
        button.BorderThickness = new Thickness(selected ? 2 : 1);
        ToolTip.SetTip(button, $"{title}\n{id}\n{caption}");
        return button;

        int Size(string key) => (flow[key] as JsonArray)?.Count ?? 0;
    }

    private static int Phase(string status) => status switch
    {
        "active" => 0, "draft" => 1, "paused" => 2, "completed" => 3, "cancelled" => 4, _ => 5
    };
}
