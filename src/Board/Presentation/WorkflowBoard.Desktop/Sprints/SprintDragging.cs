using System.Runtime.CompilerServices;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Input;
using Avalonia.Interactivity;
using Avalonia.Media;
using Avalonia.VisualTree;
using SourceObservation.Applications.Sprints;
using static WorkflowBoard.Desktop.Ui;
using static WorkflowBoard.Desktop.SprintVisuals;

namespace WorkflowBoard.Desktop;

internal sealed partial class ExternalSprintWindow
{
    private enum Destination { State, Order, Parent, Sprint }
    private sealed record Zone(AzureItem? Item = null, string? State = null, Destination? Menu = null);
    private sealed record Drop(Destination Kind, SprintMove? Change, string Hint);

    // In-process only. Do not put work items on the system clipboard or accept external payloads.
    private readonly ConditionalWeakTable<Border, Zone> _zones = new();
    private readonly StackPanel _dropStrip = Row(6);
    private AzureItem? _drag;
    private Point _start;
    private IPointer? _pointer;
    private Border? _activeZone;
    private IBrush? _normalStroke;
    private string? _previousStatus;

    private Border CardZone(Border border, AzureItem item)
    {
        _zones.Add(border, new(Item: item));
        return border;
    }

    private Border LaneZone(StackPanel column, string state)
    {
        var border = new Border { Child = column, MinHeight = 300, Padding = new Thickness(4),
            CornerRadius = new CornerRadius(10), BorderBrush = Brushes.Transparent,
            BorderThickness = new Thickness(2), Background = Brushes.Transparent };
        _zones.Add(border, new(State: state));
        return border;
    }

    private void BindCardDragging()
    {
        _dropStrip.IsVisible = false;
        foreach (var kind in Enum.GetValues<Destination>())
        {
            var target = new Border { BorderBrush = Paint(Rule), BorderThickness = new Thickness(2),
                CornerRadius = new CornerRadius(7), Background = Paint(Mint), Padding = new Thickness(8, 5),
                Child = Text(Label(kind), 13, Night, true) };
            _zones.Add(target, new(Menu: kind));
            _dropStrip.Children.Add(target);
        }
        _content.AddHandler(PointerPressedEvent, Begin, RoutingStrategies.Tunnel, true);
        _content.AddHandler(PointerMovedEvent, Drag, RoutingStrategies.Tunnel, true);
        _content.AddHandler(PointerReleasedEvent, Release, RoutingStrategies.Tunnel, true);
        _content.PointerCaptureLost += (_, args) =>
        {
            if (args.Source == _content && _pointer == args.Pointer) EndDrag();
        };
        _content.AddHandler(KeyDownEvent, (_, args) =>
        {
            if (_pointer == null || args.Key != Key.Escape) return;
            args.Handled = true;
            EndDrag();
        }, RoutingStrategies.Tunnel);
    }

    private (Border, Zone)? Hit(PointerEventArgs args)
    {
        var here = args.GetPosition(_content);
        for (var v = _content.InputHitTest(here) as Visual; v != null; v = v.GetVisualParent())
            if (v is Border border && _zones.TryGetValue(border, out var zone)) return (border, zone);
        return null;
    }

    private void Begin(object? sender, PointerPressedEventArgs args)
    {
        if (_busy || _source?.CanWrite != true || _pointer != null ||
            args.GetCurrentPoint(_content).Properties.PointerUpdateKind != PointerUpdateKind.LeftButtonPressed) return;
        _start = args.GetPosition(_content);
        _drag = Hit(args)?.Item2.Item;
    }

    private Drop? Target(PointerEventArgs args, AzureItem from)
    {
        if (Hit(args) is not (var border, var zone)) { Highlight(null); return null; }
        Drop? result = null;
        if (zone.Menu is { } kind) result = new(kind, null, Label(kind));
        else if (_byState && (zone.State ?? zone.Item?.State) is string state && state != from.State)
            result = new(Destination.State, new SetState(state), $"變更狀態為 {state}");
        else if (zone.Item is { } target)
        {
            if (!_byState && SprintMoves.Accepts(from, target) && from.Parent != target.Id)
                result = new(Destination.Parent, new SetParent(target), $"更換父項為 #{target.Id}");
            else if (_sprint != null && _sprint.Path == from.Iteration &&
                from.State == target.State && SprintMoves.Siblings(from, target))
            {
                bool after = args.GetPosition(border).Y >= border.Bounds.Height / 2;
                result = new(Destination.Order, new SetOrder(_sprint, target, after),
                    $"移到 #{target.Id} 的{(after ? "後面" : "前面")}");
            }
        }
        Highlight(result == null ? null : border);
        return result;
    }

    private void Drag(object? sender, PointerEventArgs args)
    {
        if (_drag is not { } card) return;
        if (!args.GetCurrentPoint(_content).Properties.IsLeftButtonPressed || _busy) { EndDrag(); return; }
        if (_pointer == null)
        {
            if (((Vector)(args.GetPosition(_content) - _start)).Length < 6) return;
            _pointer = args.Pointer;
            args.Pointer.Capture(_content);
            _dropStrip.IsVisible = true;
            _counter.IsVisible = false;
            _previousStatus = _status.Text;
        }
        if (args.Pointer != _pointer) return;
        var drop = Target(args, card);
        Status($"移動 #{card.Id}   ·   " + (drop?.Hint ?? "拖至狀態欄、相容父項或上方目標，Esc 取消"));
        args.Handled = true;
    }

    private void Highlight(Border? border)
    {
        if (_activeZone == border) return;
        if (_activeZone != null) _activeZone.BorderBrush = _normalStroke;
        _activeZone = border;
        _normalStroke = border?.BorderBrush;
        if (border != null) border.BorderBrush = Paint(Green);
    }

    private void EndDrag()
    {
        _drag = null;
        var pointer = _pointer;
        _pointer = null;
        Highlight(null);
        _dropStrip.IsVisible = false;
        _counter.IsVisible = true;
        if (_previousStatus != null) _status.Text = _previousStatus;
        _previousStatus = null;
        if (pointer?.Captured == _content) pointer.Capture(null);
    }

    private void Release(object? sender, PointerReleasedEventArgs args)
    {
        if (args.InitialPressMouseButton != MouseButton.Left) return;
        if (_drag is not { } card || _pointer == null) { _drag = null; return; }
        if (args.Pointer != _pointer) return;
        var drop = Target(args, card);
        EndDrag();
        args.Handled = true;
        if (drop != null) _ = MoveAsync(card, drop.Kind, drop.Change);
    }
}
