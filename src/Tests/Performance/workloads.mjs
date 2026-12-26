import assert from "node:assert/strict";
import { randomUUID } from "node:crypto";
import { commands, contract, createWorkflow, population, products } from "./fixture.mjs";

// Match useProducts on the home and search pages, including the dependency on the directory response.
async function readDirectory(send, view) {
  const page = await send(products + "?limit=100");
  const results = [];
  for (let i = 0; i < page.items.length; i += population.batch) {
    const batch = page.items.slice(i, i + population.batch);
    results.push(...await Promise.all(batch.map(item => send(products + "/" + item.id + "/" + view))));
  }
  return { page, results };
}

function verifyDirectory({ page, results }, directory, verify) {
  assert.equal(page.nextCursor, null);
  assert.deepEqual(page.items.map(item => item.id), directory.map(product => product.id));
  assert.equal(results.length, directory.length);
  results.forEach((result, index) => verify(result, directory[index]));
}

function verifyOverview(summary, product) {
  assert.equal(summary.product_id, product.id);
  assert.equal(summary.catalog.revision, 1);
  assert.equal(summary.workflow_count, 1);
  assert.equal(summary.active_workflows.length, 1);
  const active = summary.active_workflows[0];
  assert.equal(active.workflow_ref.project_id, product.id);
  assert.equal(active.pbi_count, 2);
}

function verifyLinks(workflow, product) {
  assert.equal(workflow.pbis.length, 2);
  const native = workflow.pbis.find(pbi => pbi.source === "native");
  const observed = workflow.pbis.find(pbi => pbi.repository_id === "clinic");
  assert.deepEqual([native.item_id, native.source_version], [product.card, "1"]);
  assert.deepEqual([observed.issue_id, observed.source_version], ["slot-1", "v1"]);
}

function verifyPlanning(plan, product) {
  assert.equal(plan.product.id, product.id);
  assert.equal(plan.backlog.items.length, population.cards);
  assert.equal(plan.catalog.pbis.length, population.observations);
  assert.equal(plan.delivery.revision, 3);
  assert.equal(plan.workflows.length, 1);
  assert.equal(plan.workflows[0].status, "active");
  verifyLinks(plan.workflows[0], product);
}

async function renameTogether(send, product, revision) {
  const registration = { expectedRevision: revision, name: "門診 " + revision, operationId: randomUUID() };
  const collaboration = {
    ...contract, project_ref: product.reference, command: "project.rename",
    operation_id: "rename-" + revision, expected_revision: revision, payload: { name: "預約 " + revision },
  };
  const [registry, workflow] = await Promise.all([
    send(product.path + "/name", "PUT", registration, { allowConflict: true }),
    send(commands, "POST", collaboration, { allowConflict: true }),
  ]);
  return { registry, workflow, registration, collaboration };
}

async function verifyRace(send, product, { registry, workflow, registration, collaboration }, revision) {
  assert.equal(registry.revision, revision + 1);
  assert.equal(workflow.revision, revision + 1);
  assert.equal(registry.accepted, !workflow.accepted);
  const rejected = registry.accepted ? workflow : registry;
  assert.equal(rejected.error, "revision_conflict");

  const saved = await send(product.path);
  assert.equal(saved.name, registry.accepted ? registration.name : collaboration.payload.name);
  assert.equal(saved.revision, revision + 1);
  assert.deepEqual(await send(product.path + "/operations/" + registration.operationId), registry);
  const lookup = await send("/api/local/collaboration/queries", "POST", {
    ...contract, query: "project.operation.get",
    payload: { project_ref: product.reference, operation_id: collaboration.operation_id },
  });
  assert.deepEqual(lookup.receipt, workflow);
}

export function workloads(directory, verifyWith) {
  const [first, second] = directory;
  const receipts = new Map();
  return {
    home: {
      budget: 500, maxBytes: 32 * 1024, allocationKiB: 1024, requests: 13,
      run: send => readDirectory(send, "overview"),
      check: result => verifyDirectory(result, directory, verifyOverview),
    },
    search: {
      budget: 750, maxBytes: 256 * 1024, allocationKiB: 2048, requests: 13,
      run: send => readDirectory(send, "planning"),
      check: result => verifyDirectory(result, directory, verifyPlanning),
    },
    delivery: {
      budget: 150, allocationKiB: 80,
      run: send => send(first.path + "/delivery/items/" + first.card + "?environment=qa"),
      check(detail) {
        assert.equal(detail.attempts.length, 1);
        assert.equal(detail.attempts[0].artifact, "v1");
        assert.equal(detail.deployed, false);
      },
    },
    record: {
      budget: 150, allocationKiB: 48,
      run: send => send(first.path + "/records/human/workflows/check/context"),
      check({ workflow }) {
        assert.equal(workflow.title, "覆核 1");
        assert.equal(workflow.revision, 1);
      },
    },
    link: {
      budget: 250, allocationKiB: 400,
      run: (send, index) => createWorkflow(send, first, "visit-" + index),
      check(receipt, index) {
        assert.equal(receipt.accepted, true);
        assert.equal(receipt.revision, 1);
        assert.equal(receipt.operation_id, "create-visit-" + index);
        receipts.set(index, receipt);
      },
    },
    replay: {
      budget: 150, allocationKiB: 64,
      run: (send, index) => createWorkflow(send, first, "visit-" + index),
      check: (receipt, index) => assert.deepEqual(receipt, receipts.get(index)),
      async after() {
        const plan = await verifyWith(first.path + "/planning");
        assert.equal(plan.workflows.length, receipts.size + 1);
        const workflows = new Map(plan.workflows.map(workflow => [workflow.workflow_id, workflow]));
        for (const index of receipts.keys()) {
          const saved = workflows.get("visit-" + index);
          assert.equal(saved.revision, 1);
          verifyLinks(saved, first);
        }
        assert.equal(plan.backlog.revision, population.cards);
        assert.equal(plan.catalog.revision, 1);
      },
    },
    renameRace: {
      budget: 500, allocationKiB: 160, requests: 2,
      run: (send, index) => renameTogether(send, second, index + 1),
      check: (result, index) => verifyRace(verifyWith, second, result, index + 1),
    },
  };
}
