using ProductPlanning.Tests.TestSupport;
using ProductBacklog.Applications;
using ProductBacklog.Domains;
using ProductRegistry.Applications;
using Xunit;

namespace ProductPlanning.Tests.ProductBacklog;

public sealed class BacklogIdempotencyAndConcurrencyTests : IDisposable
{
    private readonly TemporaryBoardDatabase _db = new();

    public void Dispose() => _db.Dispose();

    [Fact]
    public void Should_reject_missing_product_without_storing_backlog_operation_receipt()
    {
        var operation = GivenEpicForAnUnregisteredProduct();

        var readError = WhenReadingMissingBacklog(operation);
        var writeError = WhenCreatingEpicForMissingProduct(operation);

        ThenProductIsMissingAndNoReceiptExists(operation, readError, writeError);
    }

    [Fact]
    public void Should_preserve_idempotency_for_accepted_and_rejected_operations_across_reopen_in_sqlite()
    {
        var (create, stale) = GivenTwoRequestsForTheFirstEpic();
        var otherProduct = GivenRegisteredProduct("產品 B");

        var accepted = WhenCreatingEpic(create);
        var rejected = WhenCreatingEpic(stale);
        ThenOnlyTheFirstCreationSucceeds(accepted, rejected);

        WhenRenamingAndActivatingEpic(create);
        var reopened = WhenReopeningBacklog();
        ThenBothReceiptsAreReplayableWithoutChangingTheEpic(reopened, create, accepted, stale, rejected);

        var attempts = WhenReusingTheOperationWithChangedDetails(reopened, create);
        ThenEveryChangedRequestConflicts(attempts);

        var other = WhenReusingTheOperationInAnotherProduct(reopened, create, otherProduct);
        ThenTheProductsKeepSeparateReceipts(reopened, create, accepted, other);
    }

    [Fact]
    public async Task Should_allow_exactly_one_winner_under_concurrent_backlog_writes_on_real_sqlite()
    {
        var (product, original) = GivenBacklogWithOneEpic();
        var requests = GivenCompetingEpicCreations(product, contenders: 5);

        var receipts = await WhenCreatingEpicsConcurrently(requests);

        ThenExactlyOneCreationWinsAndEveryReceiptSurvivesReopen(product, original, requests, receipts);
    }

    [Fact]
    public async Task Should_keep_registry_and_backlog_revisions_independent_under_concurrent_writes()
    {
        var product = GivenRegisteredProduct("雙領域獨立");

        var (registration, backlog) = await WhenRenamingProductAndCreatingFirstEpicTogether(product);

        ThenBothRevisionsAdvanceIndependently(product, registration, backlog);
    }

    private static BacklogOperation GivenEpicForAnUnregisteredProduct() =>
        new(Guid.NewGuid(), Guid.NewGuid(), 0, "local-owner", new CreateBacklogItem(Guid.NewGuid(), "Epic", "Missing"));

    private Exception? WhenReadingMissingBacklog(BacklogOperation operation) =>
        Record.Exception(() => _db.CreateBacklogService().GetBacklog(operation.ProductId));

    private Exception? WhenCreatingEpicForMissingProduct(BacklogOperation operation) =>
        Record.Exception(() => WhenCreatingEpic(operation));

    private void ThenProductIsMissingAndNoReceiptExists(BacklogOperation operation, Exception? getError, Exception? execError)
    {
        Assert.IsType<KeyNotFoundException>(getError);
        Assert.IsType<KeyNotFoundException>(execError);
        Assert.Null(_db.CreateBacklogService().FindReceipt(operation.ProductId, operation.OperationId));
    }

    private (BacklogOperation Create, BacklogOperation Stale) GivenTwoRequestsForTheFirstEpic()
    {
        var productA = GivenRegisteredProduct("產品 A");
        var epicId = Guid.NewGuid();
        var createOpId = Guid.NewGuid();
        var rejectedOpId = Guid.NewGuid();

        var createOp = new BacklogOperation(productA, createOpId, 0, "planner-1",
            new CreateBacklogItem(epicId, "Epic", "核心工作"));
        var rejectedOp = new BacklogOperation(productA, rejectedOpId, 0, "planner-2",
            new CreateBacklogItem(Guid.NewGuid(), "Epic", "過期建立"));
        return (createOp, rejectedOp);
    }

    private BacklogReceipt WhenCreatingEpic(BacklogOperation create) => _db.CreateBacklogService().Execute(create);

    private static void ThenOnlyTheFirstCreationSucceeds(BacklogReceipt createReceipt, BacklogReceipt rejectedReceipt)
    {
        Assert.True(createReceipt.Accepted);
        Assert.Equal(1, createReceipt.Revision);
        Assert.Equal(200, createReceipt.Status);
        Assert.False(rejectedReceipt.Accepted);
        Assert.Equal(1, rejectedReceipt.Revision);
        Assert.Equal(409, rejectedReceipt.Status);
        Assert.NotNull(rejectedReceipt.Error);
    }

    private void WhenRenamingAndActivatingEpic(BacklogOperation create)
    {
        var service = _db.CreateBacklogService();
        var productA = create.ProductId;
        var epicId = ((CreateBacklogItem)create.Change).ItemId;
        var editReceipt = service.Execute(new BacklogOperation(productA, Guid.NewGuid(), 1, "planner-1",
            new EditBacklogItem(epicId, "更新後標題", "詳細說明", null, "", "", null, false)));
        Assert.True(editReceipt.Accepted);
        var transitionReceipt = service.Execute(new BacklogOperation(productA, Guid.NewGuid(), 2, "planner-1",
            new TransitionBacklogItem(epicId, "active")));
        Assert.True(transitionReceipt.Accepted);
        Assert.Equal(3, transitionReceipt.Revision);
    }

