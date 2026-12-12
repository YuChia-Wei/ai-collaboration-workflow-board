using BoardPlanning.Tests.TestSupport;
using ProductRegistry.Applications;
using ProductRegistry.Domains;
using Xunit;

namespace BoardPlanning.Tests.ProductRegistry;

public sealed class ProductRegistrySqliteTests : IDisposable
{
    private readonly TemporaryBoardDatabase _db = new();

    public void Dispose() => _db.Dispose();

    [Fact]
    public void Should_return_empty_catalog_and_throw_when_reading_missing_product()
    {
        var service = _db.CreateRegistryService();
        var missingId = Guid.NewGuid();

        var page = service.List(50, null);
        var getError = Record.Exception(() => service.Get(missingId));
        var unknownReceipt = service.FindReceipt(missingId, Guid.NewGuid());

        Assert.Empty(page.Items);
        Assert.Null(page.NextCursor);
        Assert.IsType<KeyNotFoundException>(getError);
        Assert.Null(unknownReceipt);
    }

    [Fact]
    public void Should_paginate_products_in_ascending_guid_order_and_reflect_renames_within_bounds()
    {
        var service = _db.CreateRegistryService();
        var ids = Enumerable.Range(0, 5)
            .Select(_ => Guid.NewGuid())
            .OrderBy(id => id.ToString(), StringComparer.Ordinal)
            .ToArray();

        // Insert out of sorted GUID order to prove SQLite orders by id ascending.
        foreach (var index in new[] { 3, 0, 4, 1, 2 })
        {
            var created = service.Change(new ProductChange(
                ids[index], Guid.NewGuid(), 0, $"Product-{index}", RegistrationAction.Create));
            Assert.True(created.Accepted);
        }

        var page1 = service.List(limit: 2, cursor: null);
        Assert.Equal(new[] { ids[0], ids[1] }, page1.Items.Select(p => p.Id));
        Assert.NotNull(page1.NextCursor);

        // Rename an item on the next page before fetching page 2.
        var renamed = service.Change(new ProductChange(
            ids[2], Guid.NewGuid(), 1, "Product-2-Updated", RegistrationAction.Rename));
        Assert.True(renamed.Accepted);

        var page2 = service.List(limit: 2, cursor: page1.NextCursor);
        Assert.Equal(new[] { ids[2], ids[3] }, page2.Items.Select(p => p.Id));
        Assert.Equal("Product-2-Updated", page2.Items[0].Name);
        Assert.Equal(2, page2.Items[0].Revision);
        Assert.NotNull(page2.NextCursor);

        var page3 = service.List(limit: 2, cursor: page2.NextCursor);
        var lastItem = Assert.Single(page3.Items);
        Assert.Equal(ids[4], lastItem.Id);
        Assert.Null(page3.NextCursor);

        // Changing limit with an existing cursor or supplying an unknown cursor must fail.
        Assert.IsType<ArgumentException>(Record.Exception(() => service.List(limit: 1, cursor: page1.NextCursor)));
        Assert.IsType<ArgumentException>(Record.Exception(() => service.List(limit: 2, cursor: Guid.NewGuid())));
        Assert.IsType<ArgumentException>(Record.Exception(() => service.List(limit: 0, cursor: null)));
        Assert.IsType<ArgumentException>(Record.Exception(() => service.List(limit: 101, cursor: null)));
    }

