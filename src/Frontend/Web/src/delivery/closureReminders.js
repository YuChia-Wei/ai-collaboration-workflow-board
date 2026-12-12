const full = row => row.included && row.coverage === "full";

export function awaitingCheck(attempt, observation) {
  return Boolean(attempt && (!observation || attempt.occurred_at > observation.occurred_at));
}

// A later attempt anywhere in this environment invalidates its last check,
// even when the current view hides that attempt (another item or delivery).
function verifiedVersions(model) {
  const verified = new Map();
  for (const row of model.observations) {
    const last = verified.get(row.environment_id);
    if (!last || row.occurred_at > last.occurred_at) verified.set(row.environment_id, row);
  }
  for (const attempt of model.attempts) {
    if (awaitingCheck(attempt, verified.get(attempt.environment_id))) verified.delete(attempt.environment_id);
  }
  return verified;
}

// The delivered and deployed lanes can be satisfied by unrelated evidence.
// Only a matching handoff and installation can prompt a review of an open item.
export function closureReminders(model, items, handoffs = model.handoffs, attempts = model.attempts) {
  const verified = verifiedVersions(model);
  const open = new Map(items.filter(i => i.status === "open" && model.applicability[i.id] !== false).map(i => [i.id, i]));
  const recorded = new Map(handoffs.filter(h => h.status === "recorded").map(h => [h.handoff_id, h]));
  const reminders = new Map();
  for (const attempt of attempts) {
    if (attempt.effect !== "install" || attempt.result !== "succeeded") continue;
    const handoff = recorded.get(attempt.handoff_id);
    const check = verified.get(attempt.environment_id);
    if (!handoff || !check || attempt.artifact !== check.artifact || handoff.artifact !== attempt.artifact) continue;
    for (const row of attempt.scope) {
      const item = open.get(row.item_id);
      if (!item || !full(row) || !handoff.scope.some(s => s.item_id === item.id && full(s))) continue;
      if (!reminders.has(item.id)) reminders.set(item.id, { item, checks: new Map() });
      reminders.get(item.id).checks.set(check.environment_id, check);
    }
  }
  return reminders;
}
