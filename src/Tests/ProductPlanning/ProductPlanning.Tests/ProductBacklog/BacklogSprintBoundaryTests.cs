using System.Text.Json;
using ProductPlanning.Tests.TestSupport;
using Microsoft.Data.Sqlite;
using ProductBacklog.Applications;
using ProductBacklog.Domains;
using ProductRegistry.Applications;
using Xunit;

namespace ProductPlanning.Tests.ProductBacklog;

public sealed class BacklogSprintBoundaryTests : IDisposable
{
    private TemporaryBoardDatabase? _database;
    private TemporaryBoardDatabase Database => _database ??= new TemporaryBoardDatabase();

    public void Dispose() => _database?.Dispose();

    [Fact]
    public void Should_preserve_operation_digest_input_when_using_the_product_cadence()
    {
        var original = GivenScheduleWithoutCadenceOverride();

        var command = WhenSchedulingWithProductCadence(original);

        ThenDigestInputIsUnchanged(original, command);
    }

    [Theory]
    [InlineData("calendar")]
    [InlineData("receipt")]
    public void Should_roll_back_both_sprint_and_default_if_a_write_does_not_take_effect(string target)
    {
        var operation = GivenInterruptedScheduleAndDefaultChange(target);

        var error = WhenSchedulingIsInterrupted(operation);
        ThenNoPeriodDefaultOrReceiptIsSaved(operation, error);

        var accepted = WhenRetryingAfterRecovery(operation);
        ThenPeriodAndDefaultsCommitTogether(operation, accepted);
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void Should_commit_one_period_and_only_the_selected_default_in_one_revision(bool saveAsDefault)
    {
        var operation = GivenTuesdaySprint(saveAsDefault);

        var accepted = WhenScheduling(operation);
        ThenFirstPeriodIsAccepted(accepted);

        var conflict = WhenSchedulingOverlappingWednesday(operation);
        ThenOverlapIsRejected(conflict);
        ThenReplayPreservesOnlySelectedDefaults(operation, accepted, saveAsDefault);
    }

    [Fact]
    public void Should_schedule_year_boundary_sprint_from_spec_example_and_preserve_dates_when_cadence_changes()
    {
        var (product, yearEnd) = GivenTwoWeekPeriodStartingDecember28();

        WhenCadenceChangesToWeeklyOnWednesday(product);
        ThenOverlappingJanuary6IsRejected(product);
        ThenTuesdayJanuary12IsRejected(product);

        var next = WhenSchedulingWednesdayJanuary13(product);
        ThenBothPeriodsKeepTheirOriginalDates(product, yearEnd, next);
    }

    [Theory]
    [InlineData(2025, 12, 29, 2, 1, 2026, 1, 11)]
    [InlineData(2026, 12, 28, 2, 1, 2027, 1, 10)]
    [InlineData(2027, 12, 27, 4, 1, 2028, 1, 23)]
    [InlineData(2024, 2, 26, 1, 1, 2024, 3, 3)]
    [InlineData(2026, 12, 31, 1, 4, 2027, 1, 6)]
    [InlineData(2023, 1, 1, 3, 7, 2023, 1, 21)]
    [InlineData(9999, 12, 25, 1, 6, 9999, 12, 31)]
    public void Should_calculate_inclusive_sprint_end_date_matching_calendar_oracle_across_year_and_leap_boundaries(
        int startYear, int startMonth, int startDay, int durationWeeks, int startWeekday,
        int expectedEndYear, int expectedEndMonth, int expectedEndDay)
    {
        var start = new DateOnly(startYear, startMonth, startDay);
        var expectedEnd = new DateOnly(expectedEndYear, expectedEndMonth, expectedEndDay);
        var calendar = GivenVerifiedCalendarExample(start, durationWeeks, startWeekday, expectedEnd);

        var scheduled = WhenSchedulingAcrossBoundary(calendar, start);

        ThenPeriodIncludesBothDates(scheduled, start, expectedEnd);
    }

    [Fact]
    public void Should_reject_single_day_overlap_across_year_boundary_while_allowing_adjacent_and_sorting_ascending()
    {
        var (product, yearEnd) = GivenYearEndSprintAndSundayCadence();

        var overlap = WhenSchedulingOnLastDay(product);
        ThenOneSharedDayIsRejected(overlap);

        var (later, earlier) = WhenAddingLaterThenEarlierSprints(product);
        ThenPeriodsAreStoredInDateOrder(product, earlier, yearEnd, later);
    }

    [Theory]
    [InlineData(21, 1, true)]  // Mon 21 through Sun 27, immediately before the existing sprint.
    [InlineData(22, 2, false)] // Tue 22 through Mon 28, sharing the existing sprint's first day.
    public void Should_allow_an_earlier_sprint_only_when_it_ends_before_the_existing_start(
        int startDay, int startWeekday, bool shouldAccept)
    {
        var (product, existing) = GivenYearEndSprintWithNewWeekday(startWeekday);

        var (earlier, result) = WhenSchedulingEarlierPeriod(product, startDay);

        ThenOnlyNonOverlappingEarlierPeriodIsSaved(product, existing, earlier, result, shouldAccept);
    }

    [Theory]
    [InlineData(0, false)]
    [InlineData(160, true)]
    [InlineData(161, false)]
    public void Should_require_a_nonempty_sprint_name_of_at_most_160_characters(int length, bool shouldAccept)
    {
        var product = GivenRegisteredProduct("名稱邊界");
        var name = GivenSprintName(length);

        var result = WhenSchedulingNamedPeriod(product, name);

        ThenOnlyValidNameIsSaved(product, name, result, shouldAccept);
    }

    [Fact]
    public void Should_reject_reusing_a_sprint_id_even_for_a_disjoint_period()
    {
        var (product, sprint) = GivenExistingYearEndPeriod();

        var duplicate = WhenSchedulingNextPeriodWithSameId(product, sprint);

        ThenOnlyOriginalPeriodRemains(product, sprint, duplicate);
    }

    [Fact]
    public void Should_reject_sprint_exceeding_dateonly_max_value_and_invalid_cadence()
    {
        var calendar = GivenEmptyCalendar();

        var badWeeks = WhenSettingCadence(calendar, weeks: 5, weekday: 1);
        var badWeekday = WhenSettingCadence(calendar, weeks: 2, weekday: 0);
        var overflow = WhenSchedulingBeyondLastSupportedDate(calendar);

        ThenAllThreeRequestsAreInvalid(badWeeks, badWeekday, overflow);
    }

    [Fact]
    public void Should_preserve_task_year_boundary_sprint_when_omitted_and_reject_cross_product_sprint_in_sqlite()
    {
        var assignment = GivenOnlyTaskScheduledInItsOwnProduct();

        WhenEditingDescriptionWithoutChangingSprint(assignment);
        ThenOnlyTaskKeepsItsSprint(assignment);

        var conflict = WhenMovingTaskToForeignSprint(assignment);
        ThenMoveIsRejectedAndDescriptionIsPreserved(assignment, conflict);

        WhenExplicitlyRemovingTaskFromSprint(assignment);
        ThenTaskIsUnscheduledAndCalendarIsUnchanged(assignment);
    }

    private sealed record LegacySchedule(Guid SprintId, string Name, DateOnly StartDate);

    private static LegacySchedule GivenScheduleWithoutCadenceOverride() => new(Guid.NewGuid(), "年末", new DateOnly(2026, 12, 28));

    private static CreateSprint WhenSchedulingWithProductCadence(LegacySchedule original) =>
        new(original.SprintId, original.Name, original.StartDate);

    private static void ThenDigestInputIsUnchanged(LegacySchedule original, CreateSprint command)
    {
        Assert.Equal(JsonSerializer.Serialize(original), JsonSerializer.Serialize(command));
    }

    private BacklogOperation GivenInterruptedScheduleAndDefaultChange(string target)
    {
        var product = GivenRegisteredProduct("提交中斷");
        var operation = new BacklogOperation(product, Guid.NewGuid(), 0, "local-owner",
            new CreateSprint(Guid.NewGuid(), "週二開始", new DateOnly(2026, 12, 15), 1, 2, true));
        var table = target switch
        {
            "calendar" => "sprint_calendars",
            "receipt" => "backlog_operations",
            _ => throw new ArgumentOutOfRangeException(nameof(target))
        };
        ExecuteStorageCommand($"CREATE TRIGGER skip_write BEFORE INSERT ON {table} BEGIN SELECT RAISE(IGNORE); END");
        return operation;
    }

    private void ExecuteStorageCommand(string sql)
    {
        using var db = new SqliteConnection(new SqliteConnectionStringBuilder { DataSource = Database.DatabasePath }.ToString());
        db.Open();
        using var cmd = db.CreateCommand();
        cmd.CommandText = sql;
        cmd.ExecuteNonQuery();
    }

    private Exception? WhenSchedulingIsInterrupted(BacklogOperation operation) => Record.Exception(() => WhenScheduling(operation));

    private void ThenNoPeriodDefaultOrReceiptIsSaved(BacklogOperation operation, Exception? error)
    {
        Assert.IsType<InvalidOperationException>(error);
        var product = operation.ProductId;
        var service = Database.CreateBacklogService();
        var unchanged = service.GetBacklog(product);
        Assert.Equal(0, unchanged.Revision);
        Assert.Equal(0, unchanged.CalendarRevision);
        Assert.Empty(unchanged.Sprints);
        Assert.Equal(new SprintSettings(2, 1), unchanged.SprintSettings);
        Assert.Null(service.FindReceipt(product, operation.OperationId));
    }

    private BacklogReceipt WhenRetryingAfterRecovery(BacklogOperation operation)
    {
        ExecuteStorageCommand("DROP TRIGGER skip_write");
        return WhenScheduling(operation);
    }

    private void ThenPeriodAndDefaultsCommitTogether(BacklogOperation operation, BacklogReceipt accepted)
    {
        var product = operation.ProductId;
        var service = Database.CreateBacklogService();
        Assert.True(accepted.Accepted);
        Assert.Equal(1, accepted.Revision);
        Assert.Equal(accepted, service.FindReceipt(product, operation.OperationId));
        var stored = service.GetBacklog(product);
        Assert.Equal(0, stored.Revision);
        Assert.Equal(1, stored.CalendarRevision);
        Assert.Equal(new SprintSettings(1, 2), stored.SprintSettings);
        Assert.Equal(new DateOnly(2026, 12, 21), Assert.Single(stored.Sprints).EndDate);
    }

    private BacklogOperation GivenTuesdaySprint(bool saveAsDefault)
    {
        var product = GivenRegisteredProduct("週期與排程");
        var sprint = new CreateSprint(Guid.NewGuid(), "週二開始", new DateOnly(2026, 12, 15), 1, 2, saveAsDefault);
        return new BacklogOperation(product, Guid.NewGuid(), 0, "local-owner", sprint);
    }

    private BacklogReceipt WhenScheduling(BacklogOperation operation) => Database.CreateBacklogService().Execute(operation);

    private static void ThenFirstPeriodIsAccepted(BacklogReceipt accepted)
    {
        Assert.True(accepted.Accepted);
        Assert.Equal(1, accepted.Revision);
    }

    private BacklogReceipt WhenSchedulingOverlappingWednesday(BacklogOperation operation)
    {
        var service = Database.CreateBacklogService();
        var other = new CreateSprint(Guid.NewGuid(), "週三開始", new DateOnly(2026, 12, 16), 3, 3, true);
        return service.Execute(operation with { OperationId = Guid.NewGuid(), ExpectedRevision = 1, Change = other });
    }

    private static void ThenOverlapIsRejected(BacklogReceipt conflict)
    {
        Assert.False(conflict.Accepted);
        Assert.Equal(409, conflict.Status);
        Assert.Equal(1, conflict.Revision);
    }

    private void ThenReplayPreservesOnlySelectedDefaults(BacklogOperation operation, BacklogReceipt accepted, bool saveAsDefault)
    {
        var sprint = (CreateSprint)operation.Change;
        var product = operation.ProductId;
        var restarted = Database.Reopen().CreateBacklogService();
        Assert.Equal(accepted, restarted.Execute(operation));
        Assert.Throws<BacklogConflict>(() => restarted.Execute(operation with { Change = sprint with { DurationWeeks = 4 } }));
        var stored = restarted.GetBacklog(product);
        Assert.Equal(0, stored.Revision);
        Assert.Equal(1, stored.CalendarRevision);
        Assert.Equal(saveAsDefault ? new SprintSettings(1, 2) : new SprintSettings(2, 1), stored.SprintSettings);
        Assert.Equal(new Sprint(sprint.SprintId, sprint.Name, sprint.StartDate, new DateOnly(2026, 12, 21)),
            Assert.Single(stored.Sprints));
    }

    private (Guid, Guid) GivenTwoWeekPeriodStartingDecember28()
    {
        var productId = GivenRegisteredProduct("年末規劃");
        var service = Database.CreateBacklogService();
        var yearEndSprintId = Guid.NewGuid();
        var yearEndStart = new DateOnly(2026, 12, 28);
        var expectedYearEnd = PlanningOracles.ComputeInclusiveSprintEndDate(yearEndStart, durationWeeks: 2);
        Assert.Equal(new DateOnly(2027, 1, 10), expectedYearEnd);

        var createdYearEnd = service.Execute(new BacklogOperation(productId, Guid.NewGuid(), 0, "local-owner",
            new CreateSprint(yearEndSprintId, " 年末整理 ", yearEndStart)));
        Assert.True(createdYearEnd.Accepted);
        Assert.Equal(1, createdYearEnd.Revision);
        return (productId, yearEndSprintId);
    }

    private void WhenCadenceChangesToWeeklyOnWednesday(Guid productId)
    {
        var service = Database.CreateBacklogService();
        var configure = service.Execute(new BacklogOperation(productId, Guid.NewGuid(), 1, "local-owner",
            new ConfigureSprints(DurationWeeks: 1, StartWeekday: 3)));
        Assert.True(configure.Accepted);
        Assert.Equal(2, configure.Revision);
    }

    private void ThenOverlappingJanuary6IsRejected(Guid productId)
    {
        var service = Database.CreateBacklogService();
        var overlap = service.Execute(new BacklogOperation(productId, Guid.NewGuid(), 2, "local-owner",
            new CreateSprint(Guid.NewGuid(), "重疊期", new DateOnly(2027, 1, 6))));
        Assert.False(overlap.Accepted);
        Assert.Equal(409, overlap.Status);
        Assert.Equal(2, overlap.Revision);
    }

    private void ThenTuesdayJanuary12IsRejected(Guid productId)
    {
        var service = Database.CreateBacklogService();
        var wrongWeekday = service.Execute(new BacklogOperation(productId, Guid.NewGuid(), 2, "local-owner",
            new CreateSprint(Guid.NewGuid(), "錯誤星期", new DateOnly(2027, 1, 12))));
        Assert.False(wrongWeekday.Accepted);
        Assert.Equal(400, wrongWeekday.Status);
        Assert.Equal(2, wrongWeekday.Revision);
    }

    private Guid WhenSchedulingWednesdayJanuary13(Guid productId)
    {
        var service = Database.CreateBacklogService();
        var newYearSprintId = Guid.NewGuid();
        var newYearStart = new DateOnly(2027, 1, 13);
        var newYearReceipt = service.Execute(new BacklogOperation(productId, Guid.NewGuid(), 2, "local-owner",
            new CreateSprint(newYearSprintId, "新年度第一期", newYearStart)));
        Assert.True(newYearReceipt.Accepted);
        Assert.Equal(3, newYearReceipt.Revision);
        return newYearSprintId;
    }

    private void ThenBothPeriodsKeepTheirOriginalDates(Guid productId, Guid yearEndSprintId, Guid newYearSprintId)
    {
        var yearEndStart = new DateOnly(2026, 12, 28);
        var newYearStart = new DateOnly(2027, 1, 13);
        var persisted = Database.Reopen().CreateBacklogService().GetBacklog(productId);
        Assert.Equal(0, persisted.Revision);
        Assert.Equal(3, persisted.CalendarRevision);
        Assert.Equal(new SprintSettings(1, 3), persisted.SprintSettings);
        Assert.Equal(2, persisted.Sprints.Count);
        Assert.Equal(new Sprint(yearEndSprintId, "年末整理", yearEndStart, new DateOnly(2027, 1, 10)), persisted.Sprints[0]);
        Assert.Equal(new Sprint(newYearSprintId, "新年度第一期", newYearStart, new DateOnly(2027, 1, 19)), persisted.Sprints[1]);
    }

    private static SprintCalendar GivenVerifiedCalendarExample(DateOnly startDate, int durationWeeks, int startWeekday, DateOnly expectedEndDate)
    {
        // Verify test case inputs against independent ISO weekday & inclusive calendar math oracles.
        Assert.Equal(startWeekday, PlanningOracles.IsoWeekday(startDate));
        Assert.Equal(expectedEndDate, PlanningOracles.ComputeInclusiveSprintEndDate(startDate, durationWeeks));
        return SprintCalendar.Create(Guid.NewGuid()).Apply(0, new ConfigureSprints(durationWeeks, startWeekday));
    }

    private static SprintCalendar WhenSchedulingAcrossBoundary(SprintCalendar calendar, DateOnly startDate) =>
        calendar.Apply(1, new CreateSprint(Guid.NewGuid(), "跨邊界期間", startDate));

    private static void ThenPeriodIncludesBothDates(SprintCalendar calendar, DateOnly startDate, DateOnly expectedEndDate)
    {
        var sprint = Assert.Single(calendar.Sprints);
        Assert.Equal(startDate, sprint.StartDate);
        Assert.Equal(expectedEndDate, sprint.EndDate);
    }

    private (Guid, Guid) GivenYearEndSprintAndSundayCadence()
    {
        var productId = GivenRegisteredProduct("邊界重疊驗證");
        var service = Database.CreateBacklogService();
        var sprintEarlierId = Guid.NewGuid();
        Assert.True(service.Execute(new BacklogOperation(productId, Guid.NewGuid(), 0, "local-owner",
            new CreateSprint(sprintEarlierId, "跨年一期", new DateOnly(2026, 12, 28)))).Accepted);
        Assert.True(service.Execute(new BacklogOperation(productId, Guid.NewGuid(), 1, "local-owner",
            new ConfigureSprints(1, 7))).Accepted);
        return (productId, sprintEarlierId);
    }

    private BacklogReceipt WhenSchedulingOnLastDay(Guid productId)
    {
        var service = Database.CreateBacklogService();
        return service.Execute(new BacklogOperation(productId, Guid.NewGuid(), 2, "local-owner",
            new CreateSprint(Guid.NewGuid(), "單日接觸", new DateOnly(2027, 1, 10))));
    }

    private static void ThenOneSharedDayIsRejected(BacklogReceipt singleDayTouch)
    {
        Assert.False(singleDayTouch.Accepted);
        Assert.Equal(409, singleDayTouch.Status);
    }

    private (Guid, Guid) WhenAddingLaterThenEarlierSprints(Guid productId)
    {
        var service = Database.CreateBacklogService();
        var sprintLaterId = Guid.NewGuid();
        Assert.True(service.Execute(new BacklogOperation(productId, Guid.NewGuid(), 2, "local-owner",
            new CreateSprint(sprintLaterId, "一月期間", new DateOnly(2027, 1, 17)))).Accepted);
        var beforeYearEndId = Guid.NewGuid();
        var beforeYearEnd = service.Execute(new BacklogOperation(productId, Guid.NewGuid(), 3, "local-owner",
            new CreateSprint(beforeYearEndId, "十二月中旬", new DateOnly(2026, 12, 20))));
        Assert.True(beforeYearEnd.Accepted);
        return (sprintLaterId, beforeYearEndId);
    }

    private void ThenPeriodsAreStoredInDateOrder(Guid productId, Guid beforeYearEndId, Guid sprintEarlierId, Guid sprintLaterId)
    {
        var service = Database.CreateBacklogService();
        var sprints = service.GetBacklog(productId).Sprints;
        Assert.Equal(new[] { beforeYearEndId, sprintEarlierId, sprintLaterId }, sprints.Select(s => s.Id));
        Assert.Equal(
            new[] { new DateOnly(2026, 12, 20), new DateOnly(2026, 12, 28), new DateOnly(2027, 1, 17) },
            sprints.Select(s => s.StartDate));
    }

    private (Guid, Guid) GivenYearEndSprintWithNewWeekday(int startWeekday)
    {
        var productId = GivenRegisteredProduct("補排前一期");
        var service = Database.CreateBacklogService();
        var existingId = Guid.NewGuid();
        Assert.True(service.Execute(new BacklogOperation(productId, Guid.NewGuid(), 0, "local-owner",
            new CreateSprint(existingId, "年末", new DateOnly(2026, 12, 28)))).Accepted);
        Assert.True(service.Execute(new BacklogOperation(productId, Guid.NewGuid(), 1, "local-owner",
            new ConfigureSprints(1, startWeekday))).Accepted);
        return (productId, existingId);
    }

    private (Guid, BacklogReceipt) WhenSchedulingEarlierPeriod(Guid productId, int startDay)
    {
        var service = Database.CreateBacklogService();
        var earlierId = Guid.NewGuid();
        var result = service.Execute(new BacklogOperation(productId, Guid.NewGuid(), 2, "local-owner",
            new CreateSprint(earlierId, "前一期", new DateOnly(2026, 12, startDay))));
        return (earlierId, result);
    }

    private void ThenOnlyNonOverlappingEarlierPeriodIsSaved(Guid productId, Guid existingId, Guid earlierId,
        BacklogReceipt result, bool shouldAccept)
    {
        Assert.Equal(shouldAccept, result.Accepted);
        var saved = Database.Reopen().CreateBacklogService().GetBacklog(productId);
        if (shouldAccept)
        {
            Assert.Equal(3, saved.CalendarRevision);
            Assert.Equal(new[] { earlierId, existingId }, saved.Sprints.Select(s => s.Id));
            Assert.Equal(new DateOnly(2026, 12, 27), saved.Sprints.First().EndDate);
        }
        else
        {
            Assert.Equal(409, result.Status);
            Assert.Equal(2, saved.CalendarRevision);
            Assert.Equal(existingId, Assert.Single(saved.Sprints).Id);
        }
    }

    private static string GivenSprintName(int length) => new('期', length);

    private BacklogReceipt WhenSchedulingNamedPeriod(Guid productId, string name)
    {
        var service = Database.CreateBacklogService();
        return service.Execute(new BacklogOperation(productId, Guid.NewGuid(), 0, "local-owner",
            new CreateSprint(Guid.NewGuid(), name, new DateOnly(2026, 12, 28))));
    }

    private void ThenOnlyValidNameIsSaved(Guid productId, string name, BacklogReceipt result, bool shouldAccept)
    {
        var service = Database.CreateBacklogService();
        Assert.Equal(shouldAccept, result.Accepted);
        var saved = service.GetBacklog(productId);
        if (shouldAccept)
        {
            Assert.Equal(1, saved.CalendarRevision);
            Assert.Equal(name, Assert.Single(saved.Sprints).Name);
        }
        else
        {
            Assert.Equal(400, result.Status);
            Assert.Empty(saved.Sprints);
            Assert.Equal(0, saved.Revision);
            Assert.Equal(0, saved.CalendarRevision);
        }
    }

    private (Guid, Guid) GivenExistingYearEndPeriod()
    {
        var productId = GivenRegisteredProduct("期間識別");
        var service = Database.CreateBacklogService();
        var sprintId = Guid.NewGuid();
        var firstStart = new DateOnly(2026, 12, 28);
        Assert.True(service.Execute(new BacklogOperation(productId, Guid.NewGuid(), 0, "local-owner",
            new CreateSprint(sprintId, "原期間", firstStart))).Accepted);
        return (productId, sprintId);
    }

    private BacklogReceipt WhenSchedulingNextPeriodWithSameId(Guid productId, Guid sprintId)
    {
        var service = Database.CreateBacklogService();
        return service.Execute(new BacklogOperation(productId, Guid.NewGuid(), 1, "local-owner",
            new CreateSprint(sprintId, "下一期", new DateOnly(2027, 1, 11))));
    }

    private void ThenOnlyOriginalPeriodRemains(Guid productId, Guid sprintId, BacklogReceipt duplicate)
    {
        var firstStart = new DateOnly(2026, 12, 28);
        Assert.False(duplicate.Accepted);
        Assert.Equal(409, duplicate.Status);
        var saved = Database.Reopen().CreateBacklogService().GetBacklog(productId);
        Assert.Equal(1, saved.CalendarRevision);
        Assert.Equal(new Sprint(sprintId, "原期間", firstStart, new DateOnly(2027, 1, 10)),
            Assert.Single(saved.Sprints));
    }

    private static SprintCalendar GivenEmptyCalendar() => SprintCalendar.Create(Guid.NewGuid());

    private static Exception? WhenSettingCadence(SprintCalendar calendar, int weeks, int weekday) =>
        Record.Exception(() => calendar.Apply(0, new ConfigureSprints(weeks, weekday)));

    private static Exception? WhenSchedulingBeyondLastSupportedDate(SprintCalendar calendar)
    {
        var maxBoundaryStart = new DateOnly(9999, 12, 27);
        Assert.Equal(1, PlanningOracles.IsoWeekday(maxBoundaryStart));
        return Record.Exception(() =>
            calendar.Apply(0, new CreateSprint(Guid.NewGuid(), "年份溢位", maxBoundaryStart)));
    }

    private static void ThenAllThreeRequestsAreInvalid(Exception? badWeeks, Exception? badWeekday, Exception? overflow)
    {
        Assert.IsType<ArgumentException>(badWeeks);
        Assert.IsType<ArgumentException>(badWeekday);
        Assert.IsType<ArgumentException>(overflow);
    }

    private sealed record Assignment(Guid Product, Guid Sprint, Guid ForeignSprint, Guid Story, Guid Task);

    private Assignment GivenOnlyTaskScheduledInItsOwnProduct()
    {
        var productA = GivenRegisteredProduct("產品 A");
        var productB = GivenRegisteredProduct("產品 B");
        var service = Database.CreateBacklogService();

        var sprintA = Guid.NewGuid();
        var sprintB = Guid.NewGuid();
        Assert.True(service.Execute(new BacklogOperation(productA, Guid.NewGuid(), 0, "local-owner",
            new CreateSprint(sprintA, "年末整理", new DateOnly(2026, 12, 28)))).Accepted);
        Assert.True(service.Execute(new BacklogOperation(productB, Guid.NewGuid(), 0, "local-owner",
            new CreateSprint(sprintB, "B 年末", new DateOnly(2026, 12, 28)))).Accepted);

        var epic = Guid.NewGuid();
        var feature = Guid.NewGuid();
        var story = Guid.NewGuid();
        var task = Guid.NewGuid();

        Assert.True(service.Execute(new BacklogOperation(productA, Guid.NewGuid(), 0, "local-owner",
            new CreateBacklogItem(epic, "Epic", "E"))).Accepted);
        Assert.True(service.Execute(new BacklogOperation(productA, Guid.NewGuid(), 1, "local-owner",
            new CreateBacklogItem(feature, "Feature", "F", ParentId: epic))).Accepted);
        Assert.True(service.Execute(new BacklogOperation(productA, Guid.NewGuid(), 2, "local-owner",
            new CreateBacklogItem(story, "User Story", "US", ParentId: feature))).Accepted);
        Assert.True(service.Execute(new BacklogOperation(productA, Guid.NewGuid(), 3, "local-owner",
            new CreateBacklogItem(task, "Task", "T", ParentId: story))).Accepted);

        // Assign Task to sprintA; Story remains unscheduled.
        var assign = service.Execute(new BacklogOperation(productA, Guid.NewGuid(), 4, "local-owner",
            new EditBacklogItem(task, "T", "", null, "", "", sprintA, SetSprint: true)));
        Assert.True(assign.Accepted);
        return new(productA, sprintA, sprintB, story, task);
    }

    private void WhenEditingDescriptionWithoutChangingSprint(Assignment assignment)
    {
        var service = Database.CreateBacklogService();
        var (productA, _, _, _, task) = assignment;
        var editDescriptionOnly = service.Execute(new BacklogOperation(productA, Guid.NewGuid(), 5, "local-owner",
            new EditBacklogItem(task, "T", "保留排期", null, "", "", null, SetSprint: false)));
        Assert.True(editDescriptionOnly.Accepted);
    }

    private void ThenOnlyTaskKeepsItsSprint(Assignment assignment)
    {
        var (productA, sprintA, _, story, task) = assignment;
        var afterEdit = Database.Reopen().CreateBacklogService().GetBacklog(productA);
        Assert.Equal(sprintA, afterEdit.Items.Single(i => i.Id == task).SprintId?.Value);
        Assert.Null(afterEdit.Items.Single(i => i.Id == story).SprintId);
    }

    private BacklogReceipt WhenMovingTaskToForeignSprint(Assignment assignment)
    {
        var service = Database.CreateBacklogService();
        var (productA, _, sprintB, _, task) = assignment;
        return service.Execute(new BacklogOperation(productA, Guid.NewGuid(), 6, "local-owner",
            new EditBacklogItem(task, "T", "跨產品", null, "", "", sprintB, SetSprint: true)));
    }

    private void ThenMoveIsRejectedAndDescriptionIsPreserved(Assignment assignment, BacklogReceipt crossSprint)
    {
        var service = Database.CreateBacklogService();
        var (productA, sprintA, _, _, task) = assignment;
        Assert.False(crossSprint.Accepted);
        Assert.Equal(404, crossSprint.Status);
        Assert.Equal(6, crossSprint.Revision);
        var rejected = service.GetBacklog(productA);
        Assert.Equal(1, rejected.CalendarRevision);
        var unchanged = rejected.Items.Single(i => i.Id == task);
        Assert.Equal(sprintA, unchanged.SprintId?.Value);
        Assert.Equal("保留排期", unchanged.Description);
    }

    private void WhenExplicitlyRemovingTaskFromSprint(Assignment assignment)
    {
        var service = Database.CreateBacklogService();
        var (productA, _, _, _, task) = assignment;
        var clearSprint = service.Execute(new BacklogOperation(productA, Guid.NewGuid(), 6, "local-owner",
            new EditBacklogItem(task, "T", "移出排期", null, "", "", null, SetSprint: true)));
        Assert.True(clearSprint.Accepted);
    }

    private void ThenTaskIsUnscheduledAndCalendarIsUnchanged(Assignment assignment)
    {
        var (productA, _, _, _, task) = assignment;
        var cleared = Database.Reopen().CreateBacklogService().GetBacklog(productA);
        Assert.Equal(1, cleared.CalendarRevision);
        Assert.Equal(7, cleared.Revision);
        Assert.Null(cleared.Items.Single(i => i.Id == task).SprintId);
    }

    private Guid GivenRegisteredProduct(string name)
    {
        var productId = Guid.NewGuid();
        var receipt = Database.CreateRegistryService().Change(
            new ProductChange(productId, Guid.NewGuid(), 0, name, RegistrationAction.Create));
        Assert.True(receipt.Accepted);
        return productId;
    }
}
