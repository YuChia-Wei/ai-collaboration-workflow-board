namespace SourceObservation.Applications.Sprints;

public sealed class SprintFilterIndex
{
    private static readonly StringComparer Names = StringComparer.OrdinalIgnoreCase;
    public SortedSet<string> Areas { get; } = new(Names);
    public SortedSet<string> People { get; } = new(Names);

    public static string Identity(AzureItem item) => (item.AssignedName, item.AssignedTo) switch
    {
        (null or "", "") => "未指派",
        (null or "", var account) => account,
        (var name, "") => name,
        (var name, var account) => name == account ? name : $"{name} <{account}>"
    };

    public SprintFilterIndex(IEnumerable<AzureItem> rows)
    {
        foreach (var item in rows)
        {
            var path = item.Area;
            while (path.Length > 0 && Areas.Add(path))
            {
                var i = path.LastIndexOf('\\');
                if (i < 0) break;
                path = path[..i];
            }
            People.Add(Identity(item));
        }
    }

    public Func<AzureItem, bool> Predicate(string area, string assignee, string kind, string query = "")
    {
        const StringComparison compare = StringComparison.OrdinalIgnoreCase;
        var fullArea = Areas.Contains(area);
        var prefix = area + "\\";
        var person = People.Contains(assignee);
        return item =>
        {
            if (kind != "" && !Names.Equals(item.Type, kind)) return false;
            if (area != "" && (fullArea
                ? !Names.Equals(area, item.Area) && !item.Area.StartsWith(prefix, compare)
                : !item.Area.Contains(area, compare))) return false;
            if (assignee != "" && (person ? !Names.Equals(assignee, Identity(item)) : !Identity(item).Contains(assignee, compare))) return false;
            return query == "" || item.Title.Contains(query, compare) || item.Type.Contains(query, compare) ||
                item.Id.ToString().Contains(query, compare) || item.Tags.Contains(query, compare) ||
                Identity(item).Contains(query, compare) || item.Area.Contains(query, compare) || item.State.Contains(query, compare);
        };
    }
}
