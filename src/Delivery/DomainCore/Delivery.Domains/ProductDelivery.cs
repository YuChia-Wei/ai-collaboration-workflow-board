using System.Collections.Immutable;
using System.Globalization;
using System.Text.RegularExpressions;

namespace Delivery.Domains;

public sealed record ProductDelivery
{
    public int Revision { get; init; }
    public DeliveryPolicy Policy { get; init; } = new(null, "", "交付紀錄");
    public IImmutableList<DeliveryEnvironment> Environments { get; init; } = ImmutableList<DeliveryEnvironment>.Empty;
    public IImmutableList<Handoff> Handoffs { get; init; } = ImmutableList<Handoff>.Empty;
    public IImmutableList<DeploymentAttempt> Attempts { get; init; } = ImmutableList<DeploymentAttempt>.Empty;
    public IImmutableList<EnvironmentObservation> Observations { get; init; } = ImmutableList<EnvironmentObservation>.Empty;
    public IImmutableDictionary<Guid, bool> Applicability { get; init; } = ImmutableDictionary<Guid, bool>.Empty;

    public ProductDelivery Apply(int expectedRevision, DeliveryChange change, IReadOnlyDictionary<Guid, ProductItem> items, DateTimeOffset now)
    {
        if (expectedRevision != Revision) throw new DeliveryConflict("revision_conflict");
        var next = change switch
        {
            SetEnvironment environment => ChangeEnvironment(environment),
            SetPolicy policy => ChangePolicy(policy),
            SetApplicability rule => items.ContainsKey(rule.ItemId)
                ? this with { Applicability = Applicability.SetItem(rule.ItemId, rule.Deployable) }
                : throw new KeyNotFoundException("delivery_item_not_found"),
            DraftHandoff draft => Draft(draft, items, now),
            RecordHandoff record => Confirm(record, now),
            RecordAttempt attempt => Attempt(attempt, items, now),
            ObserveEnvironment observation => Observe(observation, now),
            _ => throw new ArgumentException("unsupported_delivery_command")
        };
        return next with { Revision = checked(Revision + 1) };
    }

    private ProductDelivery ChangeEnvironment(SetEnvironment command)
    {
        RequireId(command.EnvironmentId);
        RequireText(command.Name, 160);
        RequireText(command.Purpose, 300, allowEmpty: true);
        if (command.Retired && Policy.PrimaryEnvironmentId == command.EnvironmentId)
            throw new DeliveryConflict("primary_environment_in_use");
        var entry = new DeliveryEnvironment(command.EnvironmentId, command.Name, command.Purpose, command.Retired);
        var previous = Environments.FirstOrDefault(e => e.EnvironmentId == command.EnvironmentId);
        return this with { Environments = previous is null ? Environments.Add(entry) : Environments.Replace(previous, entry) };
    }

    private ProductDelivery ChangePolicy(SetPolicy command)
    {
        RequireText(command.Recipient, 160, allowEmpty: true);
        RequireText(command.EvidenceKind, 160);
        if (command.PrimaryEnvironmentId is not null && Environment(command.PrimaryEnvironmentId).Retired)
            throw new DeliveryConflict("environment_retired");
        return this with { Policy = new(command.PrimaryEnvironmentId, command.Recipient, command.EvidenceKind) };
    }

    private ProductDelivery Draft(DraftHandoff command, IReadOnlyDictionary<Guid, ProductItem> items, DateTimeOffset now)
    {
        RequireId(command.HandoffId);
        if (command.Artifact != "") RequireArtifact(command.Artifact);
        RequireText(command.Recipient, 160, allowEmpty: true);
        if (Handoffs.Any(h => h.HandoffId == command.HandoffId)) throw new DeliveryConflict("handoff_exists");
        var draft = new Handoff(command.HandoffId, "draft", command.Artifact, command.Recipient,
            Snapshot(command.Scope, items), now, Policy);
        return this with { Handoffs = Handoffs.Add(draft) };
    }

