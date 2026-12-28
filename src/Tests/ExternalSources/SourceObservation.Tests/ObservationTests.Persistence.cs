using Microsoft.Data.Sqlite;
using ProductRegistry.Applications;
using ProductRegistry.Sqlite;
using SourceObservation.Applications;
using SourceObservation.Domains;
using SourceObservation.Sqlite;
using SqliteSupport;
using Xunit;

namespace SourceObservation.Tests;

public sealed partial class ObservationTests
{
    [Fact]
    public void UnknownAndConfirmedEmptyAreDistinguishableAfterReopeningTheStore()
    {
        using var catalog = GivenProductWithoutObservations();

        var initial = WhenReadingCoverage(catalog);
        ThenCoverageIsUnknown(initial);

        var receipt = WhenConfirmingThereAreNoIssues(catalog);
        var reopened = WhenReopeningCatalog(catalog);

        ThenReplayingConfirmationReturnsOriginalReceipt(reopened, catalog, receipt);

        var stale = WhenSubmittingAnOutdatedObservation(reopened, catalog);
        ThenStaleReplacementCannotUndoConfirmedEmpty(stale, reopened, catalog);
    }

    private static ProductCatalog GivenProductWithoutObservations() => new();

    private static CatalogSnapshot WhenReadingCoverage(ProductCatalog catalog) => catalog.Store.Read(catalog.Product);

    private static void ThenCoverageIsUnknown(CatalogSnapshot snapshot)
    {
        Assert.Null(snapshot.ObservedAt);
        Assert.Equal("unknown", snapshot.Coverage);
    }

    private static CatalogReceipt WhenConfirmingThereAreNoIssues(ProductCatalog catalog) =>
        catalog.Store.Replace(catalog.Product, catalog.Operation, 0, catalog.EmptyObservation, "owner");

    private static SqliteProductCatalog WhenReopeningCatalog(ProductCatalog catalog) =>
        new(new BoardDatabase(catalog.DatabasePath));

    private static void ThenReplayingConfirmationReturnsOriginalReceipt(SqliteProductCatalog reopened, ProductCatalog catalog,
        CatalogReceipt saved)
    {
        Assert.True(saved.Accepted);
        Assert.Equal(saved, reopened.Find(catalog.Product, catalog.Operation));
        Assert.Equal(saved, reopened.Replace(catalog.Product, catalog.Operation, 0, catalog.EmptyObservation, "owner"));
    }

    private static CatalogReceipt WhenSubmittingAnOutdatedObservation(SqliteProductCatalog reopened, ProductCatalog catalog) =>
        reopened.Replace(catalog.Product, Guid.NewGuid(), 0, new("partial", Time, [Card("repo")]), "owner");

    private static void ThenStaleReplacementCannotUndoConfirmedEmpty(CatalogReceipt stale, SqliteProductCatalog reopened, ProductCatalog catalog)
    {
        Assert.Equal(409, stale.Status);
        var result = reopened.Read(catalog.Product);
        Assert.Equal("complete", result.Coverage);
        Assert.Equal(Time, result.ObservedAt);
        Assert.Empty(result.Pbis);
        Assert.Equal(1, result.Revision);
    }

    private sealed class ProductCatalog : IDisposable
    {
        private readonly DirectoryInfo _directory = Directory.CreateTempSubdirectory("board-catalog-");
        public string DatabasePath => Path.Combine(_directory.FullName, "board.sqlite");
        public Guid Product { get; } = Guid.NewGuid();
        public Guid Operation { get; } = Guid.NewGuid();
        public CatalogObservation EmptyObservation { get; } = new("complete", Time, []);
        public SqliteProductCatalog Store { get; }

        public ProductCatalog()
        {
            var db = new BoardDatabase(DatabasePath);
            SqliteProductRegistry.Initialize(db);
            SqliteProductCatalog.Initialize(db);
            var registry = new ProductRegistryService(new SqliteProductRegistry(db));
            registry.Change(new(Product, Guid.NewGuid(), 0, "產品甲", RegistrationAction.Create));
            Store = new SqliteProductCatalog(db);
        }

        public void Dispose()
        {
            using var connection = new SqliteConnection(new SqliteConnectionStringBuilder { DataSource = DatabasePath }.ToString());
            SqliteConnection.ClearPool(connection);
            _directory.Delete(recursive: true);
        }
    }
}