    private ProductBacklogService WhenReopeningBacklog() => _db.Reopen().CreateBacklogService();

    private static void ThenBothReceiptsAreReplayableWithoutChangingTheEpic(ProductBacklogService reopened,
        BacklogOperation createOp, BacklogReceipt createReceipt, BacklogOperation rejectedOp, BacklogReceipt rejectedReceipt)
    {
        var productA = createOp.ProductId;
        var createOpId = createOp.OperationId;
        var rejectedOpId = rejectedOp.OperationId;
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
    }

    private static (Exception? Title, Exception? Revision, Exception? Actor) WhenReusingTheOperationWithChangedDetails(
        ProductBacklogService reopened, BacklogOperation createOp)
    {
        var epicId = ((CreateBacklogItem)createOp.Change).ItemId;
        var titleConflict = Record.Exception(() => reopened.Execute(createOp with
        {
            Change = new CreateBacklogItem(epicId, "Epic", "篡改標題")
        }));
        var revisionConflict = Record.Exception(() => reopened.Execute(createOp with { ExpectedRevision = 3 }));
        var actorConflict = Record.Exception(() => reopened.Execute(createOp with { Actor = "other-actor" }));
        return (titleConflict, revisionConflict, actorConflict);
    }

    private static void ThenEveryChangedRequestConflicts((Exception? Title, Exception? Revision, Exception? Actor) attempts)
    {
        var (titleConflict, revisionConflict, actorConflict) = attempts;
        var ex1 = Assert.IsType<BacklogConflict>(titleConflict);
        Assert.Equal("operation_payload_conflict", ex1.Message);
        Assert.IsType<BacklogConflict>(revisionConflict);
        Assert.IsType<BacklogConflict>(actorConflict);
    }

    private static BacklogReceipt WhenReusingTheOperationInAnotherProduct(ProductBacklogService reopened, BacklogOperation create, Guid productB)
    {
        var createOpId = create.OperationId;
        Assert.Null(reopened.FindReceipt(productB, createOpId));
        var productBReceipt = reopened.Execute(new BacklogOperation(productB, createOpId, 0, "planner-1",
            new CreateBacklogItem(Guid.NewGuid(), "Epic", "產品 B 工作")));
        return productBReceipt;
    }

    private static void ThenTheProductsKeepSeparateReceipts(ProductBacklogService reopened, BacklogOperation create,
        BacklogReceipt createReceipt, BacklogReceipt productBReceipt)
    {
        Assert.True(productBReceipt.Accepted);
        Assert.Equal(1, productBReceipt.Revision);
        Assert.Equal(createReceipt, reopened.FindReceipt(create.ProductId, create.OperationId));
    }

    private (Guid Product, Guid Original) GivenBacklogWithOneEpic()
    {
        var productId = GivenRegisteredProduct("並行待辦");
        var seed = _db.CreateBacklogService();
        var itemId = Guid.NewGuid();
        Assert.True(seed.Execute(new BacklogOperation(productId, Guid.NewGuid(), 0, "local-owner",
            new CreateBacklogItem(itemId, "Epic", "初始標題"))).Accepted);
        return (productId, itemId);
    }

    private static BacklogOperation[] GivenCompetingEpicCreations(Guid productId, int contenders)
    {
        var operations = Enumerable.Range(0, contenders)
            .Select(i => new BacklogOperation(
                productId,
                Guid.NewGuid(),
                ExpectedRevision: 1,
                Actor: $"actor-{i}",
                new CreateBacklogItem(Guid.NewGuid(), "Epic", $"競爭 Epic-{i}")))
            .ToArray();
        return operations;
    }

    private async Task<BacklogReceipt[]> WhenCreatingEpicsConcurrently(BacklogOperation[] operations)
    {
        var startGate = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        var tasks = operations.Select(async op =>
        {
            var localService = _db.CreateIndependentBacklogService();
            await startGate.Task;
            return localService.Execute(op);
        }).ToArray();

        startGate.SetResult();
        return await Task.WhenAll(tasks);
    }

    private void ThenExactlyOneCreationWinsAndEveryReceiptSurvivesReopen(Guid productId, Guid itemId,
        BacklogOperation[] operations, BacklogReceipt[] receipts)
    {
        var contenders = operations.Length;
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

    private async Task<(RegistrationReceipt, BacklogReceipt)> WhenRenamingProductAndCreatingFirstEpicTogether(Guid productId)
    {
        var startGate = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        var registry = _db.CreateIndependentRegistryService();
        var backlog = _db.CreateIndependentBacklogService();
        var renameTask = Task.Run(async () =>
        {
            await startGate.Task;
            return registry.Change(new ProductChange(productId, Guid.NewGuid(), 1, "產品改名", RegistrationAction.Rename));
        });
        var backlogTask = Task.Run(async () =>
        {
            await startGate.Task;
            return backlog.Execute(new BacklogOperation(productId, Guid.NewGuid(), 0, "local-owner",
                new CreateBacklogItem(Guid.NewGuid(), "Epic", "首張卡片")));
        });

        startGate.SetResult();
        await Task.WhenAll(renameTask, backlogTask);
        return (await renameTask, await backlogTask);
    }

    private void ThenBothRevisionsAdvanceIndependently(Guid productId, RegistrationReceipt regReceipt, BacklogReceipt backlogReceipt)
    {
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
