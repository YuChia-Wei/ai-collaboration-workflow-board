namespace Delivery.Domains;

public static class DeliveryProjection
{
    public static DeliveryMilestones Milestones(ProductDelivery delivery, string? recipient, string? environmentId)
    {
        environmentId ??= delivery.Policy.PrimaryEnvironmentId;
        var delivered = delivery.Handoffs.Where(h => h.Status == "recorded" &&
            (string.IsNullOrEmpty(recipient) || h.Recipient == recipient)).SelectMany(h => h.Scope)
            .Where(s => s.Included && s.Coverage == "full").Select(s => s.ItemId).Distinct().ToArray();
        var observed = delivery.Observations.Where(o => o.EnvironmentId == environmentId)
            .MaxBy(o => o.OccurredAt, StringComparer.Ordinal);
        var attempts = delivery.Attempts.Where(a => a.EnvironmentId == environmentId).ToArray();
        var pending = attempts.Any(a => observed is null || string.CompareOrdinal(a.OccurredAt, observed.OccurredAt) > 0);
        var installed = attempts.Where(a => !pending && observed is not null && a.Effect == "install" && a.Result == "succeeded" &&
                a.Artifact == observed.Artifact && string.CompareOrdinal(a.OccurredAt, observed.OccurredAt) <= 0)
            .SelectMany(a => a.Scope).Where(s => s.Included && s.Coverage == "full" && delivery.Applicability.GetValueOrDefault(s.ItemId, true))
            .Select(s => s.ItemId).Distinct().ToArray();
        return new(delivered, installed, observed, pending);
    }

    public static ItemDelivery ForItem(ProductDelivery delivery, Guid itemId, IReadOnlyDictionary<Guid, ProductItem> items,
        string? recipient, string? environmentId)
    {
        if (!items.ContainsKey(itemId)) throw new KeyNotFoundException("delivery_item_not_found");
        var family = new HashSet<Guid> { itemId };
        var children = items.Values.Where(i => i.ParentId.HasValue).ToLookup(i => i.ParentId!.Value, i => i.Id);
        var remaining = new Stack<Guid>();
        remaining.Push(itemId);
        while (remaining.TryPop(out var parent))
            foreach (var child in children[parent])
                if (family.Add(child)) remaining.Push(child);

        var handoffs = delivery.Handoffs.Where(h => (string.IsNullOrEmpty(recipient) || h.Recipient == recipient)
            && h.Scope.Any(s => family.Contains(s.ItemId))).OrderByDescending(h => h.OccurredAt, StringComparer.Ordinal).ToArray();
        var confirmed = handoffs.Where(h => h.Status == "recorded").SelectMany(h => h.Scope).Where(s => s.Included).ToArray();
        var delivered = confirmed.Any(s => s.ItemId == itemId && s.Coverage == "full");
        var partial = confirmed.Any(s => family.Contains(s.ItemId) && (s.ItemId != itemId || s.Coverage == "partial"));

        environmentId ??= delivery.Policy.PrimaryEnvironmentId;
        var attempts = delivery.Attempts.Where(a => a.EnvironmentId == environmentId)
            .OrderByDescending(a => a.OccurredAt, StringComparer.Ordinal).ToArray();
        var observations = delivery.Observations.Where(o => o.EnvironmentId == environmentId)
            .OrderByDescending(o => o.OccurredAt, StringComparer.Ordinal).ToArray();
        var observation = observations.FirstOrDefault();
        var pending = attempts.Length > 0 && (observation is null || string.CompareOrdinal(attempts[0].OccurredAt, observation.OccurredAt) > 0);
        var deployable = delivery.Applicability.GetValueOrDefault(itemId, true);
        var installed = attempts.Where(a => deployable && !pending && observation is not null &&
                a.Effect == "install" && a.Artifact == observation.Artifact && a.Result == "succeeded" &&
                string.CompareOrdinal(a.OccurredAt, observation.OccurredAt) <= 0)
            .SelectMany(a => a.Scope).Where(s => s.Included && s.ItemId == itemId).ToArray();
        return new ItemDelivery(delivered, partial, deployable, installed.Any(s => s.Coverage == "full"),
            installed.Any(s => s.Coverage == "partial"), pending, observation, handoffs,
            attempts.Where(a => a.Scope.Any(s => family.Contains(s.ItemId))).ToArray(), observations);
    }
}

public sealed record DeliveryMilestones(IReadOnlyList<Guid> Delivered, IReadOnlyList<Guid> Deployed,
    EnvironmentObservation? LastObservation, bool AwaitingObservation);
