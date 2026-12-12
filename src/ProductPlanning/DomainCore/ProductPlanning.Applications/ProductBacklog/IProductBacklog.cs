using System.Collections.Immutable;
using ProductBacklog.Domains;

namespace ProductBacklog.Applications;

public sealed record BacklogOperation(Guid ProductId, Guid OperationId, int ExpectedRevision, string Actor, PlanningChange Change)
{
    public Guid? RequestedSprint => Change switch
    {
        CreateBacklogItem c => c.SprintId,
        CreateStoryWithParents story => story.SprintId,
        EditBacklogItem { SetSprint: true } e => e.SprintId,
        _ => null
    };
}
public sealed record BacklogReceipt(Guid ProductId, Guid OperationId, bool Accepted, int Revision, int Status, string? Error);

// One screen reads both aggregates. Each command carries only its owner's revision.
public sealed record BacklogView(int Revision, IImmutableList<Item> Items, IImmutableDictionary<string, ItemFlow> Flows,
    int CalendarRevision, SprintSettings SprintSettings, IImmutableList<Sprint> Sprints);

public interface IProductBacklog : ProductPlanning.Applications.IPlanningRepository
{
    BacklogView Get(Guid productId);
    BacklogReceipt? FindReceipt(Guid productId, Guid operationId);
    BacklogReceipt Execute(BacklogOperation operation, DateTimeOffset at);
}
