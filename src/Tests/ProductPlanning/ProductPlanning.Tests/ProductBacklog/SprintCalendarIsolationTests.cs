using ProductPlanning.Tests.TestSupport;
using Microsoft.Data.Sqlite;
using ProductBacklog.Applications;
using ProductBacklog.Domains;
using ProductRegistry.Applications;
using Xunit;

namespace ProductPlanning.Tests.ProductBacklog;

public sealed class SprintCalendarIsolationTests : IDisposable
{
    private readonly TemporaryBoardDatabase _db = new();
    private readonly Guid _product = Guid.NewGuid();

    public SprintCalendarIsolationTests()
    {
        var result = _db.CreateRegistryService().Change(
            new ProductChange(_product, Guid.NewGuid(), 0, "規劃分工", RegistrationAction.Create));
        Assert.True(result.Accepted);
    }

    public void Dispose() => _db.Dispose();

    [Fact]
    public void A_calendar_reference_must_match_both_the_backlogs_product_and_the_requested_period()
    {
        var (backlog, create, elsewhere, local) = GivenSamePeriodInAnotherProductAndDifferentLocalPeriod();

        var foreignPeriod = WhenSchedulingFrom(backlog, create, elsewhere);
        var wrongPeriod = WhenSchedulingFrom(backlog, create, local);

        ThenNeitherReferenceCanScheduleTheItem(backlog, foreignPeriod, wrongPeriod);
    }

    [Fact]
    public async Task Editing_an_item_and_scheduling_a_sprint_can_both_succeed_from_one_snapshot()
    {
        var (edit, schedule, sprintId) = GivenItemEditAndScheduleFromOneSnapshot();

        var results = await WhenSubmittingTogether(edit, schedule);

        ThenBothChangesSurviveReplay(results, edit, schedule, sprintId);
    }

    [Fact]
    public async Task Two_nonoverlapping_periods_submitted_against_one_calendar_revision_have_one_winner()
    {
        var (left, right) = GivenNonOverlappingPeriodsAtSameRevision();

        var results = await WhenSubmittingTogether(left, right);

        ThenOnlyOnePeriodAndItsDefaultsSurviveReplay(results, left, right);
    }

    [Fact]
    public void A_rejected_assignment_stays_rejected_on_replay_after_the_sprint_is_created()
    {
        var (create, sprint) = GivenAssignmentToMissingSprint();

        var rejected = WhenAssigningItem(create);
        ThenSprintWasNotFound(rejected);

        var reopened = WhenMissingSprintIsCreatedAndStoreReopens(sprint);
        ThenOriginalRequestRemainsRejected(reopened, create, rejected);

        var fresh = WhenResubmittingWithNewIdentity(reopened, create);
        ThenNewRequestAssignsItem(reopened, fresh, sprint);
    }

