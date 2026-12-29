using System.Diagnostics;
using System.Text.Json.Nodes;
using System.Xml.Linq;
using Microsoft.Data.Sqlite;
using ProductBacklog.Applications;
using ProductBacklog.Domains;
using ProductRegistry.Applications;
using ProductRegistry.Domains;
using Xunit;

namespace WorkflowBoard.Desktop.Tests.Workspace;

public sealed partial class DesktopWorkspaceTests : IDisposable
{
    private readonly DirectoryInfo _directory = Directory.CreateTempSubdirectory("board-desktop-");
    private DesktopWorkspace? _workspace;
    private DesktopWorkspace Current => _workspace ??= DesktopWorkspace.Open(_directory.FullName);

    [Fact]
    public void Opening_another_writer_is_refused_until_the_first_session_closes()
    {
        var path = GivenOpenWorkspace();

        var failure = WhenOpeningTheSameDirectory();

        ThenTheOriginalLeaseStillProtectsTheDatabase(path, failure);
        WhenReopening();
        ThenTheSameDatabaseIsAvailable(path);
    }

    [Fact]
    public async Task A_second_process_cannot_acquire_the_active_workspace()
    {
        const string probe = "BOARD_TEST_SECOND_WRITER";
        // Run this one test in a second process, without starting a graphical desktop.
        if (Environment.GetEnvironmentVariable(probe) is { Length: > 0 } path)
        {
            Assert.True(File.Exists(Path.Combine(path, "desktop.json")));
            var refusal = Assert.Throws<IOException>(() => { using var duplicate = DesktopWorkspace.Open(path); });
            Assert.IsAssignableFrom<IOException>(refusal.InnerException);
            return;
        }

        var id = await GivenProduct("只有一個寫入程序");
        var report = Path.Combine(_directory.FullName, "second-writer.xml");
        await WhenAnotherProcessOpensTheWorkspace(probe, report);

        // xUnit can exit successfully with zero matching tests.
        var result = Assert.Single(XDocument.Load(report).Descendants("test"));
        Assert.Equal("Pass", (string?)result.Attribute("result"));
        WhenReopening();
        Assert.Equal(id, Assert.Single(await Current.ListProductsAsync()).Id);
    }

    private async Task WhenAnotherProcessOpensTheWorkspace(string probe, string report)
    {
        var type = typeof(DesktopWorkspaceTests);
        var method = type.FullName + "." + nameof(A_second_process_cannot_acquire_the_active_workspace);
        using var child = Process.Start(new ProcessStartInfo("dotnet")
        {
            UseShellExecute = false, CreateNoWindow = true,
            ArgumentList = { type.Assembly.Location, "-method", method, "-result-xml", report, "-noLogo" },
            Environment = { [probe] = _directory.FullName }
        })!;
        try { await child.WaitForExitAsync().WaitAsync(TimeSpan.FromSeconds(30)); }
        finally
        {
            if (!child.HasExited)
            {
                child.Kill(entireProcessTree: true);
                await child.WaitForExitAsync();
            }
        }
        Assert.Equal(0, child.ExitCode);
    }

    [Fact]
    public void An_unrecognized_database_must_not_be_initialized_or_migrated()
    {
        var original = GivenForeignDatabase();

        var failure = WhenOpeningTheSameDirectory();

        ThenTheOriginalBytesAreUnchanged(original, failure);
    }

    [Fact]
    public void A_missing_database_is_never_silently_recreated()
    {
        var path = GivenDatabaseRemovedWhileClosed();

        var failure = WhenOpeningTheSameDirectory();

        ThenNoEmptyDatabaseWasCreated(path, failure);
    }

    [Fact]
    public void A_valid_desktop_manifest_does_not_allow_opening_an_unrelated_sqlite_file()
    {
        var foreign = GivenAReplacedDatabase();

        var failure = WhenOpeningTheSameDirectory();

        ThenTheDatabaseWasNotMigrated(foreign, failure);
    }

    [Fact]
    public void A_newer_workspace_format_is_refused_before_any_database_changes()
    {
        var expected = GivenANewerWorkspaceFormat();

        var failure = WhenOpeningTheSameDirectory();

        ThenTheDatabaseWasNotMigrated(expected, failure);
    }

