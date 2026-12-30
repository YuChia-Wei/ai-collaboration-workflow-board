// A transport refusal must not consume an operation ID. A domain refusal must
// survive a receipt lookup and a replay. Check both before comparing projections.
import assert from "node:assert/strict";
import { randomUUID } from "node:crypto";
import { products } from "../../Performance/fixture.mjs";

const nil = "00000000-0000-0000-0000-000000000000";
const at = "2026-01-01T00:00:00.000Z";
const id = randomUUID();
const card = { itemId: id, kind: "Epic", title: "新卡" };
const sprint = { sprintId: id, name: "第一期", startDate: "2026-01-05" };
const policy = { primary_environment_id: null, recipient: "診所", evidence_kind: "單號" };
const pbi = { repository_id: "clinic", issue_id: "1", number: 1, title: "需求", source_version: "1",
  observed_at: at, issue_state: "open", project_status: null };
const states = [
  { id: "new", label: "新", category: "open" },
  { id: "done", label: "完成", category: "closed" },
];
const transitions = [{ from: "new", to: "done", mode: "normal" }];
const flow = { initial: "new", states, transitions };
const backlog = (type, data) => ["backlog", { expectedRevision: 0, type, data }];
const delivery = (command, payload) => ["delivery", { expected_revision: 0, command: "delivery." + command, payload }];
const catalog = observed => ["catalog", { expected_revision: 0,
  catalog: { coverage: "complete", observed_at: at, pbis: [observed] } }];

const shapes = [
  backlog("create", card),
  backlog("createStoryWithParents", { itemId: randomUUID(), title: "Story", featureId: randomUUID(),
    featureTitle: "新功能", epicId: id, epicTitle: "預約" }),
  backlog("edit", { itemId: id, title: "修", description: "", relatedStoryId: null, expectedBehavior: "", actualBehavior: "" }),
  backlog("move", { itemId: id, beforeId: null }),
  backlog("transition", { itemId: id, toState: "active" }),
  backlog("configureSprints", { durationWeeks: 2, startWeekday: 1 }),
  backlog("createSprint", sprint),
  backlog("rescheduleSprint", { sprintId: id, startDate: "2026-01-12", durationWeeks: 2,
    startWeekday: 1, includeFollowing: true }),
  backlog("configureFlow", { kind: "Epic", flow }),
  delivery("environment", { environment_id: "qa", name: "驗收", purpose: "觀察", retired: false }),
  delivery("policy", policy),
  delivery("applicability", { item_id: id, deployable: true }),
  delivery("draft", { handoff_id: "h", recipient: "診所", artifact: "v1",
    scope: [{ item_id: id, outcome: "需求", included: true }] }),
  delivery("record", { handoff_id: "h", recipient: "診所", artifact: "v1", evidence_kind: "單號",
    evidence: "1", occurred_at: at }),
  delivery("attempt", { attempt_id: "a", environment_id: "qa", artifact: "v1", mode: "install", previous_id: null,
    result: "success", evidence: "單", occurred_at: at, scope: [] }),
  delivery("observe", { observation_id: "o", environment_id: "qa", artifact: "v1", evidence: "單", occurred_at: at }),
  catalog(pbi),
];

function* variations(endpoint, body) {
  const key = { backlog: "data", delivery: "payload", catalog: "catalog" }[endpoint];
  const data = body[key];
  const withData = value => ({ ...body, [key]: value });
  yield ["original", body];
  yield ["extra", { ...body, extra: 1 }];
  yield ["inner extra", withData({ ...data, extra: 1 })];
  yield ["array", Object.values(body)];
  yield ["inner array", withData(Object.values(data))];
  yield ["null", withData(null)];
  for (const field of Object.keys(data)) {
    const { [field]: value, ...omit } = data;
    yield [field + " missing", withData(omit)];
    yield [field + " null", withData({ ...data, [field]: null })];
    if (value === id) {
      for (const token of [id.replaceAll("-", ""), "{" + id + "}", nil]) {
        yield [field + " " + token, withData({ ...data, [field]: token })];
      }
    }
    if (field === "startDate") {
      for (const date of ["2026-1-5", "0000-01-01", "2026- 1-05", "+2026-01-05"]) {
        yield [field + " " + date, withData({ ...data, [field]: date })];
      }
    }
  }
}

