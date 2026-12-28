import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { randomUUID } from "node:crypto";
import { mkdir, mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { startBoard } from "../../../Tooling/Local/run.mjs";
import scenario from "../../../BC-Contracts/Planning/selection-recovery.json" with { type: "json" };

const { product, other_product, product_name, workflow_id, operation_id, title, goal, native, observation, expected } = scenario;
const products = "/api/local/products/";
const base = products + product;
const workflowPath = base + "/workflows/" + workflow_id + "/operations/";
const humanPath = base + "/records/human";
const cli = fileURLToPath(new URL("../../../Clients/WorkflowBoard.Cli/main.mjs", import.meta.url));
const scratch = process.env.BOARD_TEST_SCRATCH || process.env.BOARD_BROWSER_SCRATCH || tmpdir();
await mkdir(scratch, { recursive: true });
const directory = await mkdtemp(join(scratch, "board-services-"));
const database = join(directory, "board.sqlite");
let board;

async function request(path, method = "GET", body, status = 200) {
  const reply = await fetch(board.url + path, {
    method, headers: { "Content-Type": "application/json" }, body: JSON.stringify(body),
    signal: AbortSignal.timeout(15000),
  });
  assert.equal(reply.status, status, method + " " + path);
  return reply;
}

async function send(...args) {
  return (await request(...args)).json();
}

async function useProductTool(name, args) {
  const path = join(directory, "request.json");
  await writeFile(path, JSON.stringify({ project_id: product, workflow_id, ...args }));
  const result = spawnSync(process.execPath, [cli, "tool", "--name", name, "--file", path,
    "--endpoint", board.url, "--project", product, "--json"], {
    timeout: 30000, windowsHide: true, encoding: "utf8",
  });
  assert.equal(result.status, 0, result.stderr + result.stdout.slice(0, 400));
  const response = JSON.parse(result.stdout);
  assert.equal(response.status, "accepted");
  return response.data;
}

function findCreation(project_id) {
  return send("/api/local/collaboration/queries", "POST", {
    service_contract_version: "workflow-board/collaboration/2", schema_version: "2.0", query: "operation.get",
    payload: { workflow_ref: {
      store_id: "local", namespace: "personal", record_kind: "collaboration", project_id, workflow_id,
    }, operation_id },
  }).then(result => result.receipt);
}

async function replaceObservation(index) {
  const { versions, ...identity } = observation;
  const current = versions[index];
  const receipt = await send(base + "/catalog/operations/" + randomUUID(), "PUT", {
    expected_revision: index, catalog: {
      coverage: "complete", observed_at: current.observed_at,
      pbis: [{ ...identity, ...current, issue_state: "open", project_status: null }],
    },
  });
  assert.equal(receipt.revision, index + 1);
}

function selectBoth(plan) {
  const card = plan.backlog.items.find(item => item.id === native.item_id);
  const { repository_id, issue_id, source_version } = plan.catalog.pbis[0];
  return [
    { source: "native", item_id: card.id, source_version: card.sourceVersion },
    { repository_id, issue_id, source_version },
  ];
}

async function givenTwoProductsAndASeparateHumanRecord() {
  for (const id of [product, other_product]) {
    await send(products + id, "PUT", { expectedRevision: 0, operationId: randomUUID(), name: product_name });
  }
  const otherReceipt = await send(products + other_product + "/workflows/" + workflow_id + "/operations/" + operation_id,
    "PUT", { type: "workflow.create", expectedRevision: 0, title: "另一間診所", goal, pbis: [] });
  await send(base + "/backlog/operations/" + randomUUID(), "PUT", {
    type: "create", expectedRevision: 0, data: { itemId: native.item_id, kind: "Epic", title: native.title },
  });
  await send(base + "/delivery/operations/" + randomUUID(), "PUT", {
    command: "delivery.environment", expected_revision: 0,
    payload: { environment_id: "qa", name: "院方驗收", purpose: "核對公告", retired: false },
  });
  const humanReceipt = await send(humanPath + "/commands", "POST", {
    service_contract_version: "framework-board/1", workflow_id, operation_id,
    type: "create_workflow", expected_revision: 0,
    payload: { title: "人工盤點", goal, authorized_scope: "院方", workflow_kind: "audit",
      owner_skill: "ops", next_step: "核對公告", next_owner: "ops" },
  });
  await replaceObservation(0);
  const otherPlan = await send(products + other_product + "/planning");
  assert.equal(otherReceipt.workflow_ref.project_id, other_product);
  assert.equal(humanReceipt.revision, 1);
  return { otherReceipt, humanReceipt, otherPlan, selection: selectBoth(await send(base + "/planning")) };
}

async function whenAnnouncementChangesBeforeConfirmation(selection) {
  await replaceObservation(1);
  const before = await send(base + "/planning");
  const stale = { type: "workflow.create", expectedRevision: 0, title, goal, pbis: selection };
  const refusal = await send(workflowPath + "outdated", "PUT", stale, 409);
  return { before, refusal, stale };
}

async function thenNeitherCardWasLinked({ before, refusal }) {
  assert.equal(refusal.failure.error, expected.stale.error);
  const after = await send(base + "/planning");
  assert.equal(after.workflows.length, expected.stale.workflows);
  assert.deepEqual(after, before);
}

async function whenTheClientReopensWithoutItsCreationReceipt() {
  const selection = selectBoth(await send(base + "/planning"));
  const response = await request(workflowPath + operation_id, "PUT", {
    type: "workflow.create", expectedRevision: 0, title, goal, pbis: selection,
  });
  // The service has acknowledged the write. The client retains only its original request.
  await response.body.cancel();
  await replaceObservation(2);
  await board.stop();
  board = await startBoard({ port: 0, database });
  const receipt = await findCreation(product);
  const replay = await useProductTool("board_workflow_create_with_pbis", {
    operation_id, expected_revision: 0, title, goal, pbis: selection,
  });
  return { selection, receipt, replay };
}

async function thenTheOriginalSelectionWasCommittedOnce({ receipt, replay }, conflict) {
  assert.equal(receipt.accepted, true);
  assert.equal(receipt.revision, expected.recovered.revision);
  assert.equal(receipt.workflow_ref.project_id, product);
  assert.equal(receipt.operation_id, operation_id);
  assert.deepEqual(replay, receipt);
  assert.deepEqual(await send(workflowPath + "outdated", "PUT", conflict.stale, 409), conflict.refusal);
  const plan = await send(base + "/planning");
  for (const field of ["product", "backlog", "delivery"]) {
    assert.deepEqual(plan[field], conflict.before[field], field);
  }
  assert.equal(plan.catalog.pbis[0].source_version, "v3");
  assert.equal(plan.workflows.length, 1);
  const [work] = plan.workflows;
  assert.equal(work.workflow_id, workflow_id);
  assert.equal(work.revision, expected.recovered.revision);
  assert.deepEqual(work.history.map(event => event.action), ["created"]);
  assert.deepEqual(work.history[0].pbis, work.pbis);
  assert.equal(work.pbis.length, 2);
  const card = work.pbis.find(p => p.source === "native" && p.item_id === native.item_id);
  const notice = work.pbis.find(p => p.repository_id === observation.repository_id && p.issue_id === observation.issue_id);
  assert.deepEqual([card, notice].map(({ title, source_version }) => ({ title, source_version })), expected.recovered.linked);
  return plan;
}

async function whenRemovingBothSavedLinks({ selection }) {
  return useProductTool("board_workflow_unlink", { operation_id: "unlink-both", expected_revision: 1, pbis: selection });
}

async function thenOnlyTheSelectedWorkflowAdvances(before, unlink, saved, recovered) {
  assert.equal(unlink.revision, expected.unlinked.revision);
  const { workflows, ...others } = await send(base + "/planning");
  const { workflows: previous, ...original } = before;
  assert.deepEqual(others, original);
  assert.equal(workflows.length, 1);
  const [work] = workflows;
  assert.equal(work.revision, expected.unlinked.revision);
  assert.deepEqual(work.pbis, expected.unlinked.linked);
  assert.deepEqual(work.history.map(event => event.action), expected.unlinked.actions);
  assert.deepEqual(work.history[0], previous[0].history[0]);
  assert.deepEqual(await findCreation(product), recovered.receipt);
  assert.deepEqual(await findCreation(other_product), saved.otherReceipt);
  const other = await send(products + other_product + "/planning");
  assert.deepEqual(other, saved.otherPlan);
  assert.deepEqual(other.workflows.map(w => [w.workflow_id, w.revision, w.pbis]), [[workflow_id, 1, []]]);
  const { workflow } = await send(humanPath + "/workflows/" + workflow_id + "/context");
  assert.equal(workflow.title, "人工盤點");
  assert.deepEqual(await send(humanPath + "/operations/" + operation_id), saved.humanReceipt);
  assert.deepEqual({
    registration: others.product.revision, backlog: others.backlog.revision, calendar: others.backlog.calendarRevision,
    catalog: others.catalog.revision, delivery: others.delivery.revision, human: workflow.revision,
  }, expected.unchanged);
}

try {
  process.env.Board__Access = "Planner";
  delete process.env.WORKFLOW_BOARD_TOKEN;
  board = await startBoard({ port: 0, database });
  const saved = await givenTwoProductsAndASeparateHumanRecord();
  const conflict = await whenAnnouncementChangesBeforeConfirmation(saved.selection);
  await thenNeitherCardWasLinked(conflict);
  console.log("PASS SI-01 one stale announcement prevents both links");

  const recovered = await whenTheClientReopensWithoutItsCreationReceipt();
  const linked = await thenTheOriginalSelectionWasCommittedOnce(recovered, conflict);
  console.log("PASS SI-02 HTTP lookup and CLI over MCP recover one pinned selection after restart");

  const unlink = await whenRemovingBothSavedLinks(recovered);
  await thenOnlyTheSelectedWorkflowAdvances(linked, unlink, saved, recovered);
  console.log("PASS SI-03 unlink keeps the other product, human record, delivery and source snapshots independent");
} finally {
  await board?.stop();
  await rm(directory, { recursive: true, force: true });
}
