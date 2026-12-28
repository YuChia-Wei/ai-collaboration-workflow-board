using SourceObservation.Domains;
using Xunit;

namespace SourceObservation.Tests;

public sealed partial class ObservationTests
{
    private const string Time = "2026-12-12T10:00:00.000Z";

    [Fact]
    public void IdenticalIssueNumbersFromDifferentRepositoriesRemainSeparate()
    {
        var issues = GivenSameIssueNumberIn("repo-A", "repo-B");

        var observed = WhenObservingBothRepositories(issues);
        ThenBothIssuesAreVisibleInPartialCoverage(observed);

        var error = WhenRepeatingAnIssueFromOneRepository(observed, "repo-A");
        ThenDuplicateIsRejectedWithoutAdvancingRevision(error, observed);
    }

    private static ObservedPbi Card(string repo) => new(repo, "same-id", 12, "接手工作", "v1", Time, "open", null);

    private static CatalogObservation GivenSameIssueNumberIn(string first, string second) =>
        new("partial", Time, [Card(first), Card(second)]);

    private static CatalogSnapshot WhenObservingBothRepositories(CatalogObservation issues) =>
        CatalogSnapshot.Empty.Replace(0, issues);

    private static void ThenBothIssuesAreVisibleInPartialCoverage(CatalogSnapshot observed)
    {
        Assert.Equal(2, observed.Pbis.Count);
        Assert.Equal("partial", observed.Coverage);
    }

    private static Exception? WhenRepeatingAnIssueFromOneRepository(CatalogSnapshot observed, string repo) =>
        Record.Exception(() => observed.Replace(1, new("complete", Time, [Card(repo), Card(repo)])));

    private static void ThenDuplicateIsRejectedWithoutAdvancingRevision(Exception? error, CatalogSnapshot observed)
    {
        Assert.IsType<ArgumentException>(error);
        Assert.Equal(1, observed.Revision);
    }
}
