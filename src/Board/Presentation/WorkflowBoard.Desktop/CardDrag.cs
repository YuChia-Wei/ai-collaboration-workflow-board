using Avalonia;
using Avalonia.Controls;
using Avalonia.Input;
using Avalonia.Interactivity;
using Avalonia.Media;
using static WorkflowBoard.Desktop.Ui;

namespace WorkflowBoard.Desktop;

// Keep pointer capture inside this window. Never put card data on the clipboard
// or accept a drop originating in another process or pane.
internal sealed class CardDrag<TCard, TDrop> where TCard : class where TDrop : class
{
    private readonly Grid _root;
    private readonly Func<TCard, (string Kind, string Number, string Title)> _describe;
    private Border? _preview;
    private readonly Func<PointerEventArgs, TCard?> _pick;
    private readonly Func<TCard, PointerEventArgs, TDrop?> _target;
    private readonly Action<TCard, TDrop> _commit;
    private readonly Action _clear;
    private TCard? _card;
    private IPointer? _pointer;
    private Point _start;
    private bool _captured;

    public CardDrag(Grid root, Func<TCard, (string Kind, string Number, string Title)> describe,
        Func<PointerEventArgs, TCard?> pick, Func<TCard, PointerEventArgs, TDrop?> target,
        Action<TCard, TDrop> commit, Action clear)
    {
        _describe = describe;
        (_root, _pick, _target, _commit, _clear) = (root, pick, target, commit, clear);
        root.AddHandler(InputElement.PointerPressedEvent, Begin, RoutingStrategies.Tunnel, true);
        root.AddHandler(InputElement.PointerMovedEvent, Drag, RoutingStrategies.Tunnel, true);
        root.AddHandler(InputElement.PointerReleasedEvent, Release, RoutingStrategies.Tunnel, true);
        root.PointerCaptureLost += (_, args) =>
        {
            if (args.Source == root && _pointer == args.Pointer) Cancel();
        };
        root.AttachedToVisualTree += (_, args) =>
        {
            if (args.RootVisual is not Window window) return;
            window.Deactivated += LostWindow;
            window.AddHandler(InputElement.KeyDownEvent, KeyDown, RoutingStrategies.Tunnel);
        };
        root.DetachedFromVisualTree += (_, args) =>
        {
            if (args.RootVisual is Window window)
            {
                window.Deactivated -= LostWindow;
                window.RemoveHandler(InputElement.KeyDownEvent, KeyDown);
            }
            Cancel();
        };
    }

    private void KeyDown(object? sender, KeyEventArgs args)
    {
        if (_captured && args.Key == Key.Escape) args.Handled = Cancel();
    }

    private void LostWindow(object? sender, EventArgs args) => Cancel();

    public bool Cancel()
    {
        var pointer = _pointer;
        _pointer = null;
        _card = null;
        if (!_captured) return false;
        _captured = false;
        if (_preview != null) _root.Children.Remove(_preview);
        _preview = null;
        _clear();
        if (pointer?.Captured == _root) pointer.Capture(null);
        return true;
    }

    private void Begin(object? sender, PointerPressedEventArgs args)
    {
        if (_captured || args.GetCurrentPoint(_root).Properties.PointerUpdateKind != PointerUpdateKind.LeftButtonPressed) return;
        _start = args.GetPosition(_root);
        _card = _pick(args);
        _pointer = _card == null ? null : args.Pointer;
    }

    private void Drag(object? sender, PointerEventArgs args)
    {
        if (_card is not { } card || args.Pointer != _pointer) return;
        if (!args.GetCurrentPoint(_root).Properties.IsLeftButtonPressed) { Cancel(); return; }
        if (!_captured)
        {
            if (((Vector)(args.GetPosition(_root) - _start)).Length < 6) return;
            args.Pointer.Capture(_root);
            _captured = true;
            _preview = Preview(card);
            _root.Children.Add(_preview);
        }
        Follow(args.GetPosition(_root));
        _target(card, args);
        args.Handled = true;
    }

    // The overlay cannot participate in hit testing. Only its render transform
    // changes while moving, so rows and text do not need to be laid out again.
    private Border Preview(TCard card)
    {
        var (kind, number, title) = _describe(card);
        var accent = SprintVisuals.TypeColors(kind).Ink;
        var identity = $"移動 · {kind} #{number}";
        var lines = Column(4, Identify(Text(identity, 14, accent, true), "DragIdentity", identity),
            Identify(Text(title, 16, Ink, true), "DragTitle", title));
        var preview = Identify(new Border
        {
            Child = lines, Padding = new Thickness(14, 8), IsHitTestVisible = false, ZIndex = 100,
            BorderBrush = Paint(accent), BorderThickness = new Thickness(4, 2, 2, 2),
            Background = Brushes.White, CornerRadius = new CornerRadius(9),
            BoxShadow = BoxShadows.Parse("2 4 8 0 #33000000"),
            HorizontalAlignment = Avalonia.Layout.HorizontalAlignment.Left,
            VerticalAlignment = Avalonia.Layout.VerticalAlignment.Top,
            Width = Math.Min(276, _root.Bounds.Width), Height = 68, ClipToBounds = true,
            RenderTransform = new TranslateTransform()
        }, "DragPreview", identity);
        Grid.SetColumnSpan(preview, Math.Max(1, _root.ColumnDefinitions.Count));
        Grid.SetRowSpan(preview, Math.Max(1, _root.RowDefinitions.Count));
        return preview;
    }

    private void Follow(Point point)
    {
        static double Adjacent(double cursor, double size, double limit)
        {
            var next = cursor + 17;
            if (next + size > limit - 6) next = cursor - size - 17;
            return Math.Clamp(next, 0, Math.Max(0, limit - size));
        }
        if (_preview?.RenderTransform is not TranslateTransform offset) return;
        offset.X = Adjacent(point.X, _preview.Width, _root.Bounds.Width);
        offset.Y = Adjacent(point.Y, _preview.Height, _root.Bounds.Height);
    }

    private void Release(object? sender, PointerReleasedEventArgs args)
    {
        if (args.InitialPressMouseButton != MouseButton.Left || args.Pointer != _pointer || _card is not { } card) return;
        if (!_captured) { Cancel(); return; }
        var drop = _target(card, args);
        Cancel();
        args.Handled = true;
        if (drop != null) _commit(card, drop);
    }
}
