using System.Collections.Immutable;
using ProductBacklog.Domains;
using Xunit;

namespace ProductPlanning.Tests.ProductBacklog;

public sealed class SprintCalendarTests
{
    [Fact]
    public void The_first_sprint_can_start_earlier_without_moving_the_next_sprint_or_changing_defaults()
    {
        var calendar = GivenTwoConsecutiveFortnights();

        var revised = WhenMovingOnlyTheFirstSprintToNewYearsWeek(calendar);

        ThenTheFirstSprintSpansTheNewYear(revised);
        ThenTheSecondSprintAndProductDefaultsStayInPlace(calendar, revised);
    }

    private static SprintCalendar GivenTwoConsecutiveFortnights() =>
        SprintCalendar.Restore(Guid.NewGuid(), 1, new SprintSettings(2, 1), ImmutableList.Create(
            new Sprint(Guid.NewGuid(), "預約", new DateOnly(2027, 1, 4), new DateOnly(2027, 1, 17)),
            new Sprint(Guid.NewGuid(), "報到", new DateOnly(2027, 1, 18), new DateOnly(2027, 1, 31))));

    private static SprintCalendar WhenMovingOnlyTheFirstSprintToNewYearsWeek(SprintCalendar calendar) =>
        calendar.Apply(1, new RescheduleSprint(calendar.Sprints[0].Id, new DateOnly(2026, 12, 30),
            DurationWeeks: 1, StartWeekday: 3, IncludeFollowing: false));

    private static void ThenTheFirstSprintSpansTheNewYear(SprintCalendar revised)
    {
        Assert.Equal(2, revised.Revision);
        Assert.Equal(new DateOnly(2026, 12, 30), revised.Sprints[0].StartDate);
        Assert.Equal(new DateOnly(2027, 1, 5), revised.Sprints[0].EndDate);
    }

    private static void ThenTheSecondSprintAndProductDefaultsStayInPlace(SprintCalendar before, SprintCalendar revised)
    {
        Assert.Equal(2, revised.Sprints.Count);
        Assert.Equal(before.Sprints[0].Id, revised.Sprints[0].Id);
        Assert.Equal(before.Sprints[0].Name, revised.Sprints[0].Name);
        Assert.Equal(before.Sprints[1], revised.Sprints[1]);
        Assert.Equal(before.SprintSettings, revised.SprintSettings);
    }
}
