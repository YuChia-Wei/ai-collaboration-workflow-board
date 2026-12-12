using System.Collections.Immutable;
using ArchPrecept.Contracts.Domain;

namespace ProductBacklog.Domains;

public sealed record Item(
    Guid Id, string Kind, string Title, string Description, Guid? ParentId,
    Guid? RelatedStoryId, string ExpectedBehavior, string ActualBehavior, SprintId? SprintId,
    string StateId, string Status, string SourceVersion, DateTimeOffset UpdatedAt,
    IImmutableList<StateChange> History) : IDomainEntity<Guid>;

public sealed record StateChange(
    int Revision, DateTimeOffset At, string Actor, FlowState? From, FlowState To,
    string Reason, string? Resolution, Guid? OriginalId);
