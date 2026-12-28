using System.Collections.Immutable;
using ProductPlanning.Tests.TestSupport;
using ProductBacklog.Applications;
using ProductBacklog.Domains;
using ProductRegistry.Applications;
using Xunit;

namespace ProductPlanning.Tests.ProductBacklog;

public sealed class SprintSeriesTests : IDisposable
{
    private readonly TemporaryBoardDatabase _db = new();
    private readonly Guid _product = Guid.NewGuid();
    private readonly Guid _first = Guid.NewGuid();
    private readonly Guid _second = Guid.NewGuid();
    private readonly Guid _third = Guid.NewGuid();
    private readonly ProductBacklogService _service;

    public SprintSeriesTests()
    {
        var created = _db.CreateRegistryService().Change(
            new ProductChange(_product, Guid.NewGuid(), 0, "跨年排程", RegistrationAction.Create));
        Assert.True(created.Accepted);
        _service = _db.CreateBacklogService();
    }

    public void Dispose() => _db.Dispose();

    private BacklogOperation Operation(int version, PlanningChange change) =>
        new(_product, Guid.NewGuid(), version, "planner", change);

    private CreateSprint ThreeWeeks() =>
        new(_first, "第一期", new DateOnly(2026, 12, 28), 1, 1, true,
            ImmutableList.Create(new FollowingSprint(_second, " 第二期 "), new FollowingSprint(_third, "第三期")));

    [Fact]
    public void A_series_spans_new_year_and_replays_as_one_calendar_operation()
    {
        var request = GivenThreeWeeksAcrossNewYear();

        var receipt = WhenChangingCalendar(request);

        ThenOneCalendarRevisionContainsThreePeriods(request, receipt);
    }

    [Theory]
    [InlineData(51, true)]
    [InlineData(52, false)]
    public void The_batch_limit_includes_the_first_sprint(int more, bool accepted)
    {
        var request = GivenFirstSprintAndFollowingPeriods(more);

        var receipt = WhenChangingCalendar(request);

        ThenBatchIsAcceptedOrRejectedInFull(receipt, accepted);
    }

