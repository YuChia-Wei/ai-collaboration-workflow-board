using System.Text.Json;
using BoardPlanning.Tests.TestSupport;
using Microsoft.Data.Sqlite;
using ProductBacklog.Applications;
using ProductBacklog.Domains;
using ProductRegistry.Applications;
using Xunit;

namespace BoardPlanning.Tests.ProductBacklog;

public sealed class BacklogSprintBoundaryTests : IDisposable
{
    private readonly TemporaryBoardDatabase _db = new();

    public void Dispose() => _db.Dispose();

    [Fact]
    public void Should_preserve_operation_digest_input_when_using_the_product_cadence()
    {
        var original = new { SprintId = Guid.NewGuid(), Name = "年末", StartDate = new DateOnly(2026, 12, 28) };
        var command = new CreateSprint(original.SprintId, original.Name, original.StartDate);
        Assert.Equal(JsonSerializer.Serialize(original), JsonSerializer.Serialize(command));
    }

    [Theory]
    [InlineData("INSERT ON sprint_calendars")]
    [InlineData("INSERT ON backlog_operations")]
    public void Should_roll_back_both_sprint_and_default_if_a_write_does_not_take_effect(string target)
    {
        var product = GivenRegisteredProduct("提交中斷");
        var service = _db.CreateBacklogService();
        var operation = new BacklogOperation(product, Guid.NewGuid(), 0, "local-owner",
            new CreateSprint(Guid.NewGuid(), "週二開始", new DateOnly(2026, 12, 15), 1, 2, true));
        using var db = new SqliteConnection(new SqliteConnectionStringBuilder { DataSource = _db.DatabasePath }.ToString());
        db.Open();
        using var cmd = db.CreateCommand();
        cmd.CommandText = $"CREATE TRIGGER skip_write BEFORE {target} BEGIN SELECT RAISE(IGNORE); END";
        cmd.ExecuteNonQuery();

        Assert.Throws<InvalidOperationException>(() => service.Execute(operation));
        var unchanged = service.GetBacklog(product);
        Assert.Equal(0, unchanged.Revision);
        Assert.Equal(0, unchanged.CalendarRevision);
        Assert.Empty(unchanged.Sprints);
        Assert.Equal(new SprintSettings(2, 1), unchanged.SprintSettings);
        Assert.Null(service.FindReceipt(product, operation.OperationId));

        cmd.CommandText = "DROP TRIGGER skip_write";
        cmd.ExecuteNonQuery();
        var accepted = service.Execute(operation);
        Assert.True(accepted.Accepted);
        Assert.Equal(1, accepted.Revision);
        Assert.Equal(accepted, service.FindReceipt(product, operation.OperationId));
        var stored = service.GetBacklog(product);
        Assert.Equal(0, stored.Revision);
        Assert.Equal(1, stored.CalendarRevision);
        Assert.Equal(new SprintSettings(1, 2), stored.SprintSettings);
        Assert.Equal(new DateOnly(2026, 12, 21), Assert.Single(stored.Sprints).EndDate);
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void Should_commit_one_period_and_only_the_selected_default_in_one_revision(bool saveAsDefault)
    {
        var product = GivenRegisteredProduct("週期與排程");
        var service = _db.CreateBacklogService();
        var sprint = new CreateSprint(Guid.NewGuid(), "週二開始", new DateOnly(2026, 12, 15), 1, 2, saveAsDefault);
        var operation = new BacklogOperation(product, Guid.NewGuid(), 0, "local-owner", sprint);
        var accepted = service.Execute(operation);
        Assert.True(accepted.Accepted);
        Assert.Equal(1, accepted.Revision);

        var other = new CreateSprint(Guid.NewGuid(), "週三開始", new DateOnly(2026, 12, 16), 3, 3, true);
        var conflict = service.Execute(operation with { OperationId = Guid.NewGuid(), ExpectedRevision = 1, Change = other });
        Assert.False(conflict.Accepted);
        Assert.Equal(409, conflict.Status);
        Assert.Equal(1, conflict.Revision);

        var restarted = _db.Reopen().CreateBacklogService();
        Assert.Equal(accepted, restarted.Execute(operation));
        Assert.Throws<BacklogConflict>(() => restarted.Execute(operation with { Change = sprint with { DurationWeeks = 4 } }));
        var stored = restarted.GetBacklog(product);
        Assert.Equal(0, stored.Revision);
        Assert.Equal(1, stored.CalendarRevision);
        Assert.Equal(saveAsDefault ? new SprintSettings(1, 2) : new SprintSettings(2, 1), stored.SprintSettings);
        Assert.Equal(new Sprint(sprint.SprintId, sprint.Name, sprint.StartDate, new DateOnly(2026, 12, 21)),
            Assert.Single(stored.Sprints));
    }

    [Fact]
    public void Should_schedule_year_boundary_sprint_from_spec_example_and_preserve_dates_when_cadence_changes()
    {
        var productId = GivenRegisteredProduct("年末規劃");
        var service = _db.CreateBacklogService();
        var yearEndSprintId = Guid.NewGuid();
        var newYearSprintId = Guid.NewGuid();

        // Given default cadence (2 weeks, Monday=1), create "年末整理" on 2026-12-28 (Monday).
        var yearEndStart = new DateOnly(2026, 12, 28);
        var expectedYearEnd = PlanningOracles.ComputeInclusiveSprintEndDate(yearEndStart, durationWeeks: 2);
        Assert.Equal(new DateOnly(2027, 1, 10), expectedYearEnd);

        var createdYearEnd = service.Execute(new BacklogOperation(productId, Guid.NewGuid(), 0, "local-owner",
            new CreateSprint(yearEndSprintId, " 年末整理 ", yearEndStart)));
        Assert.True(createdYearEnd.Accepted);
        Assert.Equal(1, createdYearEnd.Revision);

        // When cadence changes to 1 week starting Wednesday (3).
        var configure = service.Execute(new BacklogOperation(productId, Guid.NewGuid(), 1, "local-owner",
            new ConfigureSprints(DurationWeeks: 1, StartWeekday: 3)));
        Assert.True(configure.Accepted);
        Assert.Equal(2, configure.Revision);

        // Then overlapping 2027-01-06 (Wednesday) is rejected (409), wrong weekday 2027-01-12 (Tuesday) is rejected (400),
        // and non-overlapping 2027-01-13 (Wednesday) succeeds with inclusive end 2027-01-19.
        var overlap = service.Execute(new BacklogOperation(productId, Guid.NewGuid(), 2, "local-owner",
            new CreateSprint(Guid.NewGuid(), "重疊期", new DateOnly(2027, 1, 6))));
        Assert.False(overlap.Accepted);
        Assert.Equal(409, overlap.Status);
        Assert.Equal(2, overlap.Revision);

        var wrongWeekday = service.Execute(new BacklogOperation(productId, Guid.NewGuid(), 2, "local-owner",
            new CreateSprint(Guid.NewGuid(), "錯誤星期", new DateOnly(2027, 1, 12))));
        Assert.False(wrongWeekday.Accepted);
        Assert.Equal(400, wrongWeekday.Status);
        Assert.Equal(2, wrongWeekday.Revision);

        var newYearStart = new DateOnly(2027, 1, 13);
        var newYearReceipt = service.Execute(new BacklogOperation(productId, Guid.NewGuid(), 2, "local-owner",
            new CreateSprint(newYearSprintId, "新年度第一期", newYearStart)));
        Assert.True(newYearReceipt.Accepted);
        Assert.Equal(3, newYearReceipt.Revision);

        var persisted = _db.Reopen().CreateBacklogService().GetBacklog(productId);
        Assert.Equal(0, persisted.Revision);
        Assert.Equal(3, persisted.CalendarRevision);
        Assert.Equal(new SprintSettings(1, 3), persisted.SprintSettings);
        Assert.Equal(2, persisted.Sprints.Count);
        Assert.Equal(new Sprint(yearEndSprintId, "年末整理", yearEndStart, new DateOnly(2027, 1, 10)), persisted.Sprints[0]);
        Assert.Equal(new Sprint(newYearSprintId, "新年度第一期", newYearStart, new DateOnly(2027, 1, 19)), persisted.Sprints[1]);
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
        var startDate = new DateOnly(startYear, startMonth, startDay);
        var expectedEndDate = new DateOnly(expectedEndYear, expectedEndMonth, expectedEndDay);

        // Verify test case inputs against independent ISO weekday & inclusive calendar math oracles.
        Assert.Equal(startWeekday, PlanningOracles.IsoWeekday(startDate));
        Assert.Equal(expectedEndDate, PlanningOracles.ComputeInclusiveSprintEndDate(startDate, durationWeeks));

        var calendar = SprintCalendar.Create(Guid.NewGuid())
            .Apply(0, new ConfigureSprints(durationWeeks, startWeekday))
            .Apply(1, new CreateSprint(Guid.NewGuid(), "跨邊界期間", startDate));

        var sprint = Assert.Single(calendar.Sprints);
        Assert.Equal(startDate, sprint.StartDate);
        Assert.Equal(expectedEndDate, sprint.EndDate);
    }

    [Fact]
    public void Should_reject_single_day_overlap_across_year_boundary_while_allowing_adjacent_and_sorting_ascending()
    {
        var productId = GivenRegisteredProduct("邊界重疊驗證");
        var service = _db.CreateBacklogService();

        // Set 1-week cadence starting Sunday (7) so 2027-01-10 (exact EndDate of 2026-12-28..2027-01-10) is a valid start day.
        var sprintLaterId = Guid.NewGuid();
        var sprintEarlierId = Guid.NewGuid();

        // First create a 2-week Monday sprint starting 2026-12-28 (ends Sunday 2027-01-10).
        Assert.True(service.Execute(new BacklogOperation(productId, Guid.NewGuid(), 0, "local-owner",
            new CreateSprint(sprintEarlierId, "跨年一期", new DateOnly(2026, 12, 28)))).Accepted);

        // Switch to 1-week Sunday (7) and test single-day boundary touch on 2027-01-10.
        Assert.True(service.Execute(new BacklogOperation(productId, Guid.NewGuid(), 1, "local-owner",
            new ConfigureSprints(1, 7))).Accepted);

        var singleDayTouch = service.Execute(new BacklogOperation(productId, Guid.NewGuid(), 2, "local-owner",
            new CreateSprint(Guid.NewGuid(), "單日接觸", new DateOnly(2027, 1, 10))));
        Assert.False(singleDayTouch.Accepted);
        Assert.Equal(409, singleDayTouch.Status);

        // Next Sunday 2027-01-17 is adjacent/gapped and succeeds.
        Assert.True(service.Execute(new BacklogOperation(productId, Guid.NewGuid(), 2, "local-owner",
            new CreateSprint(sprintLaterId, "一月期間", new DateOnly(2027, 1, 17)))).Accepted);

        // Now create an earlier 1-week Sunday sprint 2026-12-20..2026-12-26 (adjacent before 2026-12-28) out of order.
        var beforeYearEndId = Guid.NewGuid();
        var beforeYearEnd = service.Execute(new BacklogOperation(productId, Guid.NewGuid(), 3, "local-owner",
            new CreateSprint(beforeYearEndId, "十二月中旬", new DateOnly(2026, 12, 20))));
        Assert.True(beforeYearEnd.Accepted);

        var sprints = service.GetBacklog(productId).Sprints;
        Assert.Equal(new[] { beforeYearEndId, sprintEarlierId, sprintLaterId }, sprints.Select(s => s.Id));
        Assert.Equal(
            new[] { new DateOnly(2026, 12, 20), new DateOnly(2026, 12, 28), new DateOnly(2027, 1, 17) },
            sprints.Select(s => s.StartDate));
    }

    [Theory]
    [InlineData(21, 1, true)]  // Mon 21 through Sun 27, immediately before the existing sprint.
    [InlineData(22, 2, false)] // Tue 22 through Mon 28, sharing the existing sprint's first day.
    public void Should_allow_an_earlier_sprint_only_when_it_ends_before_the_existing_start(
        int startDay, int startWeekday, bool shouldAccept)
    {
        var productId = GivenRegisteredProduct("補排前一期");
        var service = _db.CreateBacklogService();
        var existingId = Guid.NewGuid();
        Assert.True(service.Execute(new BacklogOperation(productId, Guid.NewGuid(), 0, "local-owner",
            new CreateSprint(existingId, "年末", new DateOnly(2026, 12, 28)))).Accepted);
        Assert.True(service.Execute(new BacklogOperation(productId, Guid.NewGuid(), 1, "local-owner",
            new ConfigureSprints(1, startWeekday))).Accepted);

        var earlierId = Guid.NewGuid();
        var result = service.Execute(new BacklogOperation(productId, Guid.NewGuid(), 2, "local-owner",
            new CreateSprint(earlierId, "前一期", new DateOnly(2026, 12, startDay))));

        Assert.Equal(shouldAccept, result.Accepted);
        var saved = _db.Reopen().CreateBacklogService().GetBacklog(productId);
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

    [Theory]
    [InlineData(0, false)]
    [InlineData(160, true)]
    [InlineData(161, false)]
    public void Should_require_a_nonempty_sprint_name_of_at_most_160_characters(int length, bool shouldAccept)
    {
        var productId = GivenRegisteredProduct("名稱邊界");
        var service = _db.CreateBacklogService();
        var name = new string('期', length);

        var result = service.Execute(new BacklogOperation(productId, Guid.NewGuid(), 0, "local-owner",
            new CreateSprint(Guid.NewGuid(), name, new DateOnly(2026, 12, 28))));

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

    [Fact]
    public void Should_reject_reusing_a_sprint_id_even_for_a_disjoint_period()
    {
        var productId = GivenRegisteredProduct("期間識別");
        var service = _db.CreateBacklogService();
        var sprintId = Guid.NewGuid();
        var firstStart = new DateOnly(2026, 12, 28);
        Assert.True(service.Execute(new BacklogOperation(productId, Guid.NewGuid(), 0, "local-owner",
            new CreateSprint(sprintId, "原期間", firstStart))).Accepted);

        var duplicate = service.Execute(new BacklogOperation(productId, Guid.NewGuid(), 1, "local-owner",
            new CreateSprint(sprintId, "下一期", new DateOnly(2027, 1, 11))));

        Assert.False(duplicate.Accepted);
        Assert.Equal(409, duplicate.Status);
        var saved = _db.Reopen().CreateBacklogService().GetBacklog(productId);
        Assert.Equal(1, saved.CalendarRevision);
        Assert.Equal(new Sprint(sprintId, "原期間", firstStart, new DateOnly(2027, 1, 10)),
            Assert.Single(saved.Sprints));
    }

    [Fact]
    public void Should_reject_sprint_exceeding_dateonly_max_value_and_invalid_cadence()
    {
        var calendar = SprintCalendar.Create(Guid.NewGuid());

        var badWeeks = Record.Exception(() =>
            calendar.Apply(0, new ConfigureSprints(5, 1)));
        var badWeekday = Record.Exception(() =>
            calendar.Apply(0, new ConfigureSprints(2, 0)));

        // 9999-12-27 is a Monday; adding 13 days for 2 weeks would exceed 9999-12-31 (DateOnly.MaxValue).
        var maxBoundaryStart = new DateOnly(9999, 12, 27);
        Assert.Equal(1, PlanningOracles.IsoWeekday(maxBoundaryStart));
        var overflow = Record.Exception(() =>
            calendar.Apply(0, new CreateSprint(Guid.NewGuid(), "年份溢位", maxBoundaryStart)));

        Assert.IsType<ArgumentException>(badWeeks);
        Assert.IsType<ArgumentException>(badWeekday);
        Assert.IsType<ArgumentException>(overflow);
    }

    [Fact]
    public void Should_preserve_task_year_boundary_sprint_when_omitted_and_reject_cross_product_sprint_in_sqlite()
    {
        var productA = GivenRegisteredProduct("產品 A");
        var productB = GivenRegisteredProduct("產品 B");
        var service = _db.CreateBacklogService();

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

        // Edit description with SetSprint: false -> keeps sprintA.
        var editDescriptionOnly = service.Execute(new BacklogOperation(productA, Guid.NewGuid(), 5, "local-owner",
            new EditBacklogItem(task, "T", "保留排期", null, "", "", null, SetSprint: false)));
        Assert.True(editDescriptionOnly.Accepted);

        var afterEdit = _db.Reopen().CreateBacklogService().GetBacklog(productA);
        Assert.Equal(sprintA, afterEdit.Items.Single(i => i.Id == task).SprintId?.Value);
        Assert.Null(afterEdit.Items.Single(i => i.Id == story).SprintId);

        // Cross-product sprint assignment -> 404.
        var crossSprint = service.Execute(new BacklogOperation(productA, Guid.NewGuid(), 6, "local-owner",
            new EditBacklogItem(task, "T", "跨產品", null, "", "", sprintB, SetSprint: true)));
        Assert.False(crossSprint.Accepted);
        Assert.Equal(404, crossSprint.Status);
        Assert.Equal(6, crossSprint.Revision);
        var rejected = service.GetBacklog(productA);
        Assert.Equal(1, rejected.CalendarRevision);
        var unchanged = rejected.Items.Single(i => i.Id == task);
        Assert.Equal(sprintA, unchanged.SprintId?.Value);
        Assert.Equal("保留排期", unchanged.Description);

        // Explicit SetSprint: true, SprintId: null -> clears sprintA.
        var clearSprint = service.Execute(new BacklogOperation(productA, Guid.NewGuid(), 6, "local-owner",
            new EditBacklogItem(task, "T", "移出排期", null, "", "", null, SetSprint: true)));
        Assert.True(clearSprint.Accepted);

        var cleared = _db.Reopen().CreateBacklogService().GetBacklog(productA);
        Assert.Equal(1, cleared.CalendarRevision);
        Assert.Equal(7, cleared.Revision);
        Assert.Null(cleared.Items.Single(i => i.Id == task).SprintId);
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
