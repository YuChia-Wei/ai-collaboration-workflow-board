using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.Primitives;
using Avalonia.Controls.Templates;
using Avalonia.Input;
using Avalonia.Layout;
using Avalonia.Media;
using SourceObservation.Applications.Sprints;
using static WorkflowBoard.Desktop.Ui;
using static WorkflowBoard.Desktop.SprintVisuals;

namespace WorkflowBoard.Desktop;

internal sealed partial class ExternalSprintWindow
{
    private static Border Divider() => new() { Height = 1, Background = Paint(Rule), Margin = new Thickness(0, 3) };
    private readonly Border _inspection = new() { IsVisible = false, Padding = new Thickness(22, 16) };
    private Grid _listing = null!;
    private readonly List<int> _visited = [];
    private int? _viewing;
    private CancellationTokenSource? _discussion;

    private void CloseInspection()
    {
        _discussion?.Cancel();
        _discussion?.Dispose();
        _discussion = null;
        _inspection.Child = null;
        _inspection.IsVisible = false;
        _listing.IsVisible = true;
        _viewing = null;
        _visited.Clear();
    }

    private bool BackInspection()
    {
        if (_viewing == null) return false;
        if (_visited.Count == 0) CloseInspection();
        else _ = InspectAsync(_visited[^1], true);
        return true;
    }

    private Task InspectAsync(int id, bool returning = false) => RunAsync(async () =>
    {
        if (_source is not { } source) return;
        Status($"正在讀取 #{id}…");
        var card = await Task.Run(() => source.CardAsync(id, _lifetime.Token));
        if (_lifetime.IsCancellationRequested) return;
        if (returning) _visited.RemoveAt(_visited.Count - 1);
        else if (_viewing is int previous && previous != id)
        {
            if (_visited.Count == 24) _visited.RemoveAt(0);
            _visited.Add(previous);
        }
        _viewing = id;
        _discussion?.Cancel();
        _discussion?.Dispose();
        _discussion = CancellationTokenSource.CreateLinkedTokenSource(_lifetime.Token);
        _inspection.Child = Details(card, source, _discussion.Token);
        _listing.IsVisible = false;
        _inspection.IsVisible = true;
        Status($"#{id}   ·   版本 {card.Parent.Item.Revision}   ·   說明與討論以純文字顯示");
    });

    private Control Details(AzureCard card, IAzureSprintBoard source, CancellationToken token)
    {
        var value = card.Parent;
        var item = value.Item;
        var actions = Row(8);
        if (_visited.Count > 0)
            actions.Children.Add(Ui.Button($"返回 #{_visited[^1]}", "", "ReturnInspection", () => BackInspection()));
        actions.Children.Add(Ui.Button("回到看板", "", "CloseInspection", CloseInspection));
        if (TaskTemplates.IsParent(item.Type))
            actions.Children.Add(Ui.Button(source.CanWrite ? "＋ 快速開 Task" : "查看與預覽", "sprintQuick", "InspectionQuick",
                () => _ = OpenParentAsync(item.Id)));
        var header = Row(8, TypeLabel(item), State(item.State));
        var toolbar = Across("*,Auto", header, actions);
        toolbar.Margin = new Thickness(0, 0, 0, 12);
        var name = Paragraph(item.Title, 21, Ink);
        name.FontWeight = FontWeight.SemiBold;
        var info = Column(9, Assignee(item), Paragraph($"Area   {item.Area}"), Paragraph($"迭代   {item.Iteration}"));
        if (item.Tags.Length > 0) info.Children.Add(Paragraph(item.Tags, 13, Green));
        if (item.Parent is int parent)
            info.Children.Add(Ui.Button($"查看上層 #{parent}", "link", "InspectParent", () => _ = InspectAsync(parent)));
        var copy = Column(10, name, Divider(), Text("說明", 16, Ink, true),
            Identify(Paragraph(card.Description.Length == 0 ? "尚無說明" : card.Description, 15, Ink), "CardDescription", "說明"));
        if (card.ReproSteps.Length > 0) copy.Children.AddRange([Text("重現步驟", 16, Ink, true),
            Identify(Paragraph(card.ReproSteps, 15, Ink), "CardRepro", "重現步驟")]);
        if (card.AcceptanceCriteria.Length > 0) copy.Children.AddRange([Text("驗收條件", 16, Ink, true), Paragraph(card.AcceptanceCriteria, 15, Ink)]);
        var discussion = Column(10);
        _ = DiscussionAsync(discussion, source, item.Id, null, [], token);
        var children = Identify(new ListBox
        {
            ItemsSource = value.Children, Background = Brushes.White,
            ItemTemplate = new FuncDataTemplate<AzureItem>((child, _) =>
                Across("Auto,12,*,10,Auto", TypeLabel(child), new Border(),
                    Column(5, Paragraph(child.Title, 15, Ink), Paragraph(SprintFilterIndex.Identity(child), 13)),
                    new Border(), State(child.State)))
        }, "InspectionChildren", "直接子項");
        ScrollViewer.SetHorizontalScrollBarVisibility(children, ScrollBarVisibility.Disabled);
        void Inspect()
        {
            if (children.SelectedItem is AzureItem child) _ = InspectAsync(child.Id);
        }
        var show = Ui.Button("查看選取項目", "sprintQuick", "InspectSelected", Inspect);
        show.IsEnabled = false;
        children.SelectionChanged += (_, _) => show.IsEnabled = children.SelectedItem != null;
        children.KeyDown += (_, e) => { if (e.Key == Key.Enter) { e.Handled = true; Inspect(); } };
        var label = Across("*,Auto", Text($"直接子項   ·   {value.Children.Length}", 16, Ink, true), show);
        label.Margin = new Thickness(0, 12, 0, 9);
        Control rows = children;
        if (value.Children.Length == 0)
        {
            show.IsVisible = false;
            rows = Paragraph("此工作項目沒有直接子項。");
        }
        children.MaxHeight = 375;
        var main = new ScrollViewer { Content = Column(12, Section(copy, 18), Section(discussion, 18)) };
        var related = new ScrollViewer { Content = Section(Column(8, info, Divider(), label, rows), 14) };
        return Down("Auto,*", toolbar, Across("5*,14,3*", main, new Border(), related));
    }

