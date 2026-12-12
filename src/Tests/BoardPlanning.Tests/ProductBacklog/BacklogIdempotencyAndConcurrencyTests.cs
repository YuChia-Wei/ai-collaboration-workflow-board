using BoardPlanning.Tests.TestSupport;
using ProductBacklog.Applications;
using ProductBacklog.Domains;
using ProductRegistry.Applications;
using Xunit;

namespace BoardPlanning.Tests.ProductBacklog;

public sealed class BacklogIdempotencyAndConcurrencyTests : IDisposable
{
    private readonly TemporaryBoardDatabase _db = new();

    public void Dispose() => _db.Dispose();

    [Fact]
    public void Should_reject_missing_product_without_storing_backlog_operation_receipt()
    {
        var service = _db.CreateBacklogService();
        var missingProductId = Guid.NewGuid();
        var opId = Guid.NewGuid();

        var getError = Record.Exception(() => service.GetBacklog(missingProductId));
        var execError = Record.Exception(() => service.Execute(new BacklogOperation(
            missingProductId, opId, 0, "local-owner", new CreateBacklogItem(Guid.NewGuid(), "Epic", "Missing"))));

        Assert.IsType<KeyNotFoundException>(getError);
        Assert.IsType<KeyNotFoundException>(execError);
        Assert.Null(service.FindReceipt(missingProductId, opId));
    }

    [Fact]
    public void Should_preserve_idempotency_for_accepted_and_rejected_operations_across_reopen_in_sqlite()
    {
        var productA = GivenRegisteredProduct("產品 A");
        var productB = GivenRegisteredProduct("產品 B");
        var service = _db.CreateBacklogService();

        var epicId = Guid.NewGuid();
        var createOpId = Guid.NewGuid();
        var rejectedOpId = Guid.NewGuid();

        var createOp = new BacklogOperation(productA, createOpId, 0, "planner-1",
            new CreateBacklogItem(epicId, "Epic", "核心工作"));
        var createReceipt = service.Execute(createOp);
        Assert.True(createReceipt.Accepted);
        Assert.Equal(1, createReceipt.Revision);
        Assert.Equal(200, createReceipt.Status);

        // Stale revision rejection is also saved as a receipt.
        var rejectedOp = new BacklogOperation(productA, rejectedOpId, 0, "planner-2",
            new CreateBacklogItem(Guid.NewGuid(), "Epic", "過期建立"));
        var rejectedReceipt = service.Execute(rejectedOp);
        Assert.False(rejectedReceipt.Accepted);
        Assert.Equal(1, rejectedReceipt.Revision);
        Assert.Equal(409, rejectedReceipt.Status);
        Assert.NotNull(rejectedReceipt.Error);

        // Advance backlog revision further (edit + transition -> revision 3).
        var editReceipt = service.Execute(new BacklogOperation(productA, Guid.NewGuid(), 1, "planner-1",
            new EditBacklogItem(epicId, "更新後標題", "詳細說明", null, "", "", null, false)));
        Assert.True(editReceipt.Accepted);
        var transitionReceipt = service.Execute(new BacklogOperation(productA, Guid.NewGuid(), 2, "planner-1",
            new TransitionBacklogItem(epicId, "active")));
        Assert.True(transitionReceipt.Accepted);
        Assert.Equal(3, transitionReceipt.Revision);

        // Reopen fresh SQLite connection and replay both accepted and rejected operations.
        var reopened = _db.Reopen().CreateBacklogService();

        Assert.Equal(createReceipt, reopened.Execute(createOp));
        Assert.Equal(rejectedReceipt, reopened.Execute(rejectedOp));
        Assert.Equal(createReceipt, reopened.FindReceipt(productA, createOpId));
        Assert.Equal(rejectedReceipt, reopened.FindReceipt(productA, rejectedOpId));

        // Backlog must remain untouched at revision 3 with only the single edited/transitioned Epic.
        var backlogA = reopened.GetBacklog(productA);
        Assert.Equal(3, backlogA.Revision);
        var persistedEpic = Assert.Single(backlogA.Items);
        Assert.Equal("更新後標題", persistedEpic.Title);
        Assert.Equal("active", persistedEpic.StateId);

        // Same operationId with mutated payload fields raises operation_payload_conflict.
        var titleConflict = Record.Exception(() => reopened.Execute(createOp with
        {
            Change = new CreateBacklogItem(epicId, "Epic", "篡改標題")
        }));
        var revisionConflict = Record.Exception(() => reopened.Execute(createOp with { ExpectedRevision = 3 }));
        var actorConflict = Record.Exception(() => reopened.Execute(createOp with { Actor = "other-actor" }));

        var ex1 = Assert.IsType<BacklogConflict>(titleConflict);
        Assert.Equal("operation_payload_conflict", ex1.Message);
        Assert.IsType<BacklogConflict>(revisionConflict);
        Assert.IsType<BacklogConflict>(actorConflict);

        // Same operationId on Product B is scoped independently.
        Assert.Null(reopened.FindReceipt(productB, createOpId));
        var productBReceipt = reopened.Execute(new BacklogOperation(productB, createOpId, 0, "planner-1",
            new CreateBacklogItem(Guid.NewGuid(), "Epic", "產品 B 工作")));
        Assert.True(productBReceipt.Accepted);
        Assert.Equal(1, productBReceipt.Revision);
        Assert.Equal(createReceipt, reopened.FindReceipt(productA, createOpId));
    }

