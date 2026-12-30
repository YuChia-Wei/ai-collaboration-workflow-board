using Avalonia;
using Avalonia.Controls;
using Avalonia.Input;
using Avalonia.Interactivity;

namespace WorkflowBoard.Desktop;

// Keep pointer capture inside this window. Never put card data on the clipboard
// or accept a drop originating in another process or pane.
internal sealed class CardDrag<TCard, TDrop> where TCard : class where TDrop : class
{
    private readonly Control _root;
    private readonly Func<PointerEventArgs, TCard?> _pick;
    private readonly Func<TCard, PointerEventArgs, TDrop?> _target;
    private readonly Action<TCard, TDrop> _commit;
    private readonly Action _clear;
    private TCard? _card;
    private IPointer? _pointer;
    private Point _start;
    private bool _captured;

    public CardDrag(Control root, Func<PointerEventArgs, TCard?> pick, Func<TCard, PointerEventArgs, TDrop?> target,
        Action<TCard, TDrop> commit, Action clear)
    {
        (_root, _pick, _target, _commit, _clear) = (root, pick, target, commit, clear);
        root.AddHandler(InputElement.PointerPressedEvent, Begin, RoutingStrategies.Tunnel, true);
        root.AddHandler(InputElement.PointerMovedEvent, Drag, RoutingStrategies.Tunnel, true);
        root.AddHandler(InputElement.PointerReleasedEvent, Release, RoutingStrategies.Tunnel, true);
        root.PointerCaptureLost += (_, args) =>
        {
            if (args.Source == root && _pointer == args.Pointer) Cancel();
        };
        root.DetachedFromVisualTree += (_, _) => Cancel();
        root.AddHandler(InputElement.KeyDownEvent, (_, args) =>
        {
            if (_captured && args.Key == Key.Escape) args.Handled = Cancel();
        }, RoutingStrategies.Tunnel);
    }

    public bool Cancel()
    {
        var pointer = _pointer;
        _pointer = null;
        _card = null;
        if (!_captured) return false;
        _captured = false;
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
        }
        _target(card, args);
        args.Handled = true;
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