export async function operationShapes(send) {
  let cases = 0;
  async function exercise(endpoint, input, name) {
    const path = products + "/" + randomUUID();
    const route = path + "/" + endpoint + "/operations/" + randomUUID();
    const step = action => ({ label: name + " " + action });
    const created = await send(path, "PUT", { name: "格式", operationId: id, expectedRevision: 0 });
    assert.equal(created.accepted, true);
    const result = await send(route, "PUT", input, step("submit"));
    const receipt = await send(route, "GET", undefined, step("lookup"));
    assert.deepEqual(receipt, typeof result.accepted === "boolean" ? result : { error: "operation_unknown" }, name);
    assert.deepEqual(await send(route, "PUT", input, step("repeat")), result, name);
    const snapshot = await send(path + "/" + endpoint, "GET", undefined, step("state"));
    assert.equal(snapshot.revision + (snapshot.calendarRevision ?? 0), result.accepted ? 1 : 0, name);
    cases++;
  }
  for (const [endpoint, shape] of shapes) {
    for (const [label, value] of variations(endpoint, shape)) {
      await exercise(endpoint, value, (shape.type ?? shape.command ?? "catalog") + " " + label);
    }
  }
  for (const [endpoint, body] of [
    ...[id.toUpperCase(), "urn:uuid:" + id, Array(16).fill(1)].map(itemId => backlog("create", { ...card, itemId })),
    backlog("createSprint", { ...sprint, following: [[randomUUID(), "下一期"]] }),
    backlog("createSprint", { ...sprint, following: [{ sprintId: id.replaceAll("-", ""), name: "下一期" }] }),
    backlog("configureFlow", { kind: "Epic", flow: Object.values(flow) }),
    backlog("configureFlow", { kind: "Epic", flow: { ...flow, states: states.map(s => Object.values(s)) } }),
    backlog("configureFlow", { kind: "Epic", flow: { ...flow, transitions: transitions.map(t => Object.values(t)) } }),
    catalog(Object.values(pbi)),
    delivery("draft", { handoff_id: "h", recipient: "診所", artifact: "v1", scope: [[id, "需求", true, "partial"]] }),
    delivery("draft", { handoff_id: "h", recipient: "診所", artifact: "v1",
      scope: [{ item_id: id.replaceAll("-", ""), outcome: "需求", included: true }] }),
  ]) await exercise(endpoint, body, (body.type ?? body.command ?? "catalog") + " nested " + cases);
  assert.equal(cases, 279);
  for (const [endpoint, shape] of shapes) {
    const topic = shape.type ?? shape.command ?? endpoint;
    const wire = JSON.stringify(shape);
    for (const token of ["-0", "-0.0", "0e-0"]) {
      await exercise(endpoint, wire.replace(":0,", ":" + token + ","), topic + " expected revision " + token);
    }
    const key = endpoint === "backlog" ? "expectedRevision" : "expected_revision";
    await exercise(endpoint, wire.replace("{", '{"' + key + '":1,'), topic + " duplicate revision");
    await exercise(endpoint, wire.replace("{", '{"other":0,"other":1,'), topic + " duplicate extension");
  }
  const [route, observation] = catalog(pbi);
  await exercise(route, JSON.stringify(observation).replace('"number":1', '"number":-0'), "observed number -0");
  const configure = changes => backlog("configureFlow", { kind: "Epic", flow: { ...flow, ...changes } });
  // Null entries are distinct from a null list. Check validation order, including
  // a partially scheduled batch and a bad transition before the absent one.
  for (const [endpoint, body] of [
    backlog("createSprint", { ...sprint, following: [null] }),
    backlog("createSprint", { ...sprint, following: [{ sprintId: randomUUID(), name: "下一期" }, null] }),
    backlog("createSprint", { ...sprint, name: "", following: [null] }),
    backlog("createSprint", { ...sprint, following: null }),
    configure({ states: [null] }),
    configure({ states: [states[0], null] }),
    configure({ states: null }),
    configure({ transitions: null }),
    configure({ transitions: [null] }),
    configure({ transitions: [{ ...transitions[0], mode: "wrong" }, null] }),
    configure({ initial: "done", transitions: [null] }),
  ]) await exercise(endpoint, body, body.type + " null row " + cases);
  for (const [endpoint, shape] of shapes.filter(([, s]) =>
    ["delivery.draft", "delivery.attempt"].includes(s.command))) {
    for (const scope of [[null], [{ item_id: id, outcome: "說明", included: true }, null],
      [{ item_id: id, outcome: "說明", included: true }], [{ item_id: id }]]) {
      const body = { ...shape, payload: { ...shape.payload, scope } };
      await exercise(endpoint, body, body.command + " scope " + cases);
    }
  }
  for (const pbis of [[null], [pbi, null], [null, pbi], [{ title: "缺少欄位" }], [false], [pbi, pbi]]) {
    await exercise(route, { ...observation, catalog: { ...observation.catalog, pbis } }, "catalog row " + cases);
  }
  return cases;
}