    [Theory]
    [InlineData("overlap", 409)]
    [InlineData("existing-id", 409)]
    [InlineData("repeated-id", 409)]
    [InlineData("empty-id", 400)]
    [InlineData("blank", 400)]
    [InlineData("long", 400)]
    [InlineData("null", 400)]
    [InlineData("overflow", 400)]
    public void An_invalid_tail_leaves_no_partial_period_or_default_change(string problem, int status)
    {
        var (before, batch) = GivenInvalidLastPeriod(problem);

        var receipt = WhenChangingCalendar(batch);

        ThenWholeBatchIsRejectedAndCalendarIsUnchanged(batch, receipt, before, status);
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void Rescheduling_keeps_names_ids_and_card_versions_and_only_changes_the_selected_scope(bool following)
    {
        var (before, fourth) = GivenFourPeriodsAndCardInThird();

        var (operation, receipt) = WhenReschedulingThirdPeriod(following);

        ThenOnlySelectedPeriodsMove(before, fourth, following, operation, receipt);
    }

    [Theory]
    [InlineData("previous", 409)]
    [InlineData("previous-series", 409)]
    [InlineData("next", 409)]
    [InlineData("cross", 409)]
    [InlineData("missing", 404)]
    [InlineData("weekday", 400)]
    [InlineData("overflow", 400)]
    public void Rejected_adjustment_does_not_rewrite_periods_or_defaults(string problem, int status)
    {
        var (before, adjustment) = GivenInvalidAdjustment(problem);

        var receipt = WhenChangingCalendar(adjustment);

        ThenOriginalDatesAndDefaultsSurviveReplay(adjustment, receipt, before, status);
    }

    [Fact]
    public async Task Competing_batch_and_adjustment_commit_only_the_winning_calendar()
    {
        var (adjustment, batch) = GivenBatchAndAdjustmentAtSameRevision();

        var receipts = await WhenSubmittingBothChanges(adjustment, batch);

        ThenOnlyWinningCalendarIsStored(adjustment, batch, receipts);
    }

    private BacklogOperation GivenThreeWeeksAcrossNewYear() => Operation(0, ThreeWeeks());

    private BacklogReceipt WhenChangingCalendar(BacklogOperation request) => _service.Execute(request);

    private void ThenOneCalendarRevisionContainsThreePeriods(BacklogOperation operation, BacklogReceipt receipt)
    {
        Assert.True(receipt.Accepted);
        Assert.Equal(1, receipt.Revision);

        var restarted = _db.Reopen().CreateBacklogService();
        Assert.Equal(receipt, restarted.FindReceipt(_product, operation.OperationId));
        Assert.Equal(receipt, restarted.Execute(operation));
        var changed = ThreeWeeks() with { Following = ImmutableList.Create(new FollowingSprint(_second, "改名")) };
        Assert.Throws<BacklogConflict>(() => restarted.Execute(operation with { Change = changed }));

        var result = restarted.GetBacklog(_product);
        Assert.Equal(0, result.Revision);
        Assert.Equal(1, result.CalendarRevision);
        Assert.Equal(new SprintSettings(1, 1), result.SprintSettings);
        Assert.Equal(new[]
        {
            new Sprint(_first, "第一期", new DateOnly(2026, 12, 28), new DateOnly(2027, 1, 3)),
            new Sprint(_second, "第二期", new DateOnly(2027, 1, 4), new DateOnly(2027, 1, 10)),
            new Sprint(_third, "第三期", new DateOnly(2027, 1, 11), new DateOnly(2027, 1, 17))
        }, result.Sprints);
    }

    private BacklogOperation GivenFirstSprintAndFollowingPeriods(int more)
    {
        var following = Enumerable.Range(1, more)
            .Select(i => new FollowingSprint(Guid.NewGuid(), $"後續 {i}")).ToImmutableList();
        var command = ThreeWeeks() with { Following = following, SaveAsDefault = false };
        return Operation(0, command);
    }

    private void ThenBatchIsAcceptedOrRejectedInFull(BacklogReceipt receipt, bool accepted)
    {
        Assert.Equal(accepted ? 200 : 400, receipt.Status);
        var stored = _service.GetBacklog(_product);
        Assert.Equal(new SprintSettings(2, 1), stored.SprintSettings);
        Assert.Equal(accepted ? 1 : 0, stored.CalendarRevision);
        Assert.Equal(accepted ? 52 : 0, stored.Sprints.Count);
        if (accepted) Assert.Equal(new DateOnly(2027, 12, 26), stored.Sprints[^1].EndDate);
    }

    private (BacklogView, BacklogOperation) GivenInvalidLastPeriod(string problem)
    {
        var existing = new CreateSprint(Guid.NewGuid(), "既有", problem == "overlap"
            ? new DateOnly(2027, 1, 11) : new DateOnly(2027, 2, 1));
        Assert.True(_service.Execute(Operation(0, existing)).Accepted);
        var before = _service.GetBacklog(_product);

        var batch = ThreeWeeks();
        var original = batch.Following![1];
        var tail = problem switch
        {
            "existing-id" => original with { SprintId = existing.SprintId },
            "repeated-id" => original with { SprintId = _second },
            "empty-id" => original with { SprintId = Guid.Empty },
            "blank" => original with { Name = " " },
            "long" => original with { Name = new string('期', 161) },
            "null" => null!,
            _ => original
        };
        batch = batch with { Following = batch.Following.SetItem(1, tail) };
        if (problem == "overflow")
            batch = batch with { StartDate = new DateOnly(9999, 12, 18), StartWeekday = 6 };
        return (before, Operation(1, batch));
    }

    private void ThenWholeBatchIsRejectedAndCalendarIsUnchanged(BacklogOperation op, BacklogReceipt rejected, BacklogView before, int status)
    {
        Assert.Equal(status, rejected.Status);
        Assert.False(rejected.Accepted);
        var reopened = _db.Reopen().CreateBacklogService();
        Assert.Equal(rejected, reopened.Execute(op));
        var after = reopened.GetBacklog(_product);
        Assert.Equal(before.CalendarRevision, after.CalendarRevision);
        Assert.Equal(before.SprintSettings, after.SprintSettings);
        Assert.Equal<Sprint>(before.Sprints, after.Sprints);
    }

    private (BacklogView, CreateSprint) GivenFourPeriodsAndCardInThird()
    {
        Assert.True(_service.Execute(Operation(0, ThreeWeeks())).Accepted);
        var fourth = new CreateSprint(Guid.NewGuid(), "第四期", new DateOnly(2027, 2, 1));
        Assert.True(_service.Execute(Operation(1, fourth)).Accepted);
        var item = new CreateBacklogItem(Guid.NewGuid(), "Epic", "活動", SprintId: _third);
        Assert.True(_service.Execute(Operation(0, item)).Accepted);
        var before = _service.GetBacklog(_product);
        return (before, fourth);
    }

    private (BacklogOperation, BacklogReceipt) WhenReschedulingThirdPeriod(bool following)
    {
        var change = new RescheduleSprint(_third, new DateOnly(2027, 1, 12), 2, 2, following);
        var op = Operation(2, change);
        return (op, WhenChangingCalendar(op));
    }

    private void ThenOnlySelectedPeriodsMove(BacklogView before, CreateSprint fourth, bool following,
        BacklogOperation op, BacklogReceipt receipt)
    {
        var change = (RescheduleSprint)op.Change;
        Assert.True(receipt.Accepted);
        Assert.Equal(3, receipt.Revision);
        var reopened = _db.Reopen().CreateBacklogService();
        Assert.Equal(receipt, reopened.Execute(op));
        Assert.Throws<BacklogConflict>(() => reopened.Execute(op with { Change = change with { IncludeFollowing = !following } }));
        var after = reopened.GetBacklog(_product);
        Assert.Equal(3, after.CalendarRevision);
        Assert.Equal(before.Revision, after.Revision);
        Assert.Equal(before.Sprints[0], after.Sprints[0]);
        Assert.Equal(before.Sprints[1], after.Sprints[1]);
        Assert.Equal(new Sprint(_third, "第三期", new DateOnly(2027, 1, 12), new DateOnly(2027, 1, 25)), after.Sprints[2]);
        var expectedFourth = new Sprint(fourth.SprintId, fourth.Name, new DateOnly(2027, 1, 26), new DateOnly(2027, 2, 8));
        Assert.Equal(following ? expectedFourth : before.Sprints[3], after.Sprints[3]);
        Assert.Equal(following ? new SprintSettings(2, 2) : before.SprintSettings, after.SprintSettings);
        var card = Assert.Single(after.Items);
        Assert.Equal(_third, card.SprintId?.Value);
        Assert.Equal(before.Items[0].SourceVersion, card.SourceVersion);
        Assert.Equal(before.Items[0].UpdatedAt, card.UpdatedAt);
    }

    private (BacklogView, BacklogOperation) GivenInvalidAdjustment(string problem)
    {
        Assert.True(_service.Execute(Operation(0, ThreeWeeks())).Accepted);
        var before = _service.GetBacklog(_product);
        var adjustment = new RescheduleSprint(_second, new DateOnly(2027, 1, 4), 1, 1, false);
        var command = problem switch
        {
            "previous" or "previous-series" => adjustment with
            {
                StartDate = new DateOnly(2027, 1, 3),
                StartWeekday = 7,
                IncludeFollowing = problem == "previous-series"
            },
            "next" => adjustment with { StartDate = new DateOnly(2027, 1, 5), StartWeekday = 2 },
            "cross" => adjustment with { StartDate = new DateOnly(2027, 2, 1) },
            "missing" => adjustment with { SprintId = Guid.NewGuid() },
            "weekday" => adjustment with { StartWeekday = 3 },
            "overflow" => adjustment with
            {
                StartDate = new DateOnly(9999, 12, 25),
                StartWeekday = 6,
                IncludeFollowing = true
            },
            _ => throw new InvalidOperationException()
        };
        return (before, Operation(1, command));
    }

    private void ThenOriginalDatesAndDefaultsSurviveReplay(BacklogOperation op, BacklogReceipt receipt, BacklogView before, int status)
    {
        Assert.Equal(status, receipt.Status);
        var reopened = _db.Reopen().CreateBacklogService();
        Assert.Equal(receipt, reopened.Execute(op));
        var after = reopened.GetBacklog(_product);
        Assert.Equal(1, after.CalendarRevision);
        Assert.Equal<Sprint>(before.Sprints, after.Sprints);
        Assert.Equal(before.SprintSettings, after.SprintSettings);
    }

    private (BacklogOperation, BacklogOperation) GivenBatchAndAdjustmentAtSameRevision()
    {
        Assert.True(_service.Execute(Operation(0, ThreeWeeks())).Accepted);
        var adjustment = Operation(1, new RescheduleSprint(_second, new DateOnly(2027, 1, 6), 2, 3, true));
        var batch = Operation(1, new CreateSprint(Guid.NewGuid(), "追加", new DateOnly(2027, 3, 1),
            Following: ImmutableList.Create(new FollowingSprint(Guid.NewGuid(), "再追加"))));
        return (adjustment, batch);
    }

    private async Task<BacklogReceipt[]> WhenSubmittingBothChanges(BacklogOperation adjustment, BacklogOperation batch)
    {
        var otherWriter = _db.CreateIndependentBacklogService();
        var go = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        async Task<BacklogReceipt> Submit(ProductBacklogService writer, BacklogOperation op)
        {
            await go.Task;
            return writer.Execute(op);
        }
        var requests = new[] { Submit(_service, adjustment), Submit(otherWriter, batch) };
        go.SetResult();
        return await Task.WhenAll(requests);
    }

    private void ThenOnlyWinningCalendarIsStored(BacklogOperation adjustment, BacklogOperation batch, BacklogReceipt[] receipts)
    {
        Assert.Equal(409, Assert.Single(receipts, r => !r.Accepted).Status);
        var adjusted = Assert.Single(receipts, r => r.Accepted).OperationId == adjustment.OperationId;
        var reopened = _db.Reopen().CreateBacklogService();
        Assert.Equal(receipts[0], reopened.Execute(adjustment));
        Assert.Equal(receipts[1], reopened.Execute(batch));
        var result = reopened.GetBacklog(_product);
        Assert.Equal(2, result.CalendarRevision);
        Assert.Equal(adjusted ? 3 : 5, result.Sprints.Count);
        Assert.Equal(adjusted ? new SprintSettings(2, 3) : new SprintSettings(1, 1), result.SprintSettings);
        Assert.Equal(adjusted ? new DateOnly(2027, 1, 20) : new DateOnly(2027, 1, 11), result.Sprints[2].StartDate);
    }
}