    [Fact]
    public async Task Catalog_reads_every_page_and_distinguishes_two_products_with_the_same_name()
    {
        var ids = await GivenCatalogLargerThanOnePage();

        var page = await WhenListingAllProducts();

        ThenEveryIdentityIsPresent(ids, page);
    }

    [Fact]
    public async Task Two_windows_renaming_at_the_same_revision_have_one_winner_and_replayable_results()
    {
        var id = await GivenProductWithOneScheduledCard();
        var attempts = GivenCompetingNames(id);

        var results = await WhenSubmittingRenames(attempts);

        ThenOnlyOneRenameSucceeded(results);
        WhenReopening();
        await ThenTheWinnerAndBothReceiptsSurvive(attempts, results);
    }

    [Fact]
    public async Task Planning_writes_are_scoped_by_product_and_revision_and_cannot_reuse_an_id_to_change_content()
    {
        var first = await GivenProduct("預約");
        var second = await GivenProduct("預約");
        var command = GivenEpic();

        var firstResult = await WhenCreatingEpic(first, command);
        var secondResult = await WhenCreatingEpic(second, command);

        await ThenBothProductsHaveTheirOwnHistory(firstResult, secondResult, command);
    }

    [Fact]
    public async Task An_interrupted_write_needs_explicit_retry_and_uses_the_original_revision_after_reopen()
    {
        var id = await GivenProduct("預約");
        var command = GivenEpic();
        GivenReceiptWriteWillFail("backlog_operations");

        var failure = await WhenReceiptWriteFails(id, command);

        await ThenTheIntentButNoCardSurvives(id, command, failure);
        GivenStorageIsRestored();
        WhenReopening();
        var unknown = await WhenCheckingReceipt(command.OperationId);
        await ThenNothingWasWrittenByChecking(unknown);
        var outcome = await WhenRetrying(command.OperationId);
        await ThenExactlyOneCardWasSaved(outcome, command);
    }

    [Fact]
    public async Task A_committed_change_with_lost_confirmation_is_found_without_applying_it_again()
    {
        var id = await GivenProduct("預約");
        var rename = new ProductChange(id, Guid.NewGuid(), 1, "週末預約", RegistrationAction.Rename);
        await GivenCommittedRenameWithUnconfirmedResponse(rename);

        WhenReopening();
        var result = await WhenCheckingReceipt(rename.OperationId);

        await ThenRenameIsConfirmedOnlyOnce(rename, result);
    }

    [Fact]
    public async Task A_pending_change_cannot_be_overwritten_or_retried_with_a_fresh_revision()
    {
        var product = await GivenProduct("預約");
        var operation = GivenEpic();
        GivenReceiptWriteWillFail("backlog_operations");
        await WhenReceiptWriteFails(product, operation);
        GivenStorageIsRestored();

        var replacement = await WhenReplacingThePendingAction(product, operation);
        await ThenOriginalPendingActionRemains(replacement, operation);

        await GivenNewerPlanningRevision(product);
        var replay = await WhenRetrying(operation.OperationId);

        await ThenStaleIntentIsRejectedWithoutChangingTheNewerCard(replay);
    }

    [Fact]
    public async Task An_operation_id_shared_by_two_pending_changes_requires_the_product_to_recover()
    {
        var first = await GivenProduct("預約");
        var second = await GivenProduct("預約");
        var operation = GivenEpic();
        GivenReceiptWriteWillFail("backlog_operations");
        await WhenReceiptWriteFails(first, operation);
        await WhenReceiptWriteFails(second, operation);
        GivenStorageIsRestored();
        WhenReopening();

        var ambiguous = await WhenRetryingWithoutTheProduct(operation.OperationId);

        var pending = await ThenBothProductsAreStillUnchanged(ambiguous, first, second);
        var receipt = await Current.RecoverAsync(pending.Single(p => p.ProductId == second), retry: true);
        await ThenOnlyTheChosenProductAdvanced(receipt, first, second, operation);
    }

