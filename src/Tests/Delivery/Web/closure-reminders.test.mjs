import assert from "node:assert/strict";
import test from "node:test";
import { closureReminders } from "../../../Frontend/Web/src/delivery/closureReminders.js";

const item = { id: "story", status: "open", stateId: "custom-review" };
const whole = { item_id: item.id, included: true, coverage: "full" };
const handoff = { handoff_id: "A", artifact: "v3", scope: [whole], status: "recorded" };
const attempt = {
  handoff_id: "A", environment_id: "qa", scope: [whole], artifact: "v3", effect: "install",
  result: "succeeded", occurred_at: "2026-12-01T01:00:00.000Z"
};
const check = { environment_id: "qa", artifact: "v3", occurred_at: "2026-12-01T02:00:00.000Z" };
const model = { handoffs: [handoff], attempts: [attempt], observations: [check], applicability: {} };

test("Only directly included whole open items shared by an installation and its recorded handoff qualify", () => {
  const { facts, items } = givenMixedDeliveryScope();

  const reminders = whenCheckingForClosure(facts, items);

  thenOnlyTheStoryIsListed(reminders);
  for (const incomplete of givenAnExclusionOrPartialOutcome()) {
    const partialHandoff = givenHandoff({ scope: [incomplete] });
    const partialInstallation = givenInstallation({ scope: [incomplete] });

    const afterHandoff = whenCheckingForClosure(partialHandoff);
    const afterInstallation = whenCheckingForClosure(partialInstallation);

    thenNoReminder(afterHandoff);
    thenNoReminder(afterInstallation);
  }
});

test("Confirmation can follow deployment, but matching versions alone never connect a delivery", () => {
  const draft = givenHandoff({ status: "draft" });
  const confirmed = givenHandoff({ status: "recorded" });

  const before = whenCheckingForClosure(draft);
  const after = whenCheckingForClosure(confirmed);

  thenNoReminder(before);
  thenOnlyTheStoryIsListed(after);
  for (const delivery of givenUnrelatedOrUnsuccessfulInstallations()) {
    const reminders = whenCheckingForClosure(delivery);
    thenNoReminder(reminders);
  }
});

test("A newer environment attempt outside the visible scope invalidates the check until reconfirmed", () => {
  const { unverified, confirmed } = givenNewerAttemptOnAnotherHandoff();

  const before = unverified.map(history => whenViewingTheOriginalHandoff(history));
  const after = whenViewingTheOriginalHandoff(confirmed);

  for (const reminders of before) thenNoReminder(reminders);
  thenOnlyTheStoryIsListed(after);
});

test("Multiple installations and environments list each open item and each verified environment once", () => {
  const installations = givenRetryAndTwoVerifiedEnvironments();

  const open = whenCheckingForClosure(installations);
  const closed = whenCheckingForClosure(installations, [{ ...item, status: "closed" }]);

  thenOnlyTheStoryIsListed(open);
  thenEnvironmentsAreListedOnce(open, ["qa", "prod"]);
  thenNoReminder(closed);
});

function givenMixedDeliveryScope() {
  const rows = [whole, { ...whole, item_id: "closed" }, { ...whole, item_id: "partial", coverage: "partial" },
    { ...whole, item_id: "later", included: false }, { ...whole, item_id: "document" }];
  const items = rows.map(row => ({ id: row.item_id, status: row.item_id === "closed" ? "closed" : "open" }));
  items.push({ id: "parent", status: "open" });
  const facts = { ...model, handoffs: [{ ...handoff, scope: rows }], attempts: [{ ...attempt, scope: rows }],
    applicability: { document: false } };
  return { facts, items };
}

function givenAnExclusionOrPartialOutcome() {
  return [{ ...whole, included: false }, { ...whole, coverage: "partial" }];
}

function givenHandoff(change) {
  return { ...model, handoffs: [{ ...handoff, ...change }] };
}

function givenInstallation(change) {
  return { ...model, attempts: [{ ...attempt, ...change }] };
}

function givenUnrelatedOrUnsuccessfulInstallations() {
  return [{ handoff_id: null }, { handoff_id: "B" }, { result: "failed" },
    { effect: "restore" }, { environment_id: "uat" }, { artifact: "v2" }].map(givenInstallation);
}

function givenNewerAttemptOnAnotherHandoff() {
  const later = { ...attempt, result: "failed", handoff_id: "B", occurred_at: "2026-12-01T03:00:00.000Z" };
  const next = { ...check, occurred_at: "2026-12-01T04:00:00.000Z" };
  return {
    unverified: [[], [check], [{ ...next, artifact: "v2" }, check]].map(observations =>
      ({ ...model, observations, attempts: [later, attempt] })),
    confirmed: { ...model, observations: [next, check], attempts: [attempt, later] },
  };
}

function givenRetryAndTwoVerifiedEnvironments() {
  const retry = { ...attempt, mode: "retry" };
  const prod = { ...attempt, environment_id: "prod" };
  return { ...model, attempts: [attempt, retry, prod], observations: [check, { ...check, environment_id: "prod" }] };
}

function whenCheckingForClosure(facts, items = [item]) {
  return closureReminders(facts, items);
}

function whenViewingTheOriginalHandoff(history) {
  return closureReminders(history, [item], [handoff], [attempt]);
}

function thenOnlyTheStoryIsListed(reminders) {
  assert.deepEqual([...reminders.keys()], [item.id]);
}

function thenNoReminder(reminders) {
  assert.equal(reminders.size, 0);
}

function thenEnvironmentsAreListedOnce(reminders, expected) {
  assert.deepEqual([...reminders.get(item.id).checks.keys()], expected);
}
