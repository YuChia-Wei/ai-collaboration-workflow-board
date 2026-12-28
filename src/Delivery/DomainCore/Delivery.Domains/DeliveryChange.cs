using System.Text.Json.Serialization;

namespace Delivery.Domains;

public abstract record DeliveryChange;
public sealed record SetEnvironment(string EnvironmentId, string Name, string Purpose, bool Retired) : DeliveryChange;
public sealed record SetPolicy(string? PrimaryEnvironmentId, string Recipient, string EvidenceKind) : DeliveryChange;
public sealed record SetApplicability(Guid ItemId, bool Deployable) : DeliveryChange;
public sealed record SelectOutcome(Guid ItemId, string Outcome, bool Included, string Coverage = "partial");
public sealed record DraftHandoff(string HandoffId, string Artifact, string Recipient, IReadOnlyList<SelectOutcome> Scope) : DeliveryChange;
public sealed record RecordHandoff(string HandoffId, string Artifact, string Recipient, string EvidenceKind, string Evidence, string OccurredAt) : DeliveryChange;
public sealed record RecordAttempt(string AttemptId, string EnvironmentId, string Artifact, string Mode, string? PreviousId,
    string Result, string Evidence, string OccurredAt, IReadOnlyList<SelectOutcome> Scope,
    // Keep the operation digest stable for attempts recorded before handoff links.
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] string? HandoffId = null) : DeliveryChange;
public sealed record ObserveEnvironment(string ObservationId, string EnvironmentId, string Artifact, string Evidence, string OccurredAt) : DeliveryChange;

public sealed class DeliveryConflict : Exception
{
    public DeliveryConflict(string message) : base(message) { }
}