    [Fact]
    public async Task An_interrupted_sprint_series_reuses_dates_names_ids_and_the_calendar_revision()
    {
        var product = await GivenProduct("週末門診");
        var command = new CreateSprint(Guid.NewGuid(), "年度 08", new DateOnly(2026, 12, 28), 1, 1, true,
            System.Collections.Immutable.ImmutableList.Create(new FollowingSprint(Guid.NewGuid(), "年度 09")));
        var operation = Guid.NewGuid();
        await GivenNewerPlanningRevision(product);
        GivenReceiptWriteWillFail("backlog_operations");

        await WhenSprintSeriesIsInterrupted(product, operation, command);
        GivenStorageIsRestored();
        WhenReopening();
        var pending = await WhenCheckingReceipt(operation);
        await ThenTheCalendarIsStillEmpty(pending);
        var result = await Current.RecoverAsync(pending.Change, retry: true);

        await ThenOnlyTheCalendarAdvanced(result, command);
    }

    [Fact]
    public async Task A_failure_to_save_the_intent_never_starts_the_business_write()
    {
        var product = await GivenProduct("週末門診");
        GivenPendingLocationUnavailable();

        var failure = await WhenIntentCannotBeSaved(product);

        await ThenOriginalNameAndRevisionAreUnchanged(product, failure);
    }

    private string GivenOpenWorkspace() => Current.DatabasePath;

    private Exception? WhenOpeningTheSameDirectory() =>
        Record.Exception(() => { using var duplicate = DesktopWorkspace.Open(_directory.FullName); });

    private void ThenTheOriginalLeaseStillProtectsTheDatabase(string path, Exception? error)
    {
        Assert.IsType<IOException>(error);
        Assert.Equal(path, Current.DatabasePath);
        Assert.True(File.Exists(path));
    }

    private void WhenReopening()
    {
        CloseWorkspace();
        _workspace = DesktopWorkspace.Open(_directory.FullName);
    }

    private void ThenTheSameDatabaseIsAvailable(string path) => Assert.Equal(path, Current.DatabasePath);

    private byte[] GivenForeignDatabase()
    {
        var bytes = "SQLite format 3\0foreign-data"u8.ToArray();
        File.WriteAllBytes(Path.Combine(_directory.FullName, "workflow-board.sqlite"), bytes);
        return bytes;
    }

    private void ThenTheOriginalBytesAreUnchanged(byte[] bytes, Exception? failure)
    {
        Assert.IsType<InvalidDataException>(failure);
        var onlyFile = Assert.Single(_directory.GetFiles());
        Assert.Equal(bytes, File.ReadAllBytes(onlyFile.FullName));
    }

    private string GivenDatabaseRemovedWhileClosed()
    {
        var path = Current.DatabasePath;
        CloseWorkspace();
        File.Move(path, path + ".offline");
        return path;
    }

    private static void ThenNoEmptyDatabaseWasCreated(string path, Exception? failure)
    {
        Assert.IsType<InvalidDataException>(failure);
        Assert.False(File.Exists(path));
    }

    private (string Path, byte[] Original) GivenAReplacedDatabase()
    {
        var path = GivenDatabaseRemovedWhileClosed();
        using (var foreign = Connection(path))
        {
            foreign.Open();
            using var command = foreign.CreateCommand();
            command.CommandText = "CREATE TABLE other_application (id INTEGER NOT NULL)";
            command.ExecuteNonQuery();
            SqliteConnection.ClearPool(foreign);
        }
        return (path, File.ReadAllBytes(path));
    }

    private (string Path, byte[] Original) GivenANewerWorkspaceFormat()
    {
        var path = GivenOpenWorkspace();
        CloseWorkspace();
        var manifest = Path.Combine(_directory.FullName, "desktop.json");
        var document = JsonNode.Parse(File.ReadAllText(manifest))!.AsObject();
        document["Version"] = 999;
        File.WriteAllText(manifest, document.ToJsonString());
        return (path, File.ReadAllBytes(path));
    }

    private static void ThenTheDatabaseWasNotMigrated((string Path, byte[] Original) database, Exception? failure)
    {
        Assert.IsType<InvalidDataException>(failure);
        Assert.Equal(database.Original, File.ReadAllBytes(database.Path));
    }

    private async Task<Guid> GivenProduct(string name)
    {
        var id = Guid.NewGuid();
        var result = await Current.ChangeProductAsync(new ProductChange(id, Guid.NewGuid(), 0, name, RegistrationAction.Create));
        Assert.True(result.Accepted);
        return id;
    }

