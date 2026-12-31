using Avalonia;
using Avalonia.Controls;
using Avalonia.Input;
using Avalonia.Media;
using Avalonia.VisualTree;
using ProductBacklog.Domains;
using static WorkflowBoard.Desktop.Ui;

namespace WorkflowBoard.Desktop;

public sealed partial class MainWindow
{
    private sealed record LocalDrop(int Column, Item? Relative = null, bool After = false);

    private static int StageColumn(ItemFlow flow, string state) =>
        flow.States.First(x => x.Id == state).Category == "closed" ? 2 : state == flow.Initial ? 0 : 1;

    private void BindBoardDrag(Grid grid, DesktopSnapshot data, TextBlock status)
    {
        Border? highlighted = null;
        IBrush? normal = null;
        var hint = "";
        var active = false;

        static (Button? Card, Border? Lane) Hit(Grid board, PointerEventArgs args)
        {
            Button? card = null;
            for (var v = board.InputHitTest(args.GetPosition(board)) as Visual; v != null && v != board; v = v.GetVisualParent())
            {
                if (v is Button { Tag: Item } button) card = button;
                if (v is Border { Tag: int } lane) return (card, lane);
            }
            return (null, null);
        }

        void Highlight(Border? lane)
        {
            if (highlighted == lane) return;
            if (highlighted != null) highlighted.BorderBrush = normal;
            highlighted = lane;
            normal = lane?.BorderBrush;
            if (lane != null) lane.BorderBrush = Paint(Green);
        }

        LocalDrop? Preview(Item card, PointerEventArgs args)
        {
            if (!active) { hint = status.Text ?? ""; active = true; }
            var (target, lane) = Hit(grid, args);
            var flow = data.Backlog.Flows[card.Kind];
            var original = StageColumn(flow, card.StateId);
            LocalDrop? drop = null;
            if (!_writing && ReferenceEquals(_current, data) && lane?.Tag is int column)
            {
                if (original != column && flow.Transitions.Any(t => t.From == card.StateId && StageColumn(flow, t.To) == column))
                    drop = new LocalDrop(column);
                else if (original == column && target?.Tag is Item relative && relative.Id != card.Id &&
                         card.ParentId == relative.ParentId)
                    drop = new LocalDrop(column, relative, args.GetPosition(target).Y >= target.Bounds.Height / 2);
            }
            Highlight(drop == null ? null : lane);
            status.Text = drop switch
            {
                { Relative: Item item } => $"移至「{item.Title}」的{(drop.After ? "後面" : "前面")}",
                not null => "放開後確認變更階段",
                _ => "請拖至可到達的階段或同層卡片，Esc 取消"
            };
            return drop;
        }

        void Commit(Item item, LocalDrop drop)
        {
            if (drop.Relative is not { } relative)
            {
                Transition(data, item, drop.Column);
                return;
            }
            var before = drop.After
                ? data.Backlog.Items.Where(x => x.ParentId == item.ParentId && x.Id != item.Id)
                    .SkipWhile(x => x.Id != relative.Id).Skip(1).FirstOrDefault()?.Id
                : relative.Id;
            _ = SavePlanningAsync(data, new MoveBacklogItem(item.Id, before));
        }

        grid.Tag = new CardDrag<Item, LocalDrop>(grid, item => (item.Kind, Short(item.Id), item.Title),
            args => _writing || HasDraft ? null : Hit(grid, args).Card?.Tag as Item,
            Preview, Commit, () => { Highlight(null); status.Text = hint; active = false; });
    }
}