    private ProductDelivery Confirm(RecordHandoff command, DateTimeOffset now)
    {
        RequireId(command.HandoffId);
        RequireArtifact(command.Artifact);
        RequireText(command.Recipient, 160);
        RequireText(command.EvidenceKind, 160);
        RequireEvidence(command.Evidence, command.OccurredAt);
        var draft = FindHandoff(command.HandoffId);
        if (draft.Status != "draft") throw new DeliveryConflict("handoff_already_recorded");
        if (draft.Artifact != command.Artifact && Attempts.Any(a => a.HandoffId == draft.HandoffId))
            throw new DeliveryConflict("handoff_artifact_mismatch");
        if ((Policy.Recipient != "" && Policy.Recipient != command.Recipient) || Policy.EvidenceKind != command.EvidenceKind)
            throw new DeliveryConflict("delivery_policy_mismatch");
        var recorded = draft with { Status = "recorded", DraftArtifact = draft.Artifact, DraftRecipient = draft.Recipient,
            Artifact = command.Artifact, Recipient = command.Recipient, Policy = Policy, EvidenceKind = command.EvidenceKind,
            Evidence = command.Evidence, OccurredAt = command.OccurredAt, RecordedAt = now };
        return this with { Handoffs = Handoffs.Replace(draft, recorded) };
    }

    private ProductDelivery Attempt(RecordAttempt command, IReadOnlyDictionary<Guid, ProductItem> items, DateTimeOffset now)
    {
        RequireId(command.AttemptId);
        RequireArtifact(command.Artifact);
        RequireEvidence(command.Evidence, command.OccurredAt);
        var environment = Environment(command.EnvironmentId);
        if (environment.Retired) throw new DeliveryConflict("environment_retired");
        if (Attempts.Any(a => a.AttemptId == command.AttemptId)) throw new DeliveryConflict("deployment_attempt_exists");
        if (command.Result is not ("succeeded" or "failed")) throw new ArgumentException("invalid_deployment_result");
        var (effect, handoffId) = AttemptOrigin(command);
        var scope = Snapshot(command.Scope, items);
        if (handoffId is not null) CheckHandoff(handoffId, command.Artifact, scope);
        if (scope.Any(i => i.Included && !Applicability.GetValueOrDefault(i.ItemId, true)))
            throw new ArgumentException("deployment_not_applicable");
        var attempt = new DeploymentAttempt(command.AttemptId, environment.EnvironmentId, environment.Name, command.Artifact,
            command.Mode, effect, command.PreviousId, command.Result, command.Evidence, command.OccurredAt, now, scope, handoffId);
        return this with { Attempts = Attempts.Add(attempt) };
    }

    private Handoff FindHandoff(string id) =>
        Handoffs.FirstOrDefault(h => h.HandoffId == id) ?? throw new KeyNotFoundException("handoff_not_found");

    private void CheckHandoff(string id, string artifact, IEnumerable<ScopeOutcome> scope)
    {
        RequireId(id);
        var handoff = FindHandoff(id);
        if (handoff.Artifact != artifact) throw new DeliveryConflict("handoff_artifact_mismatch");
        foreach (var item in scope.Where(s => s.Included))
        {
            var selected = handoff.Scope.FirstOrDefault(s => s.Included && s.ItemId == item.ItemId);
            if (selected is null || (selected.Coverage == "partial" &&
                (item.Coverage != "partial" || item.Outcome != selected.Outcome)))
                throw new ArgumentException("invalid_handoff_scope");
        }
    }

    private (string Effect, string? HandoffId) AttemptOrigin(RecordAttempt command)
    {
        if (command.Mode == "deploy")
            return command.PreviousId is null ? ("install", command.HandoffId) : throw new ArgumentException("unexpected_previous_attempt");
        if (command.Mode is not ("retry" or "rollback")) throw new ArgumentException("invalid_deployment_mode");
        if (command.HandoffId is not null) throw new ArgumentException("unexpected_handoff");
        var previous = Attempts.FirstOrDefault(a => a.AttemptId == command.PreviousId);
        if (previous is null || previous.EnvironmentId != command.EnvironmentId ||
            string.CompareOrdinal(previous.OccurredAt, command.OccurredAt) > 0)
            throw new ArgumentException("invalid_previous_attempt");
        if (command.Mode == "retry")
            return previous.Result == "failed" && previous.Artifact == command.Artifact
                ? (previous.Effect, previous.HandoffId) : throw new ArgumentException("invalid_retry");
        // A rollback identifies the affected installation, not the handoff that supplied the restored artifact.
        return previous.Result == "succeeded" && previous.Artifact != command.Artifact
            ? ("restore", null) : throw new ArgumentException("invalid_rollback");
    }

