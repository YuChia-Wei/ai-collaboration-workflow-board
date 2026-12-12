using System.Collections.Immutable;
using System.Text.RegularExpressions;
using ArchPrecept.Contracts.Domain;

namespace ProductBacklog.Domains;

public sealed record FlowState(string Id, string Label, string Category) : IValueObject;
public sealed record FlowTransition(string From, string To, string Mode) : IValueObject;

public sealed partial record ItemFlow(string Initial, IImmutableList<FlowState> States, IImmutableList<FlowTransition> Transitions)
{
    [GeneratedRegex(@"\A[a-z][a-z0-9_-]{0,63}\z", RegexOptions.CultureInvariant)]
    private static partial Regex StateIdPattern();

    public static Dictionary<string, ItemFlow> Defaults() => new()
    {
        ["Epic"] = CreateDefault(["new", "active", "done"]),
        ["Feature"] = CreateDefault(["new", "active", "validating", "done"]),
        ["User Story"] = CreateDefault(["new", "active", "testing", "done"]),
        ["Task"] = CreateDefault(["new", "active", "done"]),
        ["Bug"] = CreateDefault(["new", "triaged", "active", "retesting", "done"], bug: true)
    };

    private static ItemFlow CreateDefault(string[] path, bool bug = false)
    {
        var states = path.Select(id => new FlowState(id, char.ToUpperInvariant(id[0]) + id[1..], id == "done" ? "closed" : "open")).ToArray();
        var edges = path.Zip(path.Skip(1), (from, to) => new FlowTransition(from, to, "normal")).ToList();
        edges.Add(new FlowTransition("done", "active", "normal"));
        if (path.Length > 3) edges.Add(new FlowTransition(path[^2], "active", "normal"));
        if (bug) edges.Add(new FlowTransition("triaged", "done", "bug_resolution"));
        return new ItemFlow(path[0], states.ToImmutableList(), edges.ToImmutableList());
    }

    public void Validate(string kind, IEnumerable<Item> inUse)
    {
        if (States is not { Count: >= 2 and <= 32 } || Transitions is not { Count: <= 256 })
            throw new ArgumentException("流程需要 2–32 個階段及至多 256 個轉換。");
        var byId = new Dictionary<string, FlowState>(StringComparer.Ordinal);
        foreach (var s in States)
        {
            if (s is null || string.IsNullOrEmpty(s.Id) || !StateIdPattern().IsMatch(s.Id) ||
                s.Id is "constructor" or "prototype" || string.IsNullOrWhiteSpace(s.Label) || s.Label.Length > 100 ||
                s.Category is not ("open" or "closed") || !byId.TryAdd(s.Id, s))
                throw new ArgumentException("流程階段的識別碼、顯示名稱或分類無效。");
        }
        if (string.IsNullOrEmpty(Initial) || !byId.TryGetValue(Initial, out var first) || first.Category != "open" ||
            !States.Any(s => s.Category == "closed"))
            throw new ArgumentException("初始階段須為 open，且流程至少需要一個 closed 階段。");

        var pairs = new HashSet<(string, string)>();
        foreach (var edge in Transitions)
        {
            if (edge is null || edge.From is null || edge.To is null ||
                !byId.TryGetValue(edge.From, out var from) || !byId.TryGetValue(edge.To, out var to) ||
                from.Id == to.Id || !pairs.Add((from.Id, to.Id)))
                throw new ArgumentException("流程包含無效或重複的轉換。");
            if (edge.Mode != "normal" && !(edge.Mode == "bug_resolution" && kind == "Bug" &&
                    from.Category == "open" && to.Category == "closed"))
                throw new ArgumentException("此轉換的處置方式無效。");
        }
        var forward = Transitions.ToLookup(e => e.From, e => e.To);
        var reverse = Transitions.ToLookup(e => e.To, e => e.From);
        var closed = States.Where(s => s.Category == "closed").Select(s => s.Id).ToArray();
        if (Reachable([Initial], forward) != States.Count || Reachable(closed, reverse) != States.Count)
            throw new ArgumentException("每個階段都必須能從初始階段抵達並可走到結束階段。");
        if (closed.Any(id => !forward[id].Any(next => byId[next].Category == "open")))
            throw new ArgumentException("每個結束階段都需要直接重開至 open 階段的轉換。");
        if (inUse.Any(item => !byId.TryGetValue(item.StateId, out var state) || state.Category != item.Status))
            throw new BacklogConflict("使用中的階段必須保留原識別碼及分類。");
    }

    private static int Reachable(IEnumerable<string> start, ILookup<string, string> edges)
    {
        var seen = start.ToHashSet(StringComparer.Ordinal);
        var queue = new Queue<string>(seen);
        while (queue.TryDequeue(out var id))
            foreach (var next in edges[id])
                if (seen.Add(next)) queue.Enqueue(next);
        return seen.Count;
    }
}
