import assert from "node:assert/strict";
import { mkdir, mkdtemp } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { startBoard } from "../../Tooling/Local/run.mjs";

const scratch = process.env.BOARD_BROWSER_SCRATCH || tmpdir();
await mkdir(scratch, { recursive: true });
const fixture = await mkdtemp(join(scratch, "backlog-"));
const options = { port: 0, database: join(fixture, "board.sqlite") };
const guid = () => crypto.randomUUID();
const product = guid(), neighbour = guid();
let board;
let revision = 0;

async function request(path, data) {
  const init = data === undefined ? {} : {
    method: "PUT", headers: { "Content-Type": "application/json" }, body: JSON.stringify(data),
  };
  const response = await fetch(board.url + "/api/local/products/" + path, init);
  return { status: response.status, body: await response.json() };
}

const opPath = (id, op) => id + "/backlog/operations/" + op;
const issue = (op, input) => request(opPath(product, op), input);

async function act(type, data, status = 200) {
  const operationId = guid();
  const input = { expectedRevision: revision, type, data };
  const result = await issue(operationId, input);
  assert.equal(result.status, status, JSON.stringify(result.body));
  assert.equal(result.body.accepted, status === 200);
  if (status === 200) revision++;
  assert.equal(result.body.revision, revision);
  assert.equal(result.body.productId, product);
  assert.equal(result.body.operationId, operationId);
  return { result, operationId, input };
}

async function read(id = product) {
  const res = await request(id + "/backlog");
  assert.equal(res.status, 200);
  return res.body;
}

function edit(item, patch) {
  const { id: itemId, title, description, relatedStoryId, expectedBehavior, actualBehavior } = item;
  return { itemId, title, description, relatedStoryId, expectedBehavior, actualBehavior, ...patch };
}