    private static async Task DiscussionAsync(StackPanel panel, IAzureSprintBoard source, int id, string? cursor,
        List<string?> newer, CancellationToken token)
    {
        panel.Children.Clear();
        panel.Children.Add(Text("討論   ·   正在讀取…", 16, Ink, true));
        try
        {
            var page = await Task.Run(() => source.CommentsAsync(id, cursor, token), token);
            if (token.IsCancellationRequested) return;
            var buttons = Row(6);
            if (newer.Count > 0)
                buttons.Children.Add(Ui.Button("較新", "", "NewerComments",
                    () => _ = DiscussionAsync(panel, source, id, newer[^1], newer[..^1], token)));
            if (page.Next != null && newer.Count < 64)
                buttons.Children.Add(Ui.Button("較早", "", "OlderComments",
                    () => _ = DiscussionAsync(panel, source, id, page.Next, [.. newer, cursor], token)));
            panel.Children.Clear();
            panel.Children.Add(Across("*,Auto", Text($"討論   ·   第 {newer.Count + 1} 頁", 16, Ink, true), buttons));
            if (page.Comments.Length == 0) panel.Children.Add(Paragraph("此頁沒有可顯示的留言。"));
            int index = 0;
            foreach (var comment in page.Comments)
            {
                var date = DateTimeOffset.TryParse(comment.Created, out var time) ?
                    time.ToLocalTime().ToString("yyyy/MM/dd HH:mm") : comment.Created;
                panel.Children.AddRange([Divider(), Paragraph($"{comment.Author}     {date}", 13, Green),
                    Identify(Paragraph(comment.Text, 15, Ink), $"Comment-{index++}", "留言內容")]);
            }
        }
        catch (Exception error)
        {
            if (token.IsCancellationRequested) return;
            panel.Children.Clear();
            panel.Children.AddRange([Text("討論", 16, Ink, true),
                Paragraph("無法讀取此頁留言。" + (error is SprintFault ? error.Message : "請檢查討論權限與版本。")),
                Ui.Button("重試", "", "RetryDiscussion", () => _ = DiscussionAsync(panel, source, id, cursor, newer, token))]);
        }
    }

    private static string Ancestors(AzureItem item, Dictionary<int, AzureItem> byId)
    {
        var parts = new List<string>();
        for (int depth = 0; depth < 3 && item.Parent is int id; depth++)
        {
            if (!byId.TryGetValue(id, out var parent))
            {
                parts.Add($"上層 #{id}");
                break;
            }
            parts.Add($"{parent.Type} #{id}  {parent.Title}");
            item = parent;
        }
        parts.Reverse();
        return string.Join("  /  ", parts);
    }
}
