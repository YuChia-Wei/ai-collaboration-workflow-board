using System.Security.Cryptography;
using System.Text.Json;
using Delivery.Applications;
using Delivery.Domains;
using Microsoft.Data.Sqlite;
using ProductBacklog.Domains;
using ProductRegistry.Applications;
using Delivery.Sqlite;
using ProductBacklog.Sqlite;
using ProductRegistry.Sqlite;
using SqliteSupport;
using WorkflowBoard.Composition;
using Xunit;

namespace Delivery.Tests;

public sealed class DeliveryPersistenceTests : IDisposable
{
    private readonly string _folder = Path.Combine(Environment.GetEnvironmentVariable("BOARD_BROWSER_SCRATCH") ?? Path.GetTempPath(),
        "delivery-tests-" + Guid.NewGuid().ToString("N"));
    private string DatabasePath => Path.Combine(_folder, "board.sqlite");

    public void Dispose()
    {
        using var connection = new SqliteConnection(new SqliteConnectionStringBuilder { DataSource = DatabasePath }.ToString());
        SqliteConnection.ClearPool(connection);
        if (Directory.Exists(_folder)) Directory.Delete(_folder, recursive: true);
    }

    private BoardDatabase CreateDatabase(params Guid[] products)
    {
        var database = new BoardDatabase(DatabasePath);
        SqliteDelivery.Initialize(database);
        SqliteProductRegistry.Initialize(database);
        var registry = new ProductRegistryService(new SqliteProductRegistry(database));
        foreach (var id in products)
            registry.Change(new(id, Guid.NewGuid(), 0, "測試產品", RegistrationAction.Create));
        return database;
    }

    [Fact]
    public void Attempts_reopen_with_product_scoped_handoff_links()
    {
        var (store, linked, other, item) = GivenHandoffForOnlyTheFirstOfTwoProducts();

        var receipt = WhenRecordingAttempt(store, linked);
        var foreign = WhenUsingHandoffInAnotherProduct(store, linked, other);

        ThenOnlyTheOwningProductHasAnAttempt(store, other, receipt, foreign);
        ThenReopeningPreservesTheLinkAndRejectsAChangedReplay(linked, item, receipt);
    }

    [Fact]
    public void Existing_attempt_without_a_link_reads_and_replays_without_rewriting_history()
    {
        var legacy = GivenAttemptRecordedBeforeHandoffLinksExisted();

        var receipt = WhenReplayingLegacyAttempt(legacy);

        ThenOriginalReceiptAndUnlinkedHistoryAreUnchanged(legacy, receipt);
    }

    [Fact]
    public async Task Competing_changes_and_durable_operation_replay_are_scoped_to_product()
    {
        var (first, second, otherProduct) = GivenTwoEnvironmentsProposedAtOneRevision();

        var receipts = await WhenBothChangesCompete(first, second);

        var winner = ThenOneWinsAndOneConflicts(receipts, first, second);
        ThenReceiptSurvivesRestartAndBelongsToOneProduct(winner, otherProduct);
    }

    private (IDelivery, DeliveryOperation, Guid, Guid) GivenHandoffForOnlyTheFirstOfTwoProducts()
    {
        var first = Guid.NewGuid();
        var second = Guid.NewGuid();
        var database = CreateDatabase(first, second);
        SqliteProductBacklog.Initialize(database);
        var backlog = new SqliteProductBacklog(database);
        var store = BoardStorage.CreateDelivery(database);
        var item = Guid.NewGuid();
        foreach (var id in new[] { first, second })
        {
            Assert.True(backlog.Execute(new(id, Guid.NewGuid(), 0, "owner", new CreateBacklogItem(item, "Epic", "預約")),
                DateTimeOffset.UtcNow).Accepted);
            Assert.True(store.Execute(new(id, Guid.NewGuid(), 0, "owner", new SetEnvironment("qa", "QA", "", false))).Accepted);
        }
        SelectOutcome[] scope = [new(item, "預約", true, "full")];
        Assert.True(store.Execute(new(first, Guid.NewGuid(), 1, "owner", new DraftHandoff("a", "v1", "甲", scope))).Accepted);
        var attempt = new RecordAttempt("a1", "qa", "v1", "deploy", null, "succeeded", "log", "2026-12-01T01:00:00.000Z", scope);
        var linked = new DeliveryOperation(first, Guid.NewGuid(), 2, "owner", attempt with { HandoffId = "a" });
        return (store, linked, second, item);
    }

