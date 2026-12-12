import assert from "node:assert/strict";
import test from "node:test";
import { closureReminders } from "../../Frontend/Web/src/delivery/closureReminders.js";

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
  const rows = [whole, { ...whole, item_id: "closed" }, { ...whole, item_id: "partial", coverage: "partial" },
    { ...whole, item_id: "later", included: false }, { ...whole, item_id: "document" }];
  const items = rows.map(row => ({ id: row.item_id, status: row.item_id === "closed" ? "closed" : "open" }));
  items.push({ id: "parent", status: "open" });
  const facts = { ...model, handoffs: [{ ...handoff, scope: rows }], attempts: [{ ...attempt, scope: rows }],
    applicability: { document: false } };
  assert.deepEqual([...closureReminders(facts, items).keys()], [item.id]);
  for (const row of [{ ...whole, included: false }, { ...whole, coverage: "partial" }]) {
    assert.equal(closureReminders({ ...model, handoffs: [{ ...handoff, scope: [row] }] }, [item]).size, 0);
    assert.equal(closureReminders({ ...model, attempts: [{ ...attempt, scope: [row] }] }, [item]).size, 0);
  }
});

test("Confirmation can follow deployment, but matching versions alone never connect a delivery", () => {
  const draft = { ...handoff, status: "draft" };
  assert.equal(closureReminders({ ...model, handoffs: [draft] }, [item]).size, 0);
  assert.equal(closureReminders(model, [item]).size, 1);
  for (const change of [{ handoff_id: null }, { handoff_id: "B" }, { result: "failed" },
    { effect: "restore" }, { environment_id: "uat" }, { artifact: "v2" }]) {
    assert.equal(closureReminders({ ...model, attempts: [{ ...attempt, ...change }] }, [item]).size, 0);
  }
});

test("A newer environment attempt outside the visible scope invalidates the check until reconfirmed", () => {
  const later = { ...attempt, result: "failed", handoff_id: "B", occurred_at: "2026-12-01T03:00:00.000Z" };
  const next = { ...check, occurred_at: "2026-12-01T04:00:00.000Z" };
  for (const observations of [[], [check], [{ ...next, artifact: "v2" }, check]]) {
    const all = { ...model, observations, attempts: [later, attempt] };
    assert.equal(closureReminders(all, [item], [handoff], [attempt]).size, 0);
  }
  const all = { ...model, observations: [next, check], attempts: [attempt, later] };
  assert.equal(closureReminders(all, [item], [handoff], [attempt]).size, 1);
});

test("Multiple installations and environments list each open item and each verified environment once", () => {
  const retry = { ...attempt, mode: "retry" };
  const prod = { ...attempt, environment_id: "prod" };
  const both = { ...model, attempts: [attempt, retry, prod], observations: [check, { ...check, environment_id: "prod" }] };
  const reminders = closureReminders(both, [item]);
  assert.equal(reminders.size, 1);
  assert.deepEqual([...reminders.get(item.id).checks.keys()], ["qa", "prod"]);
  assert.equal(closureReminders(both, [{ ...item, status: "closed" }]).size, 0);
});
