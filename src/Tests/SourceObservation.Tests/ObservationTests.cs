using ProductRegistry.Applications;
using SourceObservation.Domains;
using WorkflowBoard.Sqlite;
using Xunit;

namespace SourceObservation.Tests;

public sealed class ObservationTests
{
    private const string Time = "2026-12-12T10:00:00.000Z";
    private static ObservedPbi Card(string repo) => new(repo, "same-id", 12, "接手工作", "v1", Time, "open", null);

    [Fact]
    public void IdenticalIssueNumbersFromDifferentRepositoriesRemainSeparate()
    {
        var observed = CatalogSnapshot.Empty.Replace(0, new("partial", Time, [Card("repo-A"), Card("repo-B")]));
        Assert.Equal(2, observed.Pbis.Count);
        Assert.Equal("partial", observed.Coverage);
        Assert.Throws<ArgumentException>(() => observed.Replace(1, new("complete", Time, [Card("repo-A"), Card("repo-A")])));
        Assert.Equal(1, observed.Revision);
    }

    [Fact]
    public void UnknownAndConfirmedEmptyAreDistinguishableAfterReopeningTheStore()
    {
        var directory = Directory.CreateTempSubdirectory("board-catalog-");
        var path = Path.Combine(directory.FullName, "board.sqlite");
        try
        {
            var db = new BoardDatabase(path);
            SqliteProductRegistry.Initialize(db);
            SqliteProductCatalog.Initialize(db);
            var registry = new ProductRegistryService(new SqliteProductRegistry(db));
            var product = Guid.NewGuid();
            registry.Change(new(product, Guid.NewGuid(), 0, "產品甲", RegistrationAction.Create));
            var store = new SqliteProductCatalog(db);
            Assert.Null(store.Read(product).ObservedAt);
            Assert.Equal("unknown", store.Read(product).Coverage);
            var operation = Guid.NewGuid();
            var observation = new CatalogObservation("complete", Time, []);
            var saved = store.Replace(product, operation, 0, observation, "owner");
            Assert.True(saved.Accepted);
            var reopened = new SqliteProductCatalog(new BoardDatabase(path));
            Assert.Equal(saved, reopened.Find(product, operation));
            Assert.Equal(saved, reopened.Replace(product, operation, 0, observation, "owner"));
            Assert.Equal(409, reopened.Replace(product, Guid.NewGuid(), 0, new("partial", Time, [Card("repo")]), "owner").Status);
            var result = reopened.Read(product);
            Assert.Equal("complete", result.Coverage);
            Assert.Equal(Time, result.ObservedAt);
            Assert.Empty(result.Pbis);
            Assert.Equal(1, result.Revision);
        }
        finally
        {
            Microsoft.Data.Sqlite.SqliteConnection.ClearAllPools();
            directory.Delete(recursive:true);
        }
    }
}
