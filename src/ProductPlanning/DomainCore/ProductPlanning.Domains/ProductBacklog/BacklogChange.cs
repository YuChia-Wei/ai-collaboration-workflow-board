using System.Text.Json.Serialization;

namespace ProductBacklog.Domains;

public abstract record BacklogChange;

public sealed record CreateBacklogItem(
    Guid ItemId, string Kind, string Title, string Description = "", Guid? ParentId = null,
    Guid? RelatedStoryId = null, string ExpectedBehavior = "", string ActualBehavior = "", Guid? SprintId = null) : BacklogChange;

public sealed record EditBacklogItem(
    Guid ItemId, string Title, string Description, Guid? RelatedStoryId,
    string ExpectedBehavior, string ActualBehavior, Guid? SprintId, bool SetSprint,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] string? Status = null) : BacklogChange;

public sealed record MoveBacklogItem(Guid ItemId, Guid? BeforeId) : BacklogChange;

public sealed record ConfigureSprints(int DurationWeeks, int StartWeekday) : BacklogChange;
public sealed record CreateSprint(Guid SprintId, string Name, DateOnly StartDate) : BacklogChange;

public sealed record ConfigureFlow(string Kind, ItemFlow Flow) : BacklogChange;
public sealed record TransitionBacklogItem(
    Guid ItemId, string ToState, string Reason = "", string? Resolution = null, Guid? OriginalId = null) : BacklogChange;