    private async Task<Guid[]> GivenCatalogLargerThanOnePage()
    {
        var ids = new Guid[ProductRegistryService.MaximumPageSize + 1];
        for (var i = 0; i < ids.Length; i++)
            ids[i] = await GivenProduct(i < 2 ? "週末預約" : $"產品 {i}");
        return ids;
    }

    private Task<IReadOnlyList<ProductSummary>> WhenListingAllProducts() => Current.ListProductsAsync();

    private static void ThenEveryIdentityIsPresent(Guid[] ids, IReadOnlyList<ProductSummary> products)
    {
        Assert.Equal(ids.Order(), products.Select(product => product.Id).Order());
        Assert.Equal(ids.Take(2).Order(), products.Where(p => p.Name == "週末預約").Select(p => p.Id).Order());
    }

    private async Task<Guid> GivenProductWithOneScheduledCard()
    {
        var id = await GivenProduct("預約");
        var sprintId = Guid.NewGuid();
        var sprint = new CreateSprint(sprintId, "首期", new DateOnly(2026, 12, 28));
        Assert.True((await Current.ExecuteAsync(id, Guid.NewGuid(), 0, sprint)).Accepted);
        var card = new CreateBacklogItem(Guid.NewGuid(), "Epic", "到診提醒", SprintId: sprintId);
        Assert.True((await Current.ExecuteAsync(id, Guid.NewGuid(), 0, card)).Accepted);
        return id;
    }

    private static ProductChange[] GivenCompetingNames(Guid id) =>
        [new(id, Guid.NewGuid(), 1, "早診", RegistrationAction.Rename),
         new(id, Guid.NewGuid(), 1, "晚診", RegistrationAction.Rename)];

    private Task<RegistrationReceipt[]> WhenSubmittingRenames(ProductChange[] attempts) =>
        Task.WhenAll(attempts.Select(Current.ChangeProductAsync));

    private static void ThenOnlyOneRenameSucceeded(RegistrationReceipt[] results)
    {
        Assert.Equal(2, Assert.Single(results, receipt => receipt.Accepted).Revision);
        Assert.Equal("revision_conflict", Assert.Single(results, receipt => !receipt.Accepted).Error);
    }

    private async Task ThenTheWinnerAndBothReceiptsSurvive(ProductChange[] attempts, RegistrationReceipt[] results)
    {
        var saved = await Current.ReadAsync(attempts[0].ProductId);
        Assert.Equal(results.Single(receipt => receipt.Accepted).Product, saved.Product);
        Assert.Equal(1, saved.Backlog.Revision);
        Assert.Equal(1, saved.Backlog.CalendarRevision);
        Assert.Equal(Assert.Single(saved.Backlog.Sprints).Id, Assert.Single(saved.Backlog.Items).SprintId!.Value);
        foreach (var (command, receipt) in attempts.Zip(results))
            Assert.Equal(receipt, await Current.ChangeProductAsync(command));
        await Assert.ThrowsAsync<ProductIdentityConflict>(() => Current.ChangeProductAsync(attempts[0] with { Name = "改內容" }));
        Assert.Empty(await Current.PendingAsync());
    }

    private sealed record EpicRequest(Guid OperationId, CreateBacklogItem Change);

    private static EpicRequest GivenEpic() => new(Guid.NewGuid(), new CreateBacklogItem(Guid.NewGuid(), "Epic", "診所預約"));

    private Task<BacklogReceipt> WhenCreatingEpic(Guid product, EpicRequest epic) =>
        Current.ExecuteAsync(product, epic.OperationId, 0, epic.Change);

    private async Task ThenBothProductsHaveTheirOwnHistory(BacklogReceipt a, BacklogReceipt b, EpicRequest epic)
    {
        Assert.NotEqual(a.ProductId, b.ProductId);
        foreach (var receipt in new[] { a, b })
        {
            Assert.True(receipt.Accepted);
            Assert.Equal(receipt, await WhenCreatingEpic(receipt.ProductId, epic));
            var altered = epic with { Change = epic.Change with { Title = "替換" } };
            await Assert.ThrowsAsync<BacklogConflict>(() => WhenCreatingEpic(receipt.ProductId, altered));
            var saved = await Current.ReadAsync(receipt.ProductId);
            Assert.Equal(1, saved.Backlog.Revision);
            Assert.Equal("診所預約", Assert.Single(saved.Backlog.Items).Title);
        }
        Assert.Empty(await Current.PendingAsync());
    }

