using System.Collections.Immutable;

namespace Delivery.Domains;

public sealed record ProductItem(Guid Id, string Title, string SourceVersion, Guid? ParentId);
public sealed record DeliveryPolicy(string? PrimaryEnvironmentId, string Recipient, string EvidenceKind);
public sealed record DeliveryEnvironment(string EnvironmentId, string Name, string Purpose, bool Retired);
public sealed record ScopeOutcome(Guid ItemId, string Title, string SourceVersion, string Outcome, bool Included, string Coverage);
public sealed record Handoff(string HandoffId, string Status, string Artifact, string Recipient,
    IImmutableList<ScopeOutcome> Scope, DateTimeOffset CreatedAt, DeliveryPolicy DraftPolicy,
    string? DraftArtifact = null, string? DraftRecipient = null, DeliveryPolicy? Policy = null,
    string? EvidenceKind = null, string? Evidence = null, string? OccurredAt = null, DateTimeOffset? RecordedAt = null);
public sealed record DeploymentAttempt(string AttemptId, string EnvironmentId, string EnvironmentName, string Artifact,
    string Mode, string Effect, string? PreviousId, string Result, string Evidence, string OccurredAt,
    DateTimeOffset RecordedAt, IImmutableList<ScopeOutcome> Scope, string? HandoffId = null);
public sealed record EnvironmentObservation(string ObservationId, string EnvironmentId, string EnvironmentName,
    string Artifact, string Evidence, string OccurredAt, DateTimeOffset RecordedAt);
public sealed record ItemDelivery(bool Delivered, bool Partial, bool Deployable, bool Deployed, bool PartialDeployment, bool AwaitingObservation,
    EnvironmentObservation? LastObservation, IReadOnlyList<Handoff> Handoffs,
    IReadOnlyList<DeploymentAttempt> Attempts, IReadOnlyList<EnvironmentObservation> Observations);