const epic = guid(), feature = guid(), story = guid(), task = guid(), bug = guid(), original = guid();
const sprint = guid();
try {
  board = await startBoard(options);
  for (const id of [product, neighbour]) {
    const res = await request(id, { operationId: guid(), expectedRevision: 0, name: "規劃範例" });
    assert.equal(res.status, 200, JSON.stringify(res.body));
  }
  const empty = await read();
  assert.equal(empty.revision, 0);
  assert.deepEqual(empty.sprintSettings, { durationWeeks: 2, startWeekday: 1 });
  assert.deepEqual(empty.items, []);
  assert.deepEqual(empty.sprints, []);
  assert.deepEqual(Object.keys(empty.flows).sort(), ["Bug", "Epic", "Feature", "Task", "User Story"]);
  await act("create", { itemId: guid(), kind: "Bug", title: "沒有說明" }, 400);
  await act("create", { itemId: epic, kind: "Epic", title: "預約" });
  await act("create", { itemId: guid(), kind: "Task", title: "錯誤父項", parentId: epic }, 400);
  await act("create", { itemId: feature, kind: "Feature", title: "時段", parentId: epic });
  await act("create", { itemId: story, kind: "User Story", title: "選取時段", parentId: feature });
  await act("create", { itemId: task, kind: "Task", title: "週末", parentId: story });
  const bugData = { itemId: bug, kind: "Bug", title: "週日可預約", expectedBehavior: "週日停診", actualBehavior: "週日仍可選取" };
  const created = await act("create", bugData);
  await act("create", { ...bugData, itemId: original, title: "原單" });
  await act("move", { itemId: feature, beforeId: epic }, 409);
  await act("move", { itemId: bug, beforeId: epic });
  assert.deepEqual((await read()).items.filter(i => i.parentId === null).map(i => i.id), [bug, epic, original]);
  const bugItem = (await read()).items.find(i => i.id === bug);
  await act("edit", edit(bugItem, { relatedStoryId: task }), 400);
  await act("edit", edit(bugItem, { relatedStoryId: story, title: "週日停診邊界" }));
  assert.deepEqual((await issue(created.operationId, created.input)).body, created.result.body);
  assert.equal((await issue(created.operationId, { ...created.input, expectedRevision: revision })).status, 409);
  assert.equal((await request(opPath(neighbour, created.operationId))).status, 404);
  assert.equal((await request(opPath(product, guid()))).status, 404);

  await act("createSprint", { sprintId: sprint, name: "年末", startDate: "2026-12-28" });
  await act("configureSprints", { durationWeeks: 1, startWeekday: 3 });
  await act("createSprint", { sprintId: guid(), name: "重疊", startDate: "2027-01-06" }, 409);
  await act("createSprint", { sprintId: guid(), name: "錯誤星期", startDate: "2027-01-12" }, 400);
  await act("createSprint", { sprintId: guid(), name: "新年度", startDate: "2027-01-13" });
  const afterSchedule = await read();
  assert.deepEqual(afterSchedule.sprints.map(s => [s.startDate, s.endDate]), [
    ["2026-12-28", "2027-01-10"], ["2027-01-13", "2027-01-19"],
  ]);
  const taskItem = afterSchedule.items.find(i => i.id === task);
  await act("edit", edit(taskItem, { sprintId: sprint }));
  await act("edit", edit(taskItem, { description: "未改排期" }));
  assert.equal((await read()).items.find(i => i.id === task).sprintId, sprint);
  assert.equal((await read()).items.find(i => i.id === story).sprintId, null);
  await act("edit", edit(taskItem, { sprintId: null }));
  assert.equal((await read()).items.find(i => i.id === task).sprintId, null);

  const step = (itemId, toState, extra = {}, status = 200) => act("transition", { itemId, toState, ...extra }, status);
  await step(bug, "done", {}, 409);
  await step(bug, "triaged");
  await step(bug, "done", { reason: "相同問題", resolution: "duplicate", originalId: bug }, 400);
  await step(bug, "done", { reason: "相同問題", resolution: "duplicate", originalId: original });
  const closed = (await read()).items.find(i => i.id === bug);
  assert.equal(closed.status, "closed");
  assert.equal(closed.history.at(-1).originalId, original);
  assert.equal(closed.history.at(-1).actor, "local-owner");
  assert.ok(Number.isFinite(Date.parse(closed.history.at(-1).at)));
  assert.equal((await read()).items.find(i => i.id === original).stateId, "new");
  await step(bug, "active");
  await step(bug, "retesting");
  await step(bug, "active");
  await step(bug, "retesting");
  await step(bug, "done");
  await step(epic, "active");
  await step(epic, "done");
  assert.equal((await read()).items.find(i => i.id === feature).status, "open");

  const flow = structuredClone(empty.flows.Epic);
  flow.states.find(s => s.id === "done").label = "已確認";
  flow.states.push({ id: "review", label: "複核", category: "open" });
  flow.transitions.push({ from: "active", to: "review", mode: "normal" }, { from: "review", to: "done", mode: "normal" });
  await act("configureFlow", { kind: "Epic", flow });
  const beforeReopen = (await read()).items.find(i => i.id === epic);
  assert.equal(beforeReopen.history.at(-1).to.label, "Done");
  const disconnected = { ...flow, transitions: flow.transitions.filter(e => e.to !== "review") };
  await act("configureFlow", { kind: "Epic", flow: disconnected }, 400);
  const noReopen = { ...flow, transitions: flow.transitions.filter(e => e.from !== "done") };
  await act("configureFlow", { kind: "Epic", flow: noReopen }, 400);
  const replacement = structuredClone(empty.flows.Epic);
  replacement.states.at(-1).id = "complete";
  for (const edge of replacement.transitions) {
    if (edge.to === "done") edge.to = "complete";
    if (edge.from === "done") edge.from = "complete";
  }
  await act("configureFlow", { kind: "Epic", flow: replacement }, 409);
  await step(epic, "active");
  await step(epic, "review");
  await step(epic, "done");
  assert.equal((await read()).items.find(i => i.id === epic).history.at(-1).to.label, "已確認");

  const race = ["A", "B"].map(title => ({
    op: guid(), input: { expectedRevision: revision, type: "create", data: { itemId: guid(), kind: "Epic", title } },
  }));
  const results = await Promise.all(race.map(x => issue(x.op, x.input)));
  assert.deepEqual(results.map(x => x.status).sort(), [200, 409]);
  revision++;
  const loser = results.findIndex(r => r.status === 409);
  const snapshot = await read();
  assert.equal(snapshot.revision, revision);
  assert.equal(snapshot.items.some(i => i.id === race[loser].input.data.itemId), false);
  assert.deepEqual(await read(neighbour), empty);

  await board.stop();
  board = await startBoard(options);
  assert.deepEqual(await read(), snapshot);
  assert.deepEqual((await issue(race[loser].op, race[loser].input)).body, results[loser].body);
  assert.deepEqual((await request(opPath(product, created.operationId))).body, created.result.body);
  console.log("PASS backlog hierarchy, Bug links, ordering, Sprint calendar, lifecycle, history, atomic replay, conflicts, isolation and restart");
} finally {
  await board?.stop();
}
