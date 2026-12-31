using System.Runtime.CompilerServices;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Input;
using Avalonia.Media;
using Avalonia.VisualTree;
using SourceObservation.Applications.Sprints;
using static WorkflowBoard.Desktop.Ui;
using static WorkflowBoard.Desktop.SprintVisuals;

namespace WorkflowBoard.Desktop;

internal sealed partial class ExternalSprintView
{
    private enum Destination { State, Order, Parent, Sprint }
    private sealed record Zone(AzureItem? Item = null, string? State = null, Destination? Menu = null);
    private sealed record Drop(Destination Kind, SprintMove? Change, string Hint);

    private readonly ConditionalWeakTable<Border, Zone> _zones = new();
    private readonly StackPanel _dropStrip = Row(6);
    private CardDrag<AzureItem, Drop>? _drag;
    private Border? _activeZone;
    private IBrush? _normalStroke;
    private string? _previousStatus;

    private Border CardZone(Border border, AzureItem item)
    {
        _zones.Add(border, new(Item: item));
        if (_source?.CanWrite == true) border.Cursor = new Cursor(StandardCursorType.Hand);
        border.Tapped += (_, args) =>
        {
            for (var v = args.Source as Visual; v != null && v != border; v = v.GetVisualParent())
                if (v is Button) return;
            args.Handled = true;
            if (!_busy) _ = InspectAsync(item.Id);
        };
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
        _drag = new CardDrag<AzureItem, Drop>(_content, item => (item.Type, item.Id.ToString(), item.Title),
            args => _busy || _source?.CanWrite != true ? null : Hit(args, picking: true)?.Item2.Item,
            Preview, (card, drop) => _ = MoveAsync(card, drop.Kind, drop.Change), EndDrag);
    }

    private (Border, Zone)? Hit(PointerEventArgs args, bool picking = false)
    {
        var here = args.GetPosition(_content);
        for (var v = _content.InputHitTest(here) as Visual; v != null; v = v.GetVisualParent())
        {
            if (picking && v is Button button && button.Tag is not AzureItem) return null;
            if (v is Border border && _zones.TryGetValue(border, out var zone)) return (border, zone);
        }
        return null;
    }

    private Drop? Preview(AzureItem card, PointerEventArgs args)
    {
        if (_busy || _source?.CanWrite != true) return null;
        if (!_dropStrip.IsVisible)
        {
            _dropStrip.IsVisible = true;
            _counter.IsVisible = false;
            _previousStatus = _status.Text;
        }
        var drop = Target(args, card);
        Status($"移動 #{card.Id}   ·   " + (drop?.Hint ?? "拖至狀態欄、相容父項或上方目標，Esc 取消"));
        return drop;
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
        Highlight(null);
        _dropStrip.IsVisible = false;
        _counter.IsVisible = true;
        if (_previousStatus != null) _status.Text = _previousStatus;
        _previousStatus = null;
    }
}
