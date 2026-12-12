using Delivery.Applications;
using Delivery.Domains;
using Microsoft.Data.Sqlite;
using ProductRegistry.Applications;
using WorkflowBoard.Sqlite;
using Xunit;

namespace Delivery.Tests;

public sealed class DeliveryPersistenceTests
{
    [Fact]
    public async Task Competing_changes_and_durable_operation_replay_are_scoped_to_product()
    {
        var folder = Path.Combine(Environment.GetEnvironmentVariable("BOARD_BROWSER_SCRATCH") ?? Path.GetTempPath(),
            "delivery-tests-" + Guid.NewGuid().ToString("N"));
        var path = Path.Combine(folder, "board.sqlite");
        try
        {
            var database = new BoardDatabase(path);
            SqliteDelivery.Initialize(database);
            SqliteProductRegistry.Initialize(database);
            var registry = new ProductRegistryService(new SqliteProductRegistry(database));
            var first = Guid.NewGuid();
            var second = Guid.NewGuid();
            foreach (var id in new[] { first, second })
                registry.Change(new(id, Guid.NewGuid(), 0, "測試產品", RegistrationAction.Create));
            var store = new SqliteDelivery(database);
            var a = new DeliveryOperation(first, Guid.NewGuid(), 0, "local-owner", new SetEnvironment("a", "QA A", "", false));
            var b = a with { OperationId = Guid.NewGuid(), Change = new SetEnvironment("b", "QA B", "", false) };
            using var gate = new Barrier(2);
            Task<DeliveryReceipt> Run(DeliveryOperation command) => Task.Run(() => { gate.SignalAndWait(); return store.Execute(command); });
            var receipts = await Task.WhenAll(Run(a), Run(b));
            var accepted = Assert.Single(receipts, r => r.Accepted);
            var refused = Assert.Single(receipts, r => !r.Accepted);
            Assert.Equal("revision_conflict", refused.Error);
            Assert.Equal(409, refused.Status);
            var winning = accepted.OperationId == a.OperationId ? a : b;
            var reopened = new SqliteDelivery(new BoardDatabase(path));
            Assert.Equal(accepted, reopened.FindReceipt(first, winning.OperationId));
            Assert.Equal(accepted, reopened.Execute(winning));
            Assert.Throws<DeliveryConflict>(() => reopened.Execute(winning with { ExpectedRevision = 1 }));
            Assert.Equal(1, reopened.Get(first).Revision);
            Assert.Single(reopened.Get(first).Environments);
            Assert.Null(reopened.FindReceipt(second, winning.OperationId));
            Assert.True(reopened.Execute(winning with { ProductId = second }).Accepted);
        }
        finally
        {
            using var connection = new SqliteConnection(new SqliteConnectionStringBuilder { DataSource = path }.ToString());
            SqliteConnection.ClearPool(connection);
            if (Directory.Exists(folder)) Directory.Delete(folder, recursive: true);
        }
    }
}
