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
    private static Window ReadOnlyDetails(AzureParent value)
    {
        var item = value.Item;
        var window = new Window
        {
            Title = $"{item.Type} #{item.Id} · 工作項目",
            Width = 780, Height = 605, MinWidth = 560, MinHeight = 448,
            Background = Paint(Surface), WindowStartupLocation = WindowStartupLocation.CenterOwner
        };
        var banner = new Border
        {
            Background = Paint(Night), Padding = new Thickness(21, 13),
            Child = Across("*,Auto", Row(12, Logo(), Text("工作項目", 18, "#FFFFFF", true), Tag("唯讀")),
                Ui.Button("關閉", "", "CloseInspection", window.Close))
        };
        var header = Row(8, TypeLabel(item), State(item.State));
        if (item.Parent is int parent)
            header.Children.Add(Ui.Button($"查看上層 #{parent}", "link", "InspectParent", () => window.Close(parent)));
        var name = Paragraph(item.Title, 19, Ink);
        name.FontWeight = FontWeight.SemiBold;
        var info = Column(8, header, name, Assignee(item), Paragraph($"Area   {item.Area}     ·     迭代   {item.Iteration}"));
        if (item.Tags.Length > 0) info.Children.Add(Paragraph(item.Tags, 13, Green));
        var summary = new ScrollViewer { Content = Section(info, 16), MaxHeight = 215 };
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
            if (children.SelectedItem is AzureItem child) window.Close(child.Id);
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
        var body = Down("Auto,Auto,*", summary, label, rows);
        body.Margin = new Thickness(21, 16);
        window.Content = Down("Auto,*", banner, body);
        window.KeyDown += (_, args) => { if (args.Key == Key.Escape) window.Close(); };
        return window;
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