    private void GivenReceiptWriteWillFail(string table) => RunSql($"""
        CREATE TRIGGER interrupt_receipt BEFORE INSERT ON {table}
        BEGIN SELECT RAISE(ABORT, 'desktop_interruption'); END;
        """);

    private void GivenStorageIsRestored() => RunSql("DROP TRIGGER interrupt_receipt");

    private Task<SqliteException> WhenReceiptWriteFails(Guid product, EpicRequest epic) =>
        Assert.ThrowsAsync<SqliteException>(() => WhenCreatingEpic(product, epic));

    private async Task ThenTheIntentButNoCardSurvives(Guid product, EpicRequest epic, SqliteException failure)
    {
        Assert.Contains("desktop_interruption", failure.Message);
        Assert.Equal(epic.OperationId, Assert.Single(await Current.PendingAsync()).OperationId);
        Assert.Empty((await Current.ReadAsync(product)).Backlog.Items);
    }

    private Task<RecoveryResult> WhenCheckingReceipt(Guid id) => Current.RecoverAsync(id);

    private async Task ThenNothingWasWrittenByChecking(RecoveryResult result)
    {
        Assert.Null(result.Accepted);
        Assert.Single(await Current.PendingAsync());
        Assert.Empty((await Current.ReadAsync(result.Change.ProductId)).Backlog.Items);
    }

    private Task<RecoveryResult> WhenRetrying(Guid id) => Current.RecoverAsync(id, retry: true);

    private async Task ThenExactlyOneCardWasSaved(RecoveryResult result, EpicRequest epic)
    {
        Assert.True(result.Accepted);
        Assert.Equal(1L, result.Revision);
        var snapshot = await Current.ReadAsync(result.Change.ProductId);
        Assert.Equal(epic.Change.ItemId, Assert.Single(snapshot.Backlog.Items).Id);
        Assert.Equal(1, snapshot.Backlog.Revision);
        Assert.Empty(await Current.PendingAsync());
    }

    private async Task GivenCommittedRenameWithUnconfirmedResponse(ProductChange rename)
    {
        GivenReceiptWriteWillFail("registry_operations");
        await Assert.ThrowsAsync<SqliteException>(() => Current.ChangeProductAsync(rename));
        GivenStorageIsRestored();
        // Reproduce the committed state while leaving the UI's original pending file in place.
        var service = new ProductRegistryService(Current.Storage.Registry);
        Assert.True(service.Change(rename).Accepted);
    }

    private async Task ThenRenameIsConfirmedOnlyOnce(ProductChange rename, RecoveryResult result)
    {
        Assert.True(result.Accepted);
        Assert.Equal(rename.OperationId, result.Change.OperationId);
        Assert.Equal(2L, result.Revision);
        var current = await Current.ReadAsync(rename.ProductId);
        Assert.Equal(rename.Name, current.Product.Name);
        Assert.Equal(2, current.Product.Revision);
        Assert.Empty(await Current.PendingAsync());
    }

    private ValueTask<Exception?> WhenReplacingThePendingAction(Guid product, EpicRequest epic) =>
        Record.ExceptionAsync(() => WhenCreatingEpic(product, epic with { Change = epic.Change with { Title = "替換" } }));

    private async Task ThenOriginalPendingActionRemains(Exception? failure, EpicRequest epic)
    {
        Assert.IsType<InvalidOperationException>(failure);
        Assert.Equal(epic.OperationId, Assert.Single(await Current.PendingAsync()).OperationId);
    }

    private async Task GivenNewerPlanningRevision(Guid product) =>
        Assert.True((await WhenCreatingEpic(product, GivenEpic())).Accepted);

    private async Task ThenStaleIntentIsRejectedWithoutChangingTheNewerCard(RecoveryResult result)
    {
        Assert.False(result.Accepted);
        Assert.Equal(1L, result.Revision);
        var saved = (await Current.ReadAsync(result.Change.ProductId)).Backlog;
        Assert.Equal(1, saved.Revision);
        Assert.Equal("診所預約", Assert.Single(saved.Items).Title);
        Assert.Empty(await Current.PendingAsync());
    }

