using System.Globalization;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Layout;
using Avalonia.Media;
using SourceObservation.Applications.Sprints;
using static WorkflowBoard.Desktop.Ui;

namespace WorkflowBoard.Desktop;

internal static class SprintVisuals
{
    public const string Night = "#162439", Mint = "#71E8CC", Dim = "#ADC1D8", Surface = "#F4F7FB";
    public const string Rule = "#D8E1EB", Purple = "#595292";

    public static (string Ink, string Fill) TypeColors(string kind) => kind switch
    {
        "User Story" => ("#2351A4", "#E4EFFF"),
        "Bug" => ("#A22F39", "#FFE6E8"),
        "Epic" => ("#7A4B07", "#FFEFD1"),
        "Feature" => ("#5F3BA6", "#EFE8FF"),
        _ => (Green, "#DAF4EC")
    };

    public static Border TypeLabel(AzureItem item)
    {
        if (item.Type == "Task") return TaskBadge(item.Id.ToString());
        var color = TypeColors(item.Type);
        return Tag($"{item.Type}  #{item.Id}", color.Ink, color.Fill);
    }

    public static Control WithGrip(Control badge, bool movable)
    {
        if (!movable) return badge;
        var grip = new Avalonia.Controls.Shapes.Path
        {
            Data = StreamGeometry.Parse("M2,2 h.1 M8,2 h.1 M2,8 h.1 M8,8 h.1 M2,14 h.1 M8,14 h.1"),
            StrokeThickness = 3, StrokeLineCap = PenLineCap.Round, Stroke = Paint(Muted), Width = 10, Height = 16,
            VerticalAlignment = VerticalAlignment.Center
        };
        ToolTip.SetTip(grip, "拖曳整張卡片以移動");
        return Row(8, grip, badge);
    }

    public static Border TaskBadge(string number)
    {
        var lines = new Avalonia.Controls.Shapes.Path
        {
            Data = StreamGeometry.Parse("M 3,4 H 11 M 3,7 H 11 M 3,10 H 8"), StrokeThickness = 1.4,
            Stroke = Paint(Green), Width = 14, Height = 14
        };
        var icon = new Border { Child = lines, BorderBrush = Paint(Green), BorderThickness = new Thickness(1.4),
            VerticalAlignment = VerticalAlignment.Center, CornerRadius = new CornerRadius(3) };
        return new Border
        {
            Child = Row(6, icon, Text($"#{number}  Task", 13, Green, true)),
            Padding = new Thickness(8, 4), CornerRadius = new CornerRadius(6),
            VerticalAlignment = VerticalAlignment.Center, HorizontalAlignment = HorizontalAlignment.Left,
            BorderThickness = new Thickness(1), BorderBrush = Paint("#97D3C5"), Background = Paint("#DAF4EC")
        };
    }

    public static Border State(string state)
    {
        var (ink, fill) = state switch
        {
            "Active" or "In Progress" or "進行中" => ("#1B4E8D", "#E0EFFF"),
            "Closed" or "Done" or "Resolved" or "Completed" or "已完成" => (Green, "#DEF5EE"),
            "暫停" => ("#7A4B07", "#FFEFD1"),
            _ => (Ink, "#E8EDF3")
        };
        return Tag(state, ink, fill);
    }

    public static int StateOrder(string state) => state switch
    {
        "New" or "To Do" or "Proposed" => 1, "Active" or "In Progress" => 2,
        "Resolved" => 4, "Closed" or "Done" or "Completed" => 5, _ => 3
    };

    public static Control Assignee(AzureItem item)
    {
        var name = SprintFilterIndex.Identity(item);
        var letter = name.Length > 0 && name != "未指派" ? StringInfo.GetNextTextElement(name).ToUpperInvariant() : "–";
        var shade = TypeColors((letter[0] % 3) switch { 1 => "Feature", 2 => "User Story", _ => "Task" });
        var initial = Text(letter, 12, shade.Ink, true);
        initial.HorizontalAlignment = HorizontalAlignment.Center;
        var avatar = new Border { Child = initial, CornerRadius = new CornerRadius(12),
            Background = Paint(shade.Fill), Width = 23, Height = 23, VerticalAlignment = VerticalAlignment.Center };
        var label = Text(name, 13, Muted);
        ToolTip.SetTip(label, name);
        return Across("Auto,7,*", avatar, new Border(), label);
    }

    public static StackPanel FieldLabel(string label, Control input) => Column(5, Text(label, 13, Muted, true), input);
    public static StackPanel Step(string number, string title) => Row(9, Tag(number), Text(title, 16, Ink, true));

    public static Border Section(Control inner, double padding = 14) =>
        new() { Padding = new Thickness(padding), CornerRadius = new CornerRadius(10), Background = Brushes.White,
            BorderThickness = new Thickness(1), BorderBrush = Paint(Rule), Child = inner };

    public static Control Logo()
    {
        var bars = Row(3, Bar(11), Bar(16), Bar(8));
        bars.HorizontalAlignment = HorizontalAlignment.Center;
        return new Border { Width = 28, Height = 28, CornerRadius = new CornerRadius(8),
            Padding = new Thickness(0, 6), Background = Paint(Mint), Child = bars };

        static Border Bar(double height) => new() { Width = 4, Height = height, Background = Paint(Night),
            VerticalAlignment = VerticalAlignment.Top, CornerRadius = new CornerRadius(2) };
    }

    public static ComboBox Sources(string id, string current)
    {
        var sources = Choice(new[] { "Azure DevOps", "本機產品", "GitHub" }, id, "資料來源");
        sources.Background = Brushes.White;
        sources.Foreground = Paint(Ink);
        sources.SelectedItem = current;
        sources.MaxWidth = 172;
        return sources;
    }

    public static StackPanel WorkspaceLinks(bool external, Action switchPanel, string homeId = "WorkspaceHome")
    {
        var local = Nav("AI 工作區", external ? homeId : "WorkspaceCurrent",
            "M1,3 H7 V9 H1 Z M11,3 H17 V9 H11 Z M1,13 H17 M1,16 H12");
        var sprint = Nav("Sprint 看板", external ? "ExternalCurrent" : "ExternalSprints",
            "M1,2 H17 V16 H1 Z M6,2 V16 M12,2 V16 M3,6 H4 M8,10 H10 M14,5 H15");
        var current = external ? sprint : local;
        current.Classes.Add("current");
        current.Focusable = false;
        (external ? local : sprint).Click += (_, _) => switchPanel();
        return Column(4, local, sprint);
    }

    // Vector paths share the button's hit target, keyboard focus and accessible name.
    public static Button Nav(string title, string id, string path)
    {
        var button = Button(title, "sprintNav", id);
        var glyph = new Avalonia.Controls.Shapes.Path { Data = StreamGeometry.Parse(path), StrokeThickness = 1.6,
            Stroke = Brushes.White, Width = 19, Height = 19, VerticalAlignment = VerticalAlignment.Center };
        button.Content = Row(10, glyph, Text(title, 14, "#FFFFFF", true));
        button.HorizontalContentAlignment = HorizontalAlignment.Left;
        return button;
    }
}