    private static DeliveryReceipt WhenRecordingAttempt(IDelivery store, DeliveryOperation linked) => store.Execute(linked);

    private static DeliveryReceipt WhenUsingHandoffInAnotherProduct(IDelivery store, DeliveryOperation linked, Guid second) =>
        store.Execute(linked with { ProductId = second, ExpectedRevision = 1 });

    private static void ThenOnlyTheOwningProductHasAnAttempt(IDelivery store, Guid second, DeliveryReceipt receipt, DeliveryReceipt foreign)
    {
        Assert.True(receipt.Accepted);
        Assert.Equal((404, "handoff_not_found", 1), (foreign.Status, foreign.Error, foreign.Revision));
        Assert.Empty(store.Get(second).Attempts);
    }

    private void ThenReopeningPreservesTheLinkAndRejectsAChangedReplay(DeliveryOperation linked, Guid item, DeliveryReceipt receipt)
    {
        var first = linked.ProductId;
        var attempt = ((RecordAttempt)linked.Change) with { HandoffId = null };
        var reopened = BoardStorage.CreateDelivery(new BoardDatabase(DatabasePath));
        Assert.Equal(receipt, reopened.Execute(linked));
        Assert.Equal("a", Assert.Single(reopened.GetItem(first, item, null, "qa").Attempts).HandoffId);
        Assert.Throws<DeliveryConflict>(() => reopened.Execute(linked with { Change = attempt }));
        Assert.Equal(3, reopened.Get(first).Revision);
    }

    private sealed record LegacyAttempt(DeliveryOperation Request, DeliveryReceipt Receipt, string History);

    private LegacyAttempt GivenAttemptRecordedBeforeHandoffLinksExisted()
    {
        var product = Guid.NewGuid();
        var operation = Guid.NewGuid();
        var item = Guid.NewGuid();
        var database = CreateDatabase(product);
        const string time = "2026-12-01T01:00:00.000Z";
        // Freeze the original operation and stored state independently of the current record types.
        var row = new { ItemId = item, Outcome = "預約", Included = true, Coverage = "full" };
        var data = new
        {
            AttemptId = "a1",
            EnvironmentId = "qa",
            Artifact = "v1",
            Mode = "deploy",
            PreviousId = (string?)null,
            Result = "succeeded",
            Evidence = "log",
            OccurredAt = time,
            Scope = new[] { row }
        };
        var intent = new { Actor = "owner", ExpectedRevision = 1, Type = "RecordAttempt", Data = data };
        var receipt = new DeliveryReceipt(product, operation, true, 2, 200, null);
        var history = JsonSerializer.Serialize(new
        {
            Revision = 2,
            Environments = new[] { new { data.EnvironmentId, Name = "QA", Purpose = "", Retired = false } },
            Attempts = new[] { new
            {
                data.AttemptId, data.EnvironmentId, EnvironmentName = "QA", data.Artifact, data.Mode, Effect = "install",
                data.PreviousId, data.Result, data.Evidence, data.OccurredAt, RecordedAt = time,
                Scope = new[] { new { row.ItemId, Title = "項目", SourceVersion = "1", row.Outcome, row.Included, row.Coverage } }
            } }
        });
        using var db = new SqliteConnection(new SqliteConnectionStringBuilder { DataSource = DatabasePath }.ToString());
        db.Open();
        using var cmd = db.CreateCommand();
        cmd.CommandText = """
            INSERT INTO deliveries VALUES ($id,$history);
            INSERT INTO delivery_operations VALUES ($id,$op,$digest,$receipt);
            """;
        cmd.Parameters.AddWithValue("$id", product.ToString());
        cmd.Parameters.AddWithValue("$op", operation.ToString());
        cmd.Parameters.AddWithValue("$history", history);
        cmd.Parameters.AddWithValue("$digest", Convert.ToHexString(SHA256.HashData(JsonSerializer.SerializeToUtf8Bytes(intent))));
        cmd.Parameters.AddWithValue("$receipt", JsonSerializer.Serialize(receipt));
        cmd.ExecuteNonQuery();
        SqliteDelivery.Initialize(database);
        var replay = new RecordAttempt("a1", "qa", "v1", "deploy", null, "succeeded", "log", time, [new(item, "預約", true, "full")]);
        return new LegacyAttempt(new DeliveryOperation(product, operation, 1, "owner", replay), receipt, history);
    }