    private ProductDelivery Observe(ObserveEnvironment command, DateTimeOffset now)
    {
        RequireId(command.ObservationId);
        RequireArtifact(command.Artifact);
        RequireEvidence(command.Evidence, command.OccurredAt);
        var environment = Environment(command.EnvironmentId);
        if (Observations.Any(o => o.ObservationId == command.ObservationId)) throw new DeliveryConflict("observation_exists");
        if (Observations.Any(o => o.EnvironmentId == command.EnvironmentId && o.OccurredAt == command.OccurredAt && o.Artifact != command.Artifact))
            throw new DeliveryConflict("conflicting_environment_observation");
        var observation = new EnvironmentObservation(command.ObservationId, environment.EnvironmentId, environment.Name,
            command.Artifact, command.Evidence, command.OccurredAt, now);
        return this with { Observations = Observations.Add(observation) };
    }

    private DeliveryEnvironment Environment(string id)
    {
        RequireId(id);
        return Environments.FirstOrDefault(e => e.EnvironmentId == id) ?? throw new KeyNotFoundException("environment_not_found");
    }

    private static IImmutableList<ScopeOutcome> Snapshot(IReadOnlyList<SelectOutcome> rows, IReadOnlyDictionary<Guid, ProductItem> items)
    {
        if (rows is null || rows.Count is < 1 or > 30 || rows.Any(r => r is null) || !rows.Any(r => r.Included))
            throw new ArgumentException("invalid_delivery_scope");
        var result = ImmutableList.CreateBuilder<ScopeOutcome>();
        var selected = new HashSet<Guid>();
        foreach (var row in rows)
        {
            if (!selected.Add(row.ItemId) || row.Coverage is not ("partial" or "full"))
                throw new ArgumentException("invalid_delivery_scope");
            RequireText(row.Outcome, 1000);
            if (!items.TryGetValue(row.ItemId, out var item)) throw new KeyNotFoundException("delivery_item_not_found");
            result.Add(new(item.Id, item.Title, item.SourceVersion, row.Outcome, row.Included, row.Coverage));
        }
        return result.ToImmutable();
    }

    private static void RequireId(string id)
    {
        if (id is null || !Regex.IsMatch(id, @"\A[A-Za-z0-9][A-Za-z0-9._-]{0,159}\z", RegexOptions.CultureInvariant)
            || id is "__proto__" or "prototype" or "constructor") throw new ArgumentException("invalid_delivery_id");
    }

    private static void RequireArtifact(string artifact)
    {
        RequireText(artifact, 300);
        if (artifact != artifact.Trim() || Regex.IsMatch(artifact, @"(?:^|[:/@#])(?:latest|head|main|master)$",
            RegexOptions.IgnoreCase | RegexOptions.CultureInvariant))
            throw new ArgumentException("exact_artifact_required");
    }

    private static void RequireEvidence(string evidence, string occurredAt)
    {
        RequireText(evidence, 2000);
        if (!DateTimeOffset.TryParseExact(occurredAt, "yyyy-MM-dd'T'HH:mm:ss.fff'Z'", CultureInfo.InvariantCulture,
            DateTimeStyles.AssumeUniversal | DateTimeStyles.AdjustToUniversal, out _))
            throw new ArgumentException("invalid_occurrence_time");
    }

    private static void RequireText(string text, int limit, bool allowEmpty = false)
    {
        if (text is null || text.Length > limit || (!allowEmpty && string.IsNullOrWhiteSpace(text)))
            throw new ArgumentException("invalid_delivery_text");
    }
}