    [Fact]
    public void Assigning_reassigning_and_clearing_an_item_only_changes_its_backlog_reference()
    {
        var (calendar, first, second) = GivenTwoPeriods();
        var item = WhenCreatingItemInFirstPeriod(first);
        ThenOnlyTheAssignmentChanges(calendar, revision: 1, first);

        WhenMovingItem(item, fromRevision: 1, second);
        ThenOnlyTheAssignmentChanges(calendar, revision: 2, second);

        WhenMovingItem(item, fromRevision: 2, null);
        ThenOnlyTheAssignmentChanges(calendar, revision: 3, null);
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void An_operation_id_cannot_be_reused_across_the_two_aggregates(bool calendarFirst)
    {
        var (original, reused, receipt) = GivenAcceptedRequestAndSameIdentityInOtherAggregate(calendarFirst);

        var (reopened, error) = WhenReusingIdentityAfterRestart(reused);

        ThenOnlyOriginalReceiptAndRevisionRemain(reopened, error, original, receipt, calendarFirst);
    }

    [Fact]
    public void Skipped_backlog_write_cannot_record_a_success_or_affect_the_calendar()
    {
        var (operation, sprint) = GivenScheduledPeriodAndInterruptedItemWrite();

        var error = WhenWritingItemDuringInterruption(operation);
        ThenCalendarSurvivesWithoutItemOrReceipt(operation, sprint, error);

        var retry = WhenRetryingAfterStorageRecovers(operation);
        ThenAssignmentSucceeds(retry);
    }

    private (Backlog, CreateBacklogItem, SprintCalendar, SprintCalendar) GivenSamePeriodInAnotherProductAndDifferentLocalPeriod()
    {
        var id = Guid.NewGuid();
        var elsewhere = SprintCalendar.Create(Guid.NewGuid())
            .Apply(0, new CreateSprint(id, "另一產品", new DateOnly(2026, 12, 14)));
        var local = SprintCalendar.Create(_product)
            .Apply(0, new CreateSprint(Guid.NewGuid(), "另一期", new DateOnly(2026, 12, 14)));
        var backlog = Backlog.Restore(_product, 0, System.Collections.Immutable.ImmutableList<Item>.Empty, null);
        var create = new CreateBacklogItem(Guid.NewGuid(), "Epic", "入口", SprintId: id);
        return (backlog, create, elsewhere, local);
    }

    private static Exception? WhenSchedulingFrom(Backlog backlog, CreateBacklogItem create, SprintCalendar calendar) =>
        Record.Exception(() => backlog.Apply(0, create, DateTimeOffset.UnixEpoch, "planner", calendar.Find(calendar.Sprints[0].Id)));

    private static void ThenNeitherReferenceCanScheduleTheItem(Backlog backlog, Exception? foreign, Exception? wrongPeriod)
    {
        Assert.IsType<KeyNotFoundException>(foreign);
        Assert.IsType<KeyNotFoundException>(wrongPeriod);
        Assert.Empty(backlog.Items);
        Assert.Equal(0, backlog.Revision);
    }

    private (BacklogOperation, BacklogOperation, Guid) GivenItemEditAndScheduleFromOneSnapshot()
    {
        var service = _db.CreateBacklogService();
        var item = Guid.NewGuid();
        Assert.True(service.Execute(new BacklogOperation(_product, Guid.NewGuid(), 0, "editor",
            new CreateBacklogItem(item, "Epic", "入口"))).Accepted);
        var before = service.GetBacklog(_product);
        Assert.Equal(1, before.Revision);
        Assert.Equal(0, before.CalendarRevision);

        var edit = new BacklogOperation(_product, Guid.NewGuid(), before.Revision, "editor",
            new EditBacklogItem(item, "入口", "更新說明", null, "", "", null, SetSprint: false));
        var sprintId = Guid.NewGuid();
        var schedule = new BacklogOperation(_product, Guid.NewGuid(), before.CalendarRevision, "planner",
            new CreateSprint(sprintId, "第一期", new DateOnly(2026, 12, 15), 1, 2, true));
        return (edit, schedule, sprintId);
    }

    private void ThenBothChangesSurviveReplay(BacklogReceipt[] results, BacklogOperation edit, BacklogOperation schedule, Guid sprintId)
    {
        Assert.All(results, result => Assert.True(result.Accepted, result.Error));
        Assert.Equal(2, results[0].Revision);
        Assert.Equal(1, results[1].Revision);
        var reopened = _db.Reopen().CreateBacklogService();
        Assert.Equal(results[0], reopened.Execute(edit));
        Assert.Equal(results[1], reopened.Execute(schedule));
        var after = reopened.GetBacklog(_product);
        Assert.Equal(2, after.Revision);
        Assert.Equal(1, after.CalendarRevision);
        Assert.Equal("更新說明", Assert.Single(after.Items).Description);
        Assert.Equal(sprintId, Assert.Single(after.Sprints).Id);
        Assert.Equal(new SprintSettings(1, 2), after.SprintSettings);
    }

    private (BacklogOperation, BacklogOperation) GivenNonOverlappingPeriodsAtSameRevision()
    {
        var first = new CreateSprint(Guid.NewGuid(), "第一期", new DateOnly(2026, 12, 14), 1, 1, true);
        var second = new CreateSprint(Guid.NewGuid(), "第二期", new DateOnly(2026, 12, 29), 3, 2, true);
        var left = new BacklogOperation(_product, Guid.NewGuid(), 0, "planner-1", first);
        var right = new BacklogOperation(_product, Guid.NewGuid(), 0, "planner-2", second);
        return (left, right);
    }

    private void ThenOnlyOnePeriodAndItsDefaultsSurviveReplay(BacklogReceipt[] results, BacklogOperation left, BacklogOperation right)
    {
        var first = (CreateSprint)left.Change;
        var second = (CreateSprint)right.Change;
        var winner = Assert.Single(results, r => r.Accepted);
        var loser = Assert.Single(results, r => !r.Accepted);
        Assert.Equal(409, loser.Status);
        Assert.All(results, r => Assert.Equal(1, r.Revision));
        var reopened = _db.Reopen().CreateBacklogService();
        Assert.Equal(results[0], reopened.Execute(left));
        Assert.Equal(results[1], reopened.Execute(right));
        var stored = reopened.GetBacklog(_product);
        Assert.Equal(0, stored.Revision);
        Assert.Equal(1, stored.CalendarRevision);
        var leftWon = winner.OperationId == left.OperationId;
        Assert.Equal(leftWon ? first.SprintId : second.SprintId, Assert.Single(stored.Sprints).Id);
        Assert.Equal(leftWon ? new SprintSettings(1, 1) : new SprintSettings(3, 2), stored.SprintSettings);
    }

    private (BacklogOperation, Guid) GivenAssignmentToMissingSprint()
    {
        var sprint = Guid.NewGuid();
        var create = new BacklogOperation(_product, Guid.NewGuid(), 0, "editor",
            new CreateBacklogItem(Guid.NewGuid(), "Epic", "入口", SprintId: sprint));
        return (create, sprint);
    }

    private BacklogReceipt WhenAssigningItem(BacklogOperation create) => _db.CreateBacklogService().Execute(create);

    private static void ThenSprintWasNotFound(BacklogReceipt rejected)
    {
        Assert.False(rejected.Accepted);
        Assert.Equal(404, rejected.Status);
        Assert.Equal(0, rejected.Revision);
    }

    private ProductBacklogService WhenMissingSprintIsCreatedAndStoreReopens(Guid sprint)
    {
        var service = _db.CreateBacklogService();
        Assert.True(service.Execute(new BacklogOperation(_product, Guid.NewGuid(), 0, "planner",
            new CreateSprint(sprint, "第一期", new DateOnly(2026, 12, 14)))).Accepted);
        return _db.Reopen().CreateBacklogService();
    }

    private void ThenOriginalRequestRemainsRejected(ProductBacklogService reopened, BacklogOperation create, BacklogReceipt rejected)
    {
        Assert.Equal(rejected, reopened.Execute(create));
        Assert.Empty(reopened.GetBacklog(_product).Items);
    }

    private static BacklogReceipt WhenResubmittingWithNewIdentity(ProductBacklogService reopened, BacklogOperation create) =>
        reopened.Execute(create with { OperationId = Guid.NewGuid() });

    private void ThenNewRequestAssignsItem(ProductBacklogService reopened, BacklogReceipt fresh, Guid sprint)
    {
        Assert.True(fresh.Accepted);
        Assert.Equal(1, fresh.Revision);
        var stored = reopened.GetBacklog(_product);
        Assert.Equal(sprint, Assert.Single(stored.Items).SprintId?.Value);
        Assert.Equal(1, stored.CalendarRevision);
    }

    private (BacklogView, Guid, Guid) GivenTwoPeriods()
    {
        var service = _db.CreateBacklogService();
        var first = Guid.NewGuid();
        var second = Guid.NewGuid();
        Assert.True(service.Execute(new BacklogOperation(_product, Guid.NewGuid(), 0, "planner",
            new CreateSprint(first, "第一期", new DateOnly(2026, 12, 14)))).Accepted);
        Assert.True(service.Execute(new BacklogOperation(_product, Guid.NewGuid(), 1, "planner",
            new CreateSprint(second, "第二期", new DateOnly(2026, 12, 28)))).Accepted);
        var calendar = service.GetBacklog(_product);
        return (calendar, first, second);
    }

    private Guid WhenCreatingItemInFirstPeriod(Guid first)
    {
        var service = _db.CreateBacklogService();
        var item = Guid.NewGuid();
        Assert.True(service.Execute(new BacklogOperation(_product, Guid.NewGuid(), 0, "editor",
            new CreateBacklogItem(item, "Epic", "入口", SprintId: first))).Accepted);
        return item;
    }

    private void WhenMovingItem(Guid item, int fromRevision, Guid? period)
    {
        var service = _db.CreateBacklogService();
        Assert.True(service.Execute(new BacklogOperation(_product, Guid.NewGuid(), fromRevision, "editor",
            new EditBacklogItem(item, "入口", "", null, "", "", period, SetSprint: true))).Accepted);
    }

    private void ThenOnlyTheAssignmentChanges(BacklogView calendar, int revision, Guid? expectedSprint)
    {
        var service = _db.CreateBacklogService();
        var snapshot = service.GetBacklog(_product);
        Assert.Equal(revision, snapshot.Revision);
        Assert.Equal(expectedSprint, Assert.Single(snapshot.Items).SprintId?.Value);
        Assert.Equal(2, snapshot.CalendarRevision);
        Assert.Equal(calendar.SprintSettings, snapshot.SprintSettings);
        Assert.Equal<Sprint>(calendar.Sprints, snapshot.Sprints);
    }

    private (BacklogOperation, BacklogOperation, BacklogReceipt) GivenAcceptedRequestAndSameIdentityInOtherAggregate(bool calendarFirst)
    {
        var operationId = Guid.NewGuid();
        var schedule = new BacklogOperation(_product, operationId, 0, "planner",
            new CreateSprint(Guid.NewGuid(), "第一期", new DateOnly(2026, 12, 14)));
        var create = new BacklogOperation(_product, operationId, 0, "planner",
            new CreateBacklogItem(Guid.NewGuid(), "Epic", "入口"));
        var (original, reused) = calendarFirst ? (schedule, create) : (create, schedule);
        var receipt = _db.CreateBacklogService().Execute(original);
        Assert.True(receipt.Accepted);
        return (original, reused, receipt);
    }

    private (ProductBacklogService, Exception?) WhenReusingIdentityAfterRestart(BacklogOperation reused)
    {
        var reopened = _db.Reopen().CreateBacklogService();
        return (reopened, Record.Exception(() => reopened.Execute(reused)));
    }

    private void ThenOnlyOriginalReceiptAndRevisionRemain(ProductBacklogService reopened, Exception? error,
        BacklogOperation original, BacklogReceipt receipt, bool calendarFirst)
    {
        var conflict = Assert.IsType<BacklogConflict>(error);
        var operationId = original.OperationId;
        Assert.Equal("operation_payload_conflict", conflict.Message);
        Assert.Equal(receipt, reopened.FindReceipt(_product, operationId));
        Assert.Equal(receipt, reopened.Execute(original));
        var snapshot = reopened.GetBacklog(_product);
        Assert.Equal(calendarFirst ? 1 : 0, snapshot.CalendarRevision);
        Assert.Equal(calendarFirst ? 0 : 1, snapshot.Revision);
    }

    private (BacklogOperation, Guid) GivenScheduledPeriodAndInterruptedItemWrite()
    {
        var service = _db.CreateBacklogService();
        var sprint = Guid.NewGuid();
        Assert.True(service.Execute(new BacklogOperation(_product, Guid.NewGuid(), 0, "planner",
            new CreateSprint(sprint, "第一期", new DateOnly(2026, 12, 14)))).Accepted);
        ExecuteStorageCommand("CREATE TRIGGER skip_item BEFORE UPDATE OF backlog ON products BEGIN SELECT RAISE(IGNORE); END");
        var operation = new BacklogOperation(_product, Guid.NewGuid(), 0, "editor",
            new CreateBacklogItem(Guid.NewGuid(), "Epic", "入口", SprintId: sprint));
        return (operation, sprint);
    }

    private void ExecuteStorageCommand(string sql)
    {
        using var db = new SqliteConnection(new SqliteConnectionStringBuilder { DataSource = _db.DatabasePath }.ToString());
        db.Open();
        using var cmd = db.CreateCommand();
        cmd.CommandText = sql;
        cmd.ExecuteNonQuery();
    }

    private Exception? WhenWritingItemDuringInterruption(BacklogOperation operation) =>
        Record.Exception(() => _db.CreateBacklogService().Execute(operation));

    private void ThenCalendarSurvivesWithoutItemOrReceipt(BacklogOperation operation, Guid sprint, Exception? error)
    {
        Assert.IsType<InvalidOperationException>(error);
        var service = _db.CreateBacklogService();
        var snapshot = service.GetBacklog(_product);
        Assert.Empty(snapshot.Items);
        Assert.Equal(0, snapshot.Revision);
        Assert.Equal(1, snapshot.CalendarRevision);
        Assert.Equal(sprint, Assert.Single(snapshot.Sprints).Id);
        Assert.Null(service.FindReceipt(_product, operation.OperationId));
    }

    private BacklogReceipt WhenRetryingAfterStorageRecovers(BacklogOperation operation)
    {
        ExecuteStorageCommand("DROP TRIGGER skip_item");
        return _db.CreateBacklogService().Execute(operation);
    }

    private static void ThenAssignmentSucceeds(BacklogReceipt retry) => Assert.True(retry.Accepted);

    private Task<BacklogReceipt[]> WhenSubmittingTogether(BacklogOperation left, BacklogOperation right)
    {
        var start = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        var ready = 0;
        Task<BacklogReceipt> Submit(BacklogOperation operation)
        {
            var service = _db.CreateIndependentBacklogService();
            return Task.Run(async () =>
            {
                if (Interlocked.Increment(ref ready) == 2)
                    start.SetResult();
                await start.Task;
                return service.Execute(operation);
            });
        }
        return Task.WhenAll(Submit(left), Submit(right));
    }
}
