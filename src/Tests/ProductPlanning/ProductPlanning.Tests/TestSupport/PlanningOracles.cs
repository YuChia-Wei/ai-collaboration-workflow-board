namespace ProductPlanning.Tests.TestSupport;

/// <summary>
/// Independent expected-value oracles derived directly from .dev/specs/ contracts without calling production logic.
/// </summary>
internal static class PlanningOracles
{
    public static readonly string[] AllItemKinds = ["Epic", "Feature", "User Story", "Task", "Bug"];

    public static string? ExpectedParentKind(string childKind) => childKind switch
    {
        "Epic" => null,
        "Feature" => "Epic",
        "User Story" => "Feature",
        "Task" => "User Story",
        "Bug" => null,
        _ => throw new ArgumentOutOfRangeException(nameof(childKind), childKind, "Unknown kind.")
    };

    public static bool IsAllowedParent(string childKind, string? parentKind) =>
        ExpectedParentKind(childKind) == parentKind;

    /// <summary>
    /// Inclusive calendar range oracle: EndDate = StartDate + (7 * DurationWeeks - 1) days.
    /// </summary>
    public static DateOnly ComputeInclusiveSprintEndDate(DateOnly startDate, int durationWeeks) =>
        startDate.AddDays(checked(7 * durationWeeks - 1));

    /// <summary>
    /// Spec ISO weekday mapping: Monday=1 through Sunday=7.
    /// </summary>
    public static int IsoWeekday(DateOnly date) => date.DayOfWeek switch
    {
        DayOfWeek.Monday => 1,
        DayOfWeek.Tuesday => 2,
        DayOfWeek.Wednesday => 3,
        DayOfWeek.Thursday => 4,
        DayOfWeek.Friday => 5,
        DayOfWeek.Saturday => 6,
        DayOfWeek.Sunday => 7,
        _ => throw new ArgumentOutOfRangeException(nameof(date))
    };

    public static bool SprintsOverlap(DateOnly startA, DateOnly endA, DateOnly startB, DateOnly endB) =>
        startA <= endB && startB <= endA;

    public static (string Initial, string[] OpenStates, string[] ClosedStates, (string From, string To, string Mode)[] Transitions)
        ExpectedDefaultFlow(string kind) => kind switch
        {
            "Epic" or "Task" => (
                "new",
                ["new", "active"],
                ["done"],
                [
                    ("new", "active", "normal"),
                ("active", "done", "normal"),
                ("done", "active", "normal")
                ]),
            "Feature" => (
                "new",
                ["new", "active", "validating"],
                ["done"],
                [
                    ("new", "active", "normal"),
                ("active", "validating", "normal"),
                ("validating", "done", "normal"),
                ("validating", "active", "normal"),
                ("done", "active", "normal")
                ]),
            "User Story" => (
                "new",
                ["new", "active", "testing"],
                ["done"],
                [
                    ("new", "active", "normal"),
                ("active", "testing", "normal"),
                ("testing", "done", "normal"),
                ("testing", "active", "normal"),
                ("done", "active", "normal")
                ]),
            "Bug" => (
                "new",
                ["new", "triaged", "active", "retesting"],
                ["done"],
                [
                    ("new", "triaged", "normal"),
                ("triaged", "active", "normal"),
                ("active", "retesting", "normal"),
                ("retesting", "done", "normal"),
                ("retesting", "active", "normal"),
                ("done", "active", "normal"),
                ("triaged", "done", "bug_resolution")
                ]),
            _ => throw new ArgumentOutOfRangeException(nameof(kind), kind, "Unknown kind.")
        };
}