    [Fact]
    public void Should_preserve_idempotency_across_subsequent_mutations_and_reopen_in_sqlite()
    {
        var service = _db.CreateRegistryService();
        var productId = Guid.NewGuid();
        var otherProductId = Guid.NewGuid();
        var createOp = Guid.NewGuid();
        var renameOp = Guid.NewGuid();
        var staleRenameOp = Guid.NewGuid();

        var createCmd = new ProductChange(productId, createOp, 0, "  稻禾預約  ", RegistrationAction.Create);
        var firstCreateReceipt = service.Change(createCmd);
        Assert.True(firstCreateReceipt.Accepted);
        Assert.Equal(1, firstCreateReceipt.Revision);
        Assert.NotNull(firstCreateReceipt.Product);
        Assert.Equal("稻禾預約", firstCreateReceipt.Product.Name);

        var renameCmd = new ProductChange(productId, renameOp, 1, "稻禾預約 v2", RegistrationAction.Rename);
        var renameReceipt = service.Change(renameCmd);
        Assert.True(renameReceipt.Accepted);
        Assert.Equal(2, renameReceipt.Revision);

        var staleCmd = new ProductChange(productId, staleRenameOp, 1, "過期修改", RegistrationAction.Rename);
        var rejectedReceipt = service.Change(staleCmd);
        Assert.False(rejectedReceipt.Accepted);
        Assert.Equal(2, rejectedReceipt.Revision);
        Assert.Null(rejectedReceipt.Product);
        Assert.Equal("revision_conflict", rejectedReceipt.Error);

        // Advance revision further so current state diverges from both earlier receipts.
        var thirdReceipt = service.Change(new ProductChange(
            productId, Guid.NewGuid(), 2, "稻禾預約 v3", RegistrationAction.Rename));
        Assert.True(thirdReceipt.Accepted);
        Assert.Equal(3, thirdReceipt.Revision);

        // Reopen a fresh BoardDatabase handle to prove durability across process restarts.
        var reopenedService = _db.Reopen().CreateRegistryService();

        // Oracle: exact replay returns original snapshot receipt and leaves revision at 3.
        var replayedCreate = reopenedService.Change(createCmd);
        var replayedRejected = reopenedService.Change(staleCmd);
        Assert.Equal(firstCreateReceipt, replayedCreate);
        Assert.Equal(rejectedReceipt, replayedRejected);
        Assert.Equal(firstCreateReceipt, reopenedService.FindReceipt(productId, createOp));
        Assert.Equal(rejectedReceipt, reopenedService.FindReceipt(productId, staleRenameOp));

        var current = reopenedService.Get(productId);
        Assert.Equal("稻禾預約 v3", current.Name);
        Assert.Equal(3, current.Revision);

        // Oracle: reusing same operationId with altered payload raises operation_payload_conflict.
        var nameMismatch = Record.Exception(() => reopenedService.Change(createCmd with { Name = "改名衝突" }));
        var actionMismatch = Record.Exception(() => reopenedService.Change(createCmd with { Action = RegistrationAction.Rename }));
        var revisionMismatch = Record.Exception(() => reopenedService.Change(createCmd with { ExpectedRevision = 1 }));
        var conflict = Assert.IsType<ProductIdentityConflict>(nameMismatch);
        Assert.Equal("operation_payload_conflict", conflict.Message);
        Assert.IsType<ProductIdentityConflict>(actionMismatch);
        Assert.IsType<ProductIdentityConflict>(revisionMismatch);

        // Oracle: same operationId is scoped per productId, so another product accepts it independently.
        Assert.Null(reopenedService.FindReceipt(otherProductId, createOp));
        var otherCreate = reopenedService.Change(new ProductChange(
            otherProductId, createOp, 0, "獨立產品 B", RegistrationAction.Create));
        Assert.True(otherCreate.Accepted);
        Assert.Equal(1, otherCreate.Revision);
        Assert.Equal(firstCreateReceipt, reopenedService.FindReceipt(productId, createOp));
    }

    [Fact]
    public void Should_record_rejected_business_receipts_for_duplicate_create_and_missing_rename()
    {
        var service = _db.CreateRegistryService();
        var existingId = Guid.NewGuid();
        var missingId = Guid.NewGuid();
        var duplicateOp = Guid.NewGuid();
        var missingRenameOp = Guid.NewGuid();

        var created = service.Change(new ProductChange(existingId, Guid.NewGuid(), 0, "已存在", RegistrationAction.Create));
        Assert.True(created.Accepted);

        var duplicateCmd = new ProductChange(existingId, duplicateOp, 0, "重複建立", RegistrationAction.Create);
        var duplicateReceipt = service.Change(duplicateCmd);
        Assert.False(duplicateReceipt.Accepted);
        Assert.Equal(1, duplicateReceipt.Revision);
        Assert.Null(duplicateReceipt.Product);
        Assert.Equal("product_already_exists", duplicateReceipt.Error);
        Assert.Equal(duplicateReceipt, service.Change(duplicateCmd));
        Assert.Equal(duplicateReceipt, service.FindReceipt(existingId, duplicateOp));

        var missingCmd = new ProductChange(missingId, missingRenameOp, 1, "查無此產品", RegistrationAction.Rename);
        var missingReceipt = service.Change(missingCmd);
        Assert.False(missingReceipt.Accepted);
        Assert.Equal(0, missingReceipt.Revision);
        Assert.Null(missingReceipt.Product);
        Assert.Equal("product_not_found", missingReceipt.Error);
        Assert.Equal(missingReceipt, service.FindReceipt(missingId, missingRenameOp));
    }

