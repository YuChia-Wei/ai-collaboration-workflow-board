using Avalonia;
using Avalonia.Automation;
using Avalonia.Controls;
using Avalonia.Layout;
using Avalonia.Media;

namespace WorkflowBoard.Desktop;

internal static class Ui
{
    public const string Ink = "#1C3441", Muted = "#526873", Green = "#096D66", Line = "#DCE5E9";
    public static IBrush Paint(string color) => Brush.Parse(color);

    public static T Identify<T>(T control, string id, string name) where T : Control
    {
        if (id.Length > 0) AutomationProperties.SetAutomationId(control, id);
        AutomationProperties.SetName(control, name);
        return control;
    }

    public static TextBlock Text(string text, double size = 14, string color = Ink, bool bold = false) => new()
    {
        Text = text, FontSize = size, Foreground = Paint(color),
        FontWeight = bold ? FontWeight.SemiBold : FontWeight.Normal,
        VerticalAlignment = VerticalAlignment.Center, TextTrimming = TextTrimming.CharacterEllipsis
    };

    public static TextBlock Paragraph(string text, double size = 14, string color = Muted) => new()
    {
        Text = text, FontSize = size, Foreground = Paint(color), TextWrapping = TextWrapping.Wrap
    };

    public static Button Button(string label, string style = "", string id = "", Action? click = null)
    {
        var b = Identify(new Button { Content = label, HorizontalContentAlignment = HorizontalAlignment.Center }, id, label);
        if (style.Length > 0) b.Classes.Add(style);
        if (click != null) b.Click += (_, _) => click();
        return b;
    }

    public static TextBox Field(string placeholder, string id, string? initial = null) =>
        Identify(new TextBox { PlaceholderText = placeholder, Text = initial ?? "" }, id, placeholder);

    public static StackPanel Row(double gap, params Control[] controls) => Stack(true, gap, controls);
    public static StackPanel Column(double gap, params Control[] controls) => Stack(false, gap, controls);

    private static StackPanel Stack(bool horizontal, double gap, Control[] controls)
    {
        var view = new StackPanel { Orientation = horizontal ? Orientation.Horizontal : Orientation.Vertical, Spacing = gap };
        foreach (var c in controls) view.Children.Add(c);
        return view;
    }

    public static Grid Across(string sizes, params Control[] controls) => Layout(true, sizes, controls);
    public static Grid Down(string sizes, params Control[] controls) => Layout(false, sizes, controls);

    private static Grid Layout(bool horizontal, string sizes, Control[] controls)
    {
        var panel = new Grid();
        if (horizontal) panel.ColumnDefinitions = new ColumnDefinitions(sizes);
        else panel.RowDefinitions = new RowDefinitions(sizes);
        for (int i = 0; i < controls.Length; i++)
        {
            if (horizontal) Grid.SetColumn(controls[i], i);
            else Grid.SetRow(controls[i], i);
            panel.Children.Add(controls[i]);
        }
        return panel;
    }

    public static Border Card(Control content, double padding = 18) => new()
    {
        Background = Brushes.White, BorderBrush = Paint(Line), BorderThickness = new Thickness(1),
        CornerRadius = new CornerRadius(10), Padding = new Thickness(padding), Child = content, ClipToBounds = true
    };

    public static Border Tag(string label, string color = Green, string bg = "#E0F2ED") => new()
    {
        Padding = new Thickness(8, 4), Background = Paint(bg), CornerRadius = new CornerRadius(5),
        VerticalAlignment = VerticalAlignment.Center, HorizontalAlignment = HorizontalAlignment.Left,
        Child = Text(label, 12, color, true)
    };

    public static ComboBox Choice<T>(IEnumerable<T> items, string id, string label) =>
        Identify(new ComboBox { ItemsSource = items.ToArray(), HorizontalAlignment = HorizontalAlignment.Stretch,
            SelectedIndex = 0, MaxDropDownHeight = 320 }, id, label);
}

internal sealed record Option<T>(T Value, string Label)
{
    public override string ToString() => Label;
}