    [Fact]
    public async Task Should_allow_exactly_one_winner_under_concurrent_backlog_writes_on_real_sqlite()
    {
        var productId = GivenRegisteredProduct("並行待辦");
        var seed = _db.CreateBacklogService();
        var itemId = Guid.NewGuid();
        Assert.True(seed.Execute(new BacklogOperation(productId, Guid.NewGuid(), 0, "local-owner",
            new CreateBacklogItem(itemId, "Epic", "初始標題"))).Accepted);

        const int contenders = 5;
        var startGate = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        var readyCount = 0;
        var allReady = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);

        var operations = Enumerable.Range(0, contenders)
            .Select(i => new BacklogOperation(
                productId,
                Guid.NewGuid(),
                ExpectedRevision: 1,
                Actor: $"actor-{i}",
                new CreateBacklogItem(Guid.NewGuid(), "Epic", $"競爭 Epic-{i}")))
            .ToArray();

        var tasks = operations.Select(op => Task.Run(async () =>
        {
            var localService = _db.CreateIndependentBacklogService();
            if (Interlocked.Increment(ref readyCount) == contenders)
                allReady.TrySetResult();
            await startGate.Task;
            return localService.Execute(op);
        })).ToArray();

        await allReady.Task;
        startGate.SetResult();
        var receipts = await Task.WhenAll(tasks);

        // Oracle: exactly 1 winner advances revision to 2; N-1 losers fail with 409 at revision 2.
        var winner = Assert.Single(receipts, r => r.Accepted);
        var losers = receipts.Where(r => !r.Accepted).ToArray();
        Assert.Equal(contenders - 1, losers.Length);
        Assert.Equal(200, winner.Status);
        Assert.Equal(2, winner.Revision);
        Assert.Null(winner.Error);

        Assert.All(losers, loser =>
        {
            Assert.Equal(409, loser.Status);
            Assert.Equal(2, loser.Revision);
            Assert.NotNull(loser.Error);
        });

        var winnerIndex = Array.IndexOf(receipts, winner);
        var winnerItemId = ((CreateBacklogItem)operations[winnerIndex].Change).ItemId;

        var reopened = _db.Reopen().CreateBacklogService();
        var backlog = reopened.GetBacklog(productId);
        Assert.Equal(2, backlog.Revision);
        Assert.Equal(new[] { itemId, winnerItemId }, backlog.Items.Select(i => i.Id));

        for (var i = 0; i < contenders; i++)
        {
            Assert.Equal(receipts[i], reopened.FindReceipt(productId, operations[i].OperationId));
            Assert.Equal(receipts[i], reopened.Execute(operations[i]));
        }
    }

    [Fact]
    public async Task Should_keep_registry_and_backlog_revisions_independent_under_concurrent_writes()
    {
        var productId = GivenRegisteredProduct("雙領域獨立");
        var startGate = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        var readyCount = 0;
        var allReady = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);

        var renameTask = Task.Run(async () =>
        {
            var registry = _db.CreateIndependentRegistryService();
            if (Interlocked.Increment(ref readyCount) == 2)
                allReady.TrySetResult();
            await startGate.Task;
            return registry.Change(new ProductChange(productId, Guid.NewGuid(), 1, "產品改名", RegistrationAction.Rename));
        });

        var backlogTask = Task.Run(async () =>
        {
            var backlog = _db.CreateIndependentBacklogService();
            if (Interlocked.Increment(ref readyCount) == 2)
                allReady.TrySetResult();
            await startGate.Task;
            return backlog.Execute(new BacklogOperation(productId, Guid.NewGuid(), 0, "local-owner",
                new CreateBacklogItem(Guid.NewGuid(), "Epic", "首張卡片")));
        });

        await allReady.Task;
        startGate.SetResult();

        var regReceipt = await renameTask;
        var backlogReceipt = await backlogTask;

        // Oracle: both succeed because ProductRegistry revision (1->2) and ProductBacklog revision (0->1) are independent.
        Assert.True(regReceipt.Accepted);
        Assert.Equal(2, regReceipt.Revision);
        Assert.True(backlogReceipt.Accepted);
        Assert.Equal(1, backlogReceipt.Revision);

        var reopened = _db.Reopen();
        var product = reopened.CreateRegistryService().Get(productId);
        var backlog = reopened.CreateBacklogService().GetBacklog(productId);
        Assert.Equal("產品改名", product.Name);
        Assert.Equal(2, product.Revision);
        Assert.Equal(1, backlog.Revision);
        Assert.Single(backlog.Items);
    }

    private Guid GivenRegisteredProduct(string name)
    {
        var productId = Guid.NewGuid();
        var receipt = _db.CreateRegistryService().Change(
            new ProductChange(productId, Guid.NewGuid(), 0, name, RegistrationAction.Create));
        Assert.True(receipt.Accepted);
        return productId;
    }
}
