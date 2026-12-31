using Avalonia;
using Avalonia.Controls;
using Avalonia.Input;
using Avalonia.Layout;
using Avalonia.Media;
using static WorkflowBoard.Desktop.Ui;

namespace WorkflowBoard.Desktop;

internal sealed class EditDialog : Window
{
    private readonly TextBlock _error = Paragraph("", 13, "#A32E23");
    private readonly Button _save;
    private readonly StackPanel _discard;
    private readonly StackPanel _fields = Column(13);
    private readonly List<Func<bool>> _dirty = [];
    private Control? _focus;
    private bool _busy, _allowClose;

    public EditDialog(string title, string action = "儲存", double bodyHeight = 434, string? sprintTitle = null)
    {
        NavigationInput.Bind(this, Close);
        Title = title;
        Width = 504;
        MinWidth = 380;
        MinHeight = 280;
        MaxHeight = 710;
        SizeToContent = SizeToContent.Height;
        WindowStartupLocation = WindowStartupLocation.CenterOwner;
        Background = Brushes.White;
        _save = Ui.Button(action, "primary", "Save");
        _save.Click += async (_, _) =>
        {
            if (_busy) return;
            _busy = true;
            _fields.IsEnabled = _save.IsEnabled = false;
            _discard!.IsVisible = false;
            try
            {
                _error.Text = "";
                var error = await Submit();
                if (error == null)
                {
                    _allowClose = true;
                    Close(true);
                }
                else _error.Text = error;
            }
            catch (Exception error)
            {
                _error.Text = error.Message;
            }
            finally { _busy = false; _fields.IsEnabled = _save.IsEnabled = true; }
        };
        // Enter stays with the editor/IME. Submit through the button or Ctrl/Command+Enter.
        var cancel = Ui.Button("取消", "", "Cancel", Close);
        var actions = Row(10, cancel, _save);
        actions.HorizontalAlignment = HorizontalAlignment.Right;
        var keep = Ui.Button("繼續編輯", "", "KeepDraft");
        _discard = Column(8, Error("確定捨棄尚未儲存的變更？"), Row(8, keep,
            Ui.Button("捨棄變更", "", "Discard", () => { _allowClose = true; Close(false); })));
        _discard.IsVisible = false;
        keep.Click += (_, _) => { _discard.IsVisible = false; _focus?.Focus(); };
        var body = new ScrollViewer { Content = _fields, MaxHeight = bodyHeight, Padding = new Thickness(0, 0, 8, 0) };
        var footer = Column(8, _error, _discard, actions);
        if (sprintTitle == null)
        {
            var panel = Down("Auto,*,Auto", Text(title, 21, bold: true), body, footer);
            body.Margin = new Thickness(0, 18, 0, 0);
            panel.Margin = new Thickness(24, 22);
            Content = panel;
        }
        else
        {
            MaxHeight = 760;
            Background = Paint(SprintVisuals.Surface);
            var brand = Row(11, SprintVisuals.Logo(), Text(sprintTitle, 19, "#FFFFFF", true));
            var banner = new Border { Background = Paint(SprintVisuals.Night), Padding = new Thickness(22, 14),
                Child = Across("*,Auto", brand, Text(title, 14, SprintVisuals.Dim)) };
            body.Margin = new Thickness(20, 14, 12, 6);
            footer.Margin = new Thickness(20, 0, 20, 17);
            _fields.Spacing = 12;
            Content = Down("Auto,*,Auto", banner, body, footer);
        }
        Opened += (_, _) => { _focus?.Focus(); if (_focus is TextBox input) input.SelectAll(); };
        Closing += (_, e) =>
        {
            if (_allowClose) return;
            if (_busy) { e.Cancel = true; return; }
            if (!_dirty.Any(f => f())) return;
            e.Cancel = true;
            _discard.IsVisible = true;
            keep.Focus();
        };
        KeyDown += (_, e) =>
        {
            if (e.Handled) return;
            if (e.Key == Key.Escape) { e.Handled = true; Close(); }
            else if (e.Key == Key.Enter && (e.KeyModifiers & (KeyModifiers.Control | KeyModifiers.Meta)) != 0)
            {
                e.Handled = true;
                if (_save.IsEnabled) _save.RaiseEvent(new Avalonia.Interactivity.RoutedEventArgs(Avalonia.Controls.Button.ClickEvent));
            }
        };
    }

    public Func<Task<string?>> Submit { get; set; } = () => Task.FromResult<string?>(null);
    private static TextBlock Error(string message) => Paragraph(message, 13, "#A32E23");
    public void TrackChanges(Func<bool> changed) => _dirty.Add(changed);
    public void Add(Control control) => _fields.Children.Add(control);

    public StackPanel AddField(string label, Control control, bool focus = false)
    {
        var block = FieldGroup(label, control, focus);
        Add(block);
        return block;
    }

    public StackPanel FieldGroup(string label, Control control, bool focus = false)
    {
        var block = Column(5, Text(label, 13, Muted, true), control);
        if (focus || _focus == null) _focus = control;
        if (control is TextBox box)
        {
            var value = box.Text ?? "";
            _dirty.Add(() => (box.Text ?? "") != value);
        }
        if (control is ComboBox choice)
        {
            object? value = null;
            Opened += (_, _) => value = choice.SelectedItem;
            _dirty.Add(() => !Equals(choice.SelectedItem, value));
        }
        return block;
    }
}
