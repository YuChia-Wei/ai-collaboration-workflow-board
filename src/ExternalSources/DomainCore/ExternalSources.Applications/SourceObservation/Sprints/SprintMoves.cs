namespace SourceObservation.Applications.Sprints;

// Each command changes one work item and one concern. In particular, changing a parent
// never also moves the child to another area or iteration.
public abstract record SprintMove;
public sealed record SetState(string State) : SprintMove;
public sealed record SetIteration(Iteration Iteration) : SprintMove;
public sealed record SetParent(AzureItem? Target) : SprintMove;
public sealed record SetOrder(Iteration Iteration, AzureItem Neighbor, bool After) : SprintMove;

public static class SprintMoves
{
    public const string Conflict = "工作項目或移動目標已變更，請重新整理後再試。";
    public static bool Accepts(AzureItem child, AzureItem parent) =>
        child.Id != parent.Id && (child.Type switch
        {
            "Task" => TaskTemplates.IsParent(parent.Type),
            "User Story" or "Bug" => parent.Type == "Feature",
            "Feature" => parent.Type == "Epic",
            _ => false
        });

    public static bool Siblings(AzureItem a, AzureItem b) =>
        a.Id != b.Id && a.Parent == b.Parent && a.Iteration == b.Iteration &&
        (a.Type == b.Type || TaskTemplates.IsParent(a.Type) && TaskTemplates.IsParent(b.Type));

    public static void Check(AzureItem expected, AzureItem? observed)
    {
        if (observed == null || expected.Id <= 0 || expected.Revision <= 0 ||
            expected.Id != observed.Id || expected.Revision != observed.Revision || expected.Type != observed.Type ||
            expected.Iteration != observed.Iteration || expected.Parent != observed.Parent || expected.State != observed.State)
            throw new SprintFault(Conflict);
    }

    public static void Validate(AzureItem before, SprintMove move)
    {
        bool valid = move switch
        {
            SetState state => !string.IsNullOrWhiteSpace(state.State) && state.State.Length <= 256 &&
                !state.State.Any(char.IsControl) && state.State != before.State,
            SetIteration target => target.Iteration.Path != before.Iteration && !string.IsNullOrWhiteSpace(target.Iteration.Path),
            SetParent parent => before.Parent != parent.Target?.Id &&
                (parent.Target == null || Accepts(before, parent.Target)),
            SetOrder order => Siblings(before, order.Neighbor) && before.State == order.Neighbor.State &&
                order.Iteration.Path == before.Iteration,
            _ => false
        };
        if (!valid) throw new SprintFault("移動目標無效。排序限同一迭代、狀態及父項下的同層項目。");
    }

    public static (int Previous, int Next) Position(AzureItem before, SetOrder move, AzureItem[] rows)
    {
        Check(before, rows.FirstOrDefault(i => i.Id == before.Id));
        Check(move.Neighbor, rows.FirstOrDefault(i => i.Id == move.Neighbor.Id));
        // Use the whole sibling order, including items hidden by a search or another lane.
        var siblings = rows.Where(i => Siblings(before, i)).Select(i => i.Id).ToArray();
        int index = Array.IndexOf(siblings, move.Neighbor.Id);
        if (index < 0) throw new SprintFault(Conflict);
        if (move.After) index++;
        return (index == 0 ? 0 : siblings[index - 1], index == siblings.Length ? 0 : siblings[index]);
    }
}