    private DeliveryReceipt WhenReplayingLegacyAttempt(LegacyAttempt legacy) =>
        BoardStorage.CreateDelivery(new BoardDatabase(DatabasePath)).Execute(legacy.Request);

    private void ThenOriginalReceiptAndUnlinkedHistoryAreUnchanged(LegacyAttempt legacy, DeliveryReceipt actual)
    {
        var product = legacy.Request.ProductId;
        var store = BoardStorage.CreateDelivery(new BoardDatabase(DatabasePath));
        Assert.Equal(legacy.Receipt, actual);
        Assert.Null(Assert.Single(store.Get(product).Attempts).HandoffId);
        using var db = new SqliteConnection(new SqliteConnectionStringBuilder { DataSource = DatabasePath }.ToString());
        db.Open();
        using var cmd = db.CreateCommand();
        cmd.Parameters.AddWithValue("$id", product.ToString());
        cmd.CommandText = "SELECT body FROM deliveries WHERE product_id=$id";
        Assert.Equal(legacy.History, cmd.ExecuteScalar());
    }

    private (DeliveryOperation, DeliveryOperation, Guid) GivenTwoEnvironmentsProposedAtOneRevision()
    {
        var first = Guid.NewGuid();
        var second = Guid.NewGuid();
        CreateDatabase(first, second);
        var a = new DeliveryOperation(first, Guid.NewGuid(), 0, "local-owner", new SetEnvironment("a", "QA A", "", false));
        var b = a with { OperationId = Guid.NewGuid(), Change = new SetEnvironment("b", "QA B", "", false) };
        return (a, b, second);
    }

    private async Task<DeliveryReceipt[]> WhenBothChangesCompete(DeliveryOperation a, DeliveryOperation b)
    {
        var store = BoardStorage.CreateDelivery(new BoardDatabase(DatabasePath));
        var start = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        async Task<DeliveryReceipt> Run(DeliveryOperation command)
        {
            await start.Task;
            return store.Execute(command);
        }
        var writes = Task.WhenAll(Run(a), Run(b));
        start.SetResult();
        return await writes;
    }

    private static (DeliveryOperation, DeliveryReceipt) ThenOneWinsAndOneConflicts(DeliveryReceipt[] receipts, DeliveryOperation a, DeliveryOperation b)
    {
        var accepted = Assert.Single(receipts, r => r.Accepted);
        var refused = Assert.Single(receipts, r => !r.Accepted);
        Assert.Equal("revision_conflict", refused.Error);
        Assert.Equal(409, refused.Status);
        var winning = accepted.OperationId == a.OperationId ? a : b;
        return (winning, accepted);
    }

    private void ThenReceiptSurvivesRestartAndBelongsToOneProduct((DeliveryOperation Command, DeliveryReceipt Receipt) winner, Guid second)
    {
        var (winning, accepted) = winner;
        var first = winning.ProductId;
        var reopened = BoardStorage.CreateDelivery(new BoardDatabase(DatabasePath));
        Assert.Equal(accepted, reopened.FindReceipt(first, winning.OperationId));
        Assert.Equal(accepted, reopened.Execute(winning));
        Assert.Throws<DeliveryConflict>(() => reopened.Execute(winning with { ExpectedRevision = 1 }));
        Assert.Equal(1, reopened.Get(first).Revision);
        Assert.Single(reopened.Get(first).Environments);
        Assert.Null(reopened.FindReceipt(second, winning.OperationId));
        Assert.True(reopened.Execute(winning with { ProductId = second }).Accepted);
    }
}
