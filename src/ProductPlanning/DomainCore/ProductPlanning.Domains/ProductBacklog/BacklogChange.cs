using System.Collections.Immutable;
using System.Text.Json.Serialization;

namespace ProductBacklog.Domains;

public abstract record PlanningChange;
public abstract record BacklogChange : PlanningChange;
public abstract record CalendarChange : PlanningChange;

public sealed record CreateBacklogItem(
    Guid ItemId, string Kind, string Title, string Description = "", Guid? ParentId = null,
    Guid? RelatedStoryId = null, string ExpectedBehavior = "", string ActualBehavior = "", Guid? SprintId = null) : BacklogChange;

public sealed record CreateStoryWithParents(
    Guid ItemId, string Title, Guid FeatureId, string FeatureTitle, Guid EpicId,
    string? EpicTitle = null, string Description = "", Guid? SprintId = null) : BacklogChange;

public sealed record EditBacklogItem(
    Guid ItemId, string Title, string Description, Guid? RelatedStoryId,
    string ExpectedBehavior, string ActualBehavior, Guid? SprintId, bool SetSprint,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] string? Status = null) : BacklogChange;

public sealed record MoveBacklogItem(Guid ItemId, Guid? BeforeId) : BacklogChange;

public sealed record ConfigureSprints(int DurationWeeks, int StartWeekday) : CalendarChange;
public sealed record FollowingSprint(Guid SprintId, string Name);

// Omitted options must leave the serialized intent of an existing operation unchanged.
public sealed record CreateSprint(
    Guid SprintId, string Name, DateOnly StartDate,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] int? DurationWeeks = null,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] int? StartWeekday = null,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingDefault)] bool SaveAsDefault = false,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] IImmutableList<FollowingSprint>? Following = null) : CalendarChange;

public sealed record RescheduleSprint(
    Guid SprintId, DateOnly StartDate, int DurationWeeks, int StartWeekday, bool IncludeFollowing) : CalendarChange;

public sealed record ConfigureFlow(string Kind, ItemFlow Flow) : BacklogChange;
public sealed record TransitionBacklogItem(
    Guid ItemId, string ToState, string Reason = "", string? Resolution = null, Guid? OriginalId = null) : BacklogChange;
