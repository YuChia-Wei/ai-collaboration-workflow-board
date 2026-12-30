import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

export function givenOfflineProfile(t) {
  const profile = mkdtempSync(join(process.env.BOARD_TEST_SCRATCH || tmpdir(), "sprint-cli-"));
  t.after(() => rmSync(profile, { recursive: true, force: true }));
  return profile;
}

export function whenRunning(profile, args, exit = 0) {
  const dll = fileURLToPath(new URL("../../Clients/WorkflowBoard.SprintCli/bin/Debug/net10.0/WorkflowBoard.SprintCli.dll", import.meta.url));
  const command = process.env.BOARD_TEST_SPRINT_EXE;
  const result = spawnSync(command || "dotnet", [...(command ? [] : [dll]), ...args, "--profile", profile],
    { windowsHide: true, encoding: "utf8", timeout: 15000 });
  assert.ifError(result.error);
  assert.equal(result.status, exit, result.stderr + result.stdout);
  return JSON.parse(result.stdout);
}

function thenTwoNewTasks(plan) {
  assert.equal(plan.parent.type, "Bug");
  assert.equal(plan.tasks.length, 2);
  assert.equal(plan.tasks[0].fields.title, "[BE] 開發");
  assert.equal(plan.tasks[1].fields.title, "[BE] 測試");
  assert.ok(plan.tasks.every(t => !t.existingId && t.fields.tags === "BE" && t.fields.assignedTo === "test@example.test"));
}

function thenTheSameIdsAppearOnce(result, parent) {
  assert.equal(result.results.length, 2);
  assert.equal(parent.children.length, 2);
  assert.deepEqual(result.results.map(r => r.id), parent.children.map(i => i.id));
  assert.ok(parent.children.every(i => i.parent === 102 && i.assignedTo === "test@example.test"));
}

test("A separate sprint CLI process verifies the plan, blocks altered retries and can read the same children", t => {
  const profile = givenOfflineProfile(t);
  const select = ["102", "--assign", "test@example.test"];
  const plan = whenRunning(profile, ["preview", ...select]);
  thenTwoNewTasks(plan);
  assert.equal(whenRunning(profile, ["show", "102"]).parent.children.length, 0);
  whenRunning(profile, ["apply", "102", "--confirm", plan.confirmation], 1);
  whenRunning(profile, ["apply", ...select], 1);
  const result = whenRunning(profile, ["apply", ...select, "--confirm", plan.confirmation, "--diagnostics"]);
  const view = whenRunning(profile, ["show", "102"]);
  thenTheSameIdsAppearOnce(result, view.parent);
  whenRunning(profile, ["apply", ...select, "--confirm", plan.confirmation], 1);
  thenTheSameIdsAppearOnce(result, whenRunning(profile, ["show", "102"]).parent);
  assert.doesNotMatch(readFileSync(join(profile, "sprint.log"), "utf8"), /test@example|開發|測試/);
});

test("A custom CLI selection only creates the requested task", t => {
  const profile = givenOfflineProfile(t);
  const args = ["101", "--only", "test"];
  const plan = whenRunning(profile, ["preview", ...args]);
  const result = whenRunning(profile, ["apply", ...args, "--confirm", plan.confirmation]);
  assert.deepEqual(result.results.map(row => row.key), ["test"]);
  assert.equal(whenRunning(profile, ["board"]).items.filter(item => item.tags === "BE").length, 2);
});

test("A closed direct Task in another sprint still prevents a duplicate", t => {
  const profile = givenOfflineProfile(t);
  const next = whenRunning(profile, ["iterations"]).find(i => !i.current);
  const args = ["103", "--iteration", next.path];
  const plan = whenRunning(profile, ["preview", ...args]);
  assert.equal(plan.tasks[0].existingId, 201);
  const result = whenRunning(profile, ["apply", ...args, "--confirm", plan.confirmation]);
  assert.deepEqual(result.results.map(row => row.status), ["existing", "created"]);
  const sprint = whenRunning(profile, ["board", next.id]);
  assert.equal(sprint.items.filter(i => i.parent === 103).length, 1);
  assert.equal(sprint.items.find(i => i.parent === 103).title, "[BE] 測試");
  assert.equal(whenRunning(profile, ["show", "103"]).parent.children.length, 2);
});

test("Board queries match the same item by area, assignee and type, while portfolio and show can read upper levels", t => {
  const profile = givenOfflineProfile(t);
  const ids = args => whenRunning(profile, args).items.map(i => i.id);
  assert.deepEqual(ids(["board", "--area", "澄河\\預約服務", "--type", "Task", "--assignee", "LEE@"]), [202]);
  assert.deepEqual(ids(["board", "--area", "前端", "--assignee", "陳小明"]), []);
  assert.deepEqual(ids(["board", "--type", "Epic", "--assignee", "未指派"]), [90]);
  assert.deepEqual(ids(["portfolio", "--type", "Feature"]), [91]);
  assert.equal(whenRunning(profile, ["show", "90"]).parent.children[0].type, "Feature");
  assert.equal(whenRunning(profile, ["show", "91"]).parent.children[0].type, "User Story");
  whenRunning(profile, ["preview", "91"], 1);
  assert.equal(whenRunning(profile, ["show", "202"]).parent.item.parent, 101);
});