    [Fact]
    public async Task Should_allow_exactly_one_winner_when_renaming_concurrently_on_real_sqlite()
    {
        var seedService = _db.CreateRegistryService();
        var productId = Guid.NewGuid();
        var create = seedService.Change(new ProductChange(
            productId, Guid.NewGuid(), 0, "初始名稱", RegistrationAction.Create));
        Assert.True(create.Accepted);

        const int contenders = 4;
        var startGate = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        var readyCount = 0;
        var allReady = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);

        var commands = Enumerable.Range(0, contenders)
            .Select(i => new ProductChange(productId, Guid.NewGuid(), 1, $"競爭名稱-{i}", RegistrationAction.Rename))
            .ToArray();

        var tasks = commands.Select(cmd => Task.Run(async () =>
        {
            var localService = _db.CreateIndependentRegistryService();
            if (Interlocked.Increment(ref readyCount) == contenders)
                allReady.TrySetResult();
            await startGate.Task;
            return localService.Change(cmd);
        })).ToArray();

        await allReady.Task;
        startGate.SetResult();
        var receipts = await Task.WhenAll(tasks);

        // Oracle: exactly 1 winner advances revision to 2; all others receive revision_conflict at revision 2.
        var winners = receipts.Where(r => r.Accepted).ToArray();
        var losers = receipts.Where(r => !r.Accepted).ToArray();

        var winner = Assert.Single(winners);
        Assert.Equal(contenders - 1, losers.Length);
        Assert.Equal(2, winner.Revision);
        Assert.NotNull(winner.Product);
        Assert.Equal(2, winner.Product.Revision);
        Assert.Null(winner.Error);

        Assert.All(losers, loser =>
        {
            Assert.Equal(2, loser.Revision);
            Assert.Null(loser.Product);
            Assert.Equal("revision_conflict", loser.Error);
        });

        // Reopen SQLite and verify state matches only the winner and all receipts replay identically.
        var reopened = _db.Reopen().CreateRegistryService();
        var persisted = reopened.Get(productId);
        Assert.Equal(winner.Product, persisted);

        for (var i = 0; i < contenders; i++)
        {
            Assert.Equal(receipts[i], reopened.FindReceipt(productId, commands[i].OperationId));
            Assert.Equal(receipts[i], reopened.Change(commands[i]));
        }
    }

    [Fact]
    public async Task Should_allow_exactly_one_winner_when_creating_same_product_concurrently_on_real_sqlite()
    {
        var productId = Guid.NewGuid();
        const int contenders = 3;
        var startGate = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        var readyCount = 0;
        var allReady = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);

        var commands = Enumerable.Range(0, contenders)
            .Select(i => new ProductChange(productId, Guid.NewGuid(), 0, $"同時建立-{i}", RegistrationAction.Create))
            .ToArray();

        var tasks = commands.Select(cmd => Task.Run(async () =>
        {
            var localService = _db.CreateIndependentRegistryService();
            if (Interlocked.Increment(ref readyCount) == contenders)
                allReady.TrySetResult();
            await startGate.Task;
            return localService.Change(cmd);
        })).ToArray();

        await allReady.Task;
        startGate.SetResult();
        var receipts = await Task.WhenAll(tasks);

        var winner = Assert.Single(receipts, r => r.Accepted);
        var losers = receipts.Where(r => !r.Accepted).ToArray();
        Assert.Equal(contenders - 1, losers.Length);
        Assert.Equal(1, winner.Revision);
        Assert.All(losers, loser =>
        {
            Assert.Equal(1, loser.Revision);
            Assert.Null(loser.Product);
            Assert.Equal("product_already_exists", loser.Error);
        });

        var persisted = _db.Reopen().CreateRegistryService().Get(productId);
        Assert.Equal(winner.Product, persisted);
    }
}
