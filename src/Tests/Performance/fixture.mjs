import assert from "node:assert/strict";
import { randomUUID } from "node:crypto";
import examples from "../../BC-Contracts/Collaboration/examples.json" with { type: "json" };

export const population = { products: 12, cards: 8, observations: 20, batch: 6 };
export const products = "/api/local/products";
export const commands = "/api/local/collaboration/commands";
export const contract = { service_contract_version: "workflow-board/collaboration/2", schema_version: "2.0" };
const observedAt = "2026-12-01T01:00:00.000Z";
const plan = examples.find(example => example.id === "C07").value;

function fixedId(number) {
  return "00000000-0000-4000-8000-" + String(number).padStart(12, "0");
}

export function createWorkflow(send, product, workflow) {
  return send(product.path + "/workflows/" + workflow + "/operations/create-" + workflow, "PUT", {
    type: "workflow.create", expectedRevision: 0, title: "核對預約 " + workflow, goal: "比對兩個選取版本",
    pbis: [
      { source: "native", item_id: product.card, source_version: "1" },
      { repository_id: "clinic", issue_id: "slot-1", source_version: "v1" },
    ],
  });
}

async function preparePlanning(send, product) {
  const { id, path, number } = product;
  const receipt = await send(path, "PUT", {
    name: "診所 " + number, expectedRevision: 0, operationId: randomUUID(),
  });
  assert.deepEqual(receipt.product, { id, name: "診所 " + number, revision: 1 });
  for (let index = 0; index < population.cards; index++) {
    const created = await send(path + "/backlog/operations/" + randomUUID(), "PUT", {
      expectedRevision: index, type: "create",
      data: { itemId: fixedId(number * 100 + index), kind: "Epic", title: "時段 " + (index + 1) },
    });
    assert.equal(created.revision, index + 1);
  }
  const pbis = Array.from({ length: population.observations }, (_, index) => ({
    repository_id: "clinic", issue_id: "slot-" + (index + 1), number: index + 1, title: "門診 " + (index + 1),
    source_version: "v1", observed_at: observedAt, issue_state: "open", project_status: null,
  }));
  const observed = await send(path + "/catalog/operations/" + randomUUID(), "PUT", {
    expected_revision: 0, catalog: { coverage: "complete", observed_at: observedAt, pbis },
  });
  assert.equal(observed.revision, 1);
  const workflow = "visits";
  const workflowRef = { ...product.reference, record_kind: "collaboration", workflow_id: workflow };
  assert.equal((await createWorkflow(send, product, workflow)).revision, 1);
  assert.equal((await send(commands, "POST", { ...plan, workflow_ref: workflowRef })).revision, 2);
  const started = await send(commands, "POST", {
    ...contract, workflow_ref: workflowRef, operation_id: "start", expected_revision: 2,
    command: "workflow.start", payload: {},
  });
  assert.equal(started.revision, 3);
}

async function prepareDelivery(send, product) {
  async function record(revision, command, payload) {
    const result = await send(product.path + "/delivery/operations/" + randomUUID(), "PUT", {
      expected_revision: revision, command, payload,
    });
    assert.equal(result.revision, revision + 1);
  }
  await record(0, "delivery.environment", { environment_id: "qa", name: "QA", purpose: "測試", retired: false });
  await record(1, "delivery.policy", { primary_environment_id: "qa", recipient: "院方", evidence_kind: "驗收單" });
  await record(2, "delivery.attempt", {
    attempt_id: "first", environment_id: "qa", artifact: "v1", mode: "deploy", previous_id: null,
    result: "succeeded", occurred_at: observedAt, evidence: "部署紀錄",
    scope: [{ item_id: product.card, outcome: "開放預約", included: true, coverage: "full" }],
  });
}

async function prepareRecord(send, product) {
  const receipt = await send(product.path + "/records/human/commands", "POST", {
    service_contract_version: "framework-board/1", workflow_id: "check", operation_id: "create-record",
    expected_revision: 0, type: "create_workflow", payload: {
      title: "覆核 " + product.number, goal: "核對時段", authorized_scope: "門診", workflow_kind: "audit",
      owner_skill: "ops", next_step: "排定工作", next_owner: "ops",
    },
  });
  assert.equal(receipt.revision, 1);
}

export async function seed(send) {
  const directory = [];
  for (let number = 1; number <= population.products; number++) {
    const id = fixedId(number);
    const product = {
      number, id, path: products + "/" + id, card: fixedId(number * 100),
      reference: { store_id: "local", namespace: "personal", project_id: id },
    };
    await preparePlanning(send, product);
    await prepareDelivery(send, product);
    await prepareRecord(send, product);
    directory.push(product);
  }
  return directory;
}
