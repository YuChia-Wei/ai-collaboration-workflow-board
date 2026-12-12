using BoardPlanning.Tests.TestSupport;
using Microsoft.Data.Sqlite;
using ProductBacklog.Applications;
using ProductBacklog.Domains;
using ProductRegistry.Applications;
using Xunit;

namespace BoardPlanning.Tests.ProductBacklog;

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
        var id = Guid.NewGuid();
        var elsewhere = SprintCalendar.Create(Guid.NewGuid())
            .Apply(0, new CreateSprint(id, "另一產品", new DateOnly(2026, 12, 14)));
        var local = SprintCalendar.Create(_product)
            .Apply(0, new CreateSprint(Guid.NewGuid(), "另一期", new DateOnly(2026, 12, 14)));
        var backlog = Backlog.Restore(_product, 0, System.Collections.Immutable.ImmutableList<Item>.Empty, null);
        var create = new CreateBacklogItem(Guid.NewGuid(), "Epic", "入口", SprintId: id);
        Assert.Throws<KeyNotFoundException>(() => backlog.Apply(0, create, DateTimeOffset.UnixEpoch, "planner", elsewhere.Find(id)));
        Assert.Throws<KeyNotFoundException>(() => backlog.Apply(0, create, DateTimeOffset.UnixEpoch, "planner", local.Find(local.Sprints[0].Id)));
        Assert.Empty(backlog.Items);
        Assert.Equal(0, backlog.Revision);
    }

    [Fact]
    public async Task Editing_an_item_and_scheduling_a_sprint_can_both_succeed_from_one_snapshot()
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
        var results = await Race(edit, schedule);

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

    [Fact]
    public async Task Two_nonoverlapping_periods_submitted_against_one_calendar_revision_have_one_winner()
    {
        var first = new CreateSprint(Guid.NewGuid(), "第一期", new DateOnly(2026, 12, 14), 1, 1, true);
        var second = new CreateSprint(Guid.NewGuid(), "第二期", new DateOnly(2026, 12, 29), 3, 2, true);
        var left = new BacklogOperation(_product, Guid.NewGuid(), 0, "planner-1", first);
        var right = new BacklogOperation(_product, Guid.NewGuid(), 0, "planner-2", second);

        var results = await Race(left, right);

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

    [Fact]
    public void A_rejected_assignment_stays_rejected_on_replay_after_the_sprint_is_created()
    {
        var service = _db.CreateBacklogService();
        var sprint = Guid.NewGuid();
        var create = new BacklogOperation(_product, Guid.NewGuid(), 0, "editor",
            new CreateBacklogItem(Guid.NewGuid(), "Epic", "入口", SprintId: sprint));
        var rejected = service.Execute(create);
        Assert.False(rejected.Accepted);
        Assert.Equal(404, rejected.Status);
        Assert.Equal(0, rejected.Revision);
        Assert.True(service.Execute(new BacklogOperation(_product, Guid.NewGuid(), 0, "planner",
            new CreateSprint(sprint, "第一期", new DateOnly(2026, 12, 14)))).Accepted);

        var reopened = _db.Reopen().CreateBacklogService();
        Assert.Equal(rejected, reopened.Execute(create));
        Assert.Empty(reopened.GetBacklog(_product).Items);

        var fresh = reopened.Execute(create with { OperationId = Guid.NewGuid() });
        Assert.True(fresh.Accepted);
        Assert.Equal(1, fresh.Revision);
        var stored = reopened.GetBacklog(_product);
        Assert.Equal(sprint, Assert.Single(stored.Items).SprintId?.Value);
        Assert.Equal(1, stored.CalendarRevision);
    }

    [Fact]
    public void Assigning_reassigning_and_clearing_an_item_only_changes_its_backlog_reference()
    {
        var service = _db.CreateBacklogService();
        var first = Guid.NewGuid();
        var second = Guid.NewGuid();
        Assert.True(service.Execute(new BacklogOperation(_product, Guid.NewGuid(), 0, "planner",
            new CreateSprint(first, "第一期", new DateOnly(2026, 12, 14)))).Accepted);
        Assert.True(service.Execute(new BacklogOperation(_product, Guid.NewGuid(), 1, "planner",
            new CreateSprint(second, "第二期", new DateOnly(2026, 12, 28)))).Accepted);
        var calendar = service.GetBacklog(_product);
        var item = Guid.NewGuid();

        Assert.True(service.Execute(new BacklogOperation(_product, Guid.NewGuid(), 0, "editor",
            new CreateBacklogItem(item, "Epic", "入口", SprintId: first))).Accepted);
        AssertAssignment(1, first);
        Assert.True(service.Execute(new BacklogOperation(_product, Guid.NewGuid(), 1, "editor",
            new EditBacklogItem(item, "入口", "", null, "", "", second, SetSprint: true))).Accepted);
        AssertAssignment(2, second);
        Assert.True(service.Execute(new BacklogOperation(_product, Guid.NewGuid(), 2, "editor",
            new EditBacklogItem(item, "入口", "", null, "", "", null, SetSprint: true))).Accepted);
        AssertAssignment(3, null);

        void AssertAssignment(int expectedRevision, Guid? expectedSprint)
        {
            var snapshot = service.GetBacklog(_product);
            Assert.Equal(expectedRevision, snapshot.Revision);
            Assert.Equal(expectedSprint, Assert.Single(snapshot.Items).SprintId?.Value);
            Assert.Equal(2, snapshot.CalendarRevision);
            Assert.Equal(calendar.SprintSettings, snapshot.SprintSettings);
            Assert.Equal<Sprint>(calendar.Sprints, snapshot.Sprints);
        }
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void An_operation_id_cannot_be_reused_across_the_two_aggregates(bool calendarFirst)
    {
        var operationId = Guid.NewGuid();
        var schedule = new BacklogOperation(_product, operationId, 0, "planner",
            new CreateSprint(Guid.NewGuid(), "第一期", new DateOnly(2026, 12, 14)));
        var create = new BacklogOperation(_product, operationId, 0, "planner",
            new CreateBacklogItem(Guid.NewGuid(), "Epic", "入口"));
        var (original, reused) = calendarFirst ? (schedule, create) : (create, schedule);
        var receipt = _db.CreateBacklogService().Execute(original);
        Assert.True(receipt.Accepted);

        var reopened = _db.Reopen().CreateBacklogService();
        var conflict = Assert.Throws<BacklogConflict>(() => reopened.Execute(reused));

        Assert.Equal("operation_payload_conflict", conflict.Message);
        Assert.Equal(receipt, reopened.FindReceipt(_product, operationId));
        Assert.Equal(receipt, reopened.Execute(original));
        var snapshot = reopened.GetBacklog(_product);
        Assert.Equal(calendarFirst ? 1 : 0, snapshot.CalendarRevision);
        Assert.Equal(calendarFirst ? 0 : 1, snapshot.Revision);
    }

    [Fact]
    public void Skipped_backlog_write_cannot_record_a_success_or_affect_the_calendar()
    {
        var service = _db.CreateBacklogService();
        var sprint = Guid.NewGuid();
        Assert.True(service.Execute(new BacklogOperation(_product, Guid.NewGuid(), 0, "planner",
            new CreateSprint(sprint, "第一期", new DateOnly(2026, 12, 14)))).Accepted);
        using var db = new SqliteConnection(new SqliteConnectionStringBuilder { DataSource = _db.DatabasePath }.ToString());
        db.Open();
        using var cmd = db.CreateCommand();
        cmd.CommandText = "CREATE TRIGGER skip_item BEFORE UPDATE OF backlog ON products BEGIN SELECT RAISE(IGNORE); END";
        cmd.ExecuteNonQuery();
        var operation = new BacklogOperation(_product, Guid.NewGuid(), 0, "editor",
            new CreateBacklogItem(Guid.NewGuid(), "Epic", "入口", SprintId: sprint));

        Assert.Throws<InvalidOperationException>(() => service.Execute(operation));

        var snapshot = service.GetBacklog(_product);
        Assert.Empty(snapshot.Items);
        Assert.Equal(0, snapshot.Revision);
        Assert.Equal(1, snapshot.CalendarRevision);
        Assert.Equal(sprint, Assert.Single(snapshot.Sprints).Id);
        Assert.Null(service.FindReceipt(_product, operation.OperationId));
        cmd.CommandText = "DROP TRIGGER skip_item";
        cmd.ExecuteNonQuery();
        Assert.True(service.Execute(operation).Accepted);
    }

    private Task<BacklogReceipt[]> Race(BacklogOperation left, BacklogOperation right)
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