    private ValueTask<Exception?> WhenRetryingWithoutTheProduct(Guid id) =>
        Record.ExceptionAsync(() => WhenRetrying(id));

    private async Task<IReadOnlyList<PendingChange>> ThenBothProductsAreStillUnchanged(
        Exception? error, Guid first, Guid second)
    {
        Assert.IsType<InvalidOperationException>(error);
        Assert.Empty((await Current.ReadAsync(first)).Backlog.Items);
        Assert.Empty((await Current.ReadAsync(second)).Backlog.Items);
        var entries = await Current.PendingAsync();
        Assert.Equal(2, entries.Count);
        return entries;
    }

    private async Task ThenOnlyTheChosenProductAdvanced(RecoveryResult result, Guid first, Guid second, EpicRequest operation)
    {
        Assert.True(result.Accepted);
        Assert.Equal(second, result.Change.ProductId);
        Assert.Equal(operation.Change.ItemId, Assert.Single((await Current.ReadAsync(second)).Backlog.Items).Id);
        Assert.Empty((await Current.ReadAsync(first)).Backlog.Items);
        Assert.Equal(first, Assert.Single(await Current.PendingAsync()).ProductId);
    }

    private Task<SqliteException> WhenSprintSeriesIsInterrupted(Guid product, Guid operation, CreateSprint command) =>
        Assert.ThrowsAsync<SqliteException>(() => Current.ExecuteAsync(product, operation, 0, command));

    private async Task ThenTheCalendarIsStillEmpty(RecoveryResult pending)
    {
        Assert.Null(pending.Accepted);
        var view = (await Current.ReadAsync(pending.Change.ProductId)).Backlog;
        Assert.Equal(0, view.CalendarRevision);
        Assert.Empty(view.Sprints);
        Assert.Equal(2, view.SprintSettings.DurationWeeks);
    }

    private async Task ThenOnlyTheCalendarAdvanced(RecoveryResult result, CreateSprint request)
    {
        Assert.True(result.Accepted);
        var view = (await Current.ReadAsync(result.Change.ProductId)).Backlog;
        Assert.Equal(1, view.CalendarRevision);
        Assert.Equal(1, view.Revision);
        Assert.Equal(1, view.SprintSettings.DurationWeeks);
        Assert.Equal(2, view.Sprints.Count);
        Assert.Equal(request.SprintId, view.Sprints[0].Id);
        Assert.Equal(request.Following![0].SprintId, view.Sprints[1].Id);
        Assert.Equal("年度 09", view.Sprints[1].Name);
        Assert.Equal(new DateOnly(2027, 1, 10), view.Sprints[1].EndDate);
        Assert.Empty(await Current.PendingAsync());
    }

    private void GivenPendingLocationUnavailable() =>
        Directory.Move(Path.Combine(_directory.FullName, "pending"), Path.Combine(_directory.FullName, "unavailable"));

    private Task<DirectoryNotFoundException> WhenIntentCannotBeSaved(Guid product) =>
        Assert.ThrowsAsync<DirectoryNotFoundException>(() => Current.ChangeProductAsync(
            new ProductChange(product, Guid.NewGuid(), 1, "改名", RegistrationAction.Rename)));

    private async Task ThenOriginalNameAndRevisionAreUnchanged(Guid product, DirectoryNotFoundException failure)
    {
        Assert.Contains("pending", failure.Message);
        var current = (await Current.ReadAsync(product)).Product;
        Assert.Equal("週末門診", current.Name);
        Assert.Equal(1, current.Revision);
    }

    private void RunSql(string sql)
    {
        using var connection = Connection(Current.DatabasePath);
        connection.Open();
        using var command = connection.CreateCommand();
        command.CommandText = sql;
        command.ExecuteNonQuery();
    }

    private static SqliteConnection Connection(string path) =>
        new(new SqliteConnectionStringBuilder { DataSource = path }.ToString());

    private void CloseWorkspace()
    {
        if (_workspace is null) return;
        using var connection = Connection(_workspace.DatabasePath);
        _workspace.Dispose();
        _workspace = null;
        SqliteConnection.ClearPool(connection);
    }

    public void Dispose()
    {
        CloseWorkspace();
        _directory.Delete(recursive: true);
    }
}
