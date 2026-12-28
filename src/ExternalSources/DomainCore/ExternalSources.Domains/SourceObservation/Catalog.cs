using System.Globalization;
using System.Text.Json.Serialization;

namespace SourceObservation.Domains;

[JsonUnmappedMemberHandling(JsonUnmappedMemberHandling.Disallow)]
public sealed record ObservedPbi(string RepositoryId, string IssueId, long Number, string Title,
    string SourceVersion, string ObservedAt, string IssueState, string? ProjectStatus);

[JsonUnmappedMemberHandling(JsonUnmappedMemberHandling.Disallow)]
public sealed record CatalogObservation(string Coverage, string? ObservedAt, IReadOnlyList<ObservedPbi> Pbis);

public sealed record CatalogSnapshot(int Revision, string Coverage, string? ObservedAt, IReadOnlyList<ObservedPbi> Pbis)
{
    public static CatalogSnapshot Empty { get; } = new(0, "unknown", null, []);

    public CatalogSnapshot Replace(int expectedRevision, CatalogObservation observation)
    {
        if (expectedRevision != Revision)
            throw new CatalogConflict("revision_conflict");
        if (observation.Coverage is not ("unknown" or "complete" or "partial" or "stale")
            || !(IsTimestamp(observation.ObservedAt) || (observation.Coverage == "unknown" && observation.ObservedAt is null))
            || observation.Pbis is null || observation.Pbis.Count > 2000)
            throw new ArgumentException("invalid_catalog");
        var seen = new HashSet<(string, string)>();
        foreach (var pbi in observation.Pbis)
        {
            if (pbi is null || !Text(pbi.RepositoryId, 160) || !Text(pbi.IssueId, 160) || !Text(pbi.SourceVersion, 160)
                || !Text(pbi.Title, 300) || pbi.Number is <= 0 or > 9007199254740991L || !IsTimestamp(pbi.ObservedAt)
                || pbi.IssueState is not ("open" or "closed") || (pbi.ProjectStatus is not null && !Text(pbi.ProjectStatus, 160))
                || !seen.Add((pbi.RepositoryId, pbi.IssueId)))
                throw new ArgumentException("invalid_catalog");
        }
        return new(checked(Revision + 1), observation.Coverage, observation.ObservedAt, observation.Pbis.ToArray());
    }

    private static bool Text(string? value, int max) => !string.IsNullOrWhiteSpace(value) && value.Length <= max;
    private static bool IsTimestamp(string? value) => DateTimeOffset.TryParseExact(value,
        "yyyy-MM-dd'T'HH:mm:ss.fff'Z'", CultureInfo.InvariantCulture, DateTimeStyles.AssumeUniversal, out _);
}

public sealed class CatalogConflict(string message) : Exception(message);
