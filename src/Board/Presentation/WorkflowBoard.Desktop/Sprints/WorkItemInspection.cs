using Avalonia;
using Avalonia.Controls;
using Avalonia.Input;
using Avalonia.Layout;
using Avalonia.Media;
using SourceObservation.Applications.Sprints;
using static WorkflowBoard.Desktop.Ui;

namespace WorkflowBoard.Desktop;

internal sealed partial class ExternalSprintWindow
{
    private Window ReadOnlyDetails(AzureParent value)
    {
        var item = value.Item;
        var window = new Window
        {
            Title = $"{item.Type} #{item.Id} · 工作項目",
            Width = 730, Height = 560, MinWidth = 480, MinHeight = 360,
            Background = Paint("#F4F7F8"), WindowStartupLocation = WindowStartupLocation.CenterOwner
        };
        var close = Ui.Button("關閉", "", "CloseInspection", window.Close);
        var heading = Across("*,Auto", Row(12, Tag(item.Type), Text($"#{item.Id}", 18, Ink, true), Text("唯讀", 13, Muted)), close);
        var info = Column(8, Paragraph(item.Title, 20, Ink), Paragraph($"{item.State}   ·   {SprintFilterIndex.Identity(item)}"),
            Paragraph($"Area   {item.Area}"), Paragraph($"迭代   {item.Iteration}"));
        if (item.Parent != null) info.Children.Add(Text($"上層   #{item.Parent}", 13, Muted));
        if (item.Tags.Length > 0) info.Children.Add(Paragraph(item.Tags));
        var children = new ListBox
        {
            ItemsSource = value.Children.Select(i => $"#{i.Id}   {i.Type}   ·   {i.Title}   ·   {i.State}   ·   {SprintFilterIndex.Identity(i)}").ToArray(),
            Background = Brushes.White, HorizontalAlignment = HorizontalAlignment.Stretch
        };
        var body = Column(14, heading, Card(info), Text($"直接子項   ·   {value.Children.Length}", 15, Ink, true));
        body.Margin = new Thickness(0, 0, 0, 12);
        window.Content = new Border { Padding = new Thickness(22), Child = Down("Auto,*", body, children) };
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
