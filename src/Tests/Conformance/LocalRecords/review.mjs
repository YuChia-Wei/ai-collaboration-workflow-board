// Both backends must import one already reviewed desktop archive. No reader
// depends on its source database, platform credentials or reviewer policy.
import assert from "node:assert/strict";
import { randomUUID } from "node:crypto";
import { rename } from "node:fs/promises";
import { canonical, desktopCalls, givenEndpoint, parse, sha, stringify } from "./endpoints.mjs";

function verifyHistory(archive, author, reviewer, workflow, secret) {
  assert.equal(archive.manifest.payload_sha256, sha(canonical(archive.payload)));
  assert.deepEqual(archive.manifest.counts, {
    workflows: 1, events: 3, operations: 3, blobs: 0, role_mapping: 2,
  });
  assert.equal(archive.manifest.identity_rebinding_required, true);
  assert.equal(archive.manifest.secrets_included, false);
  for (const value of [secret, sha(secret), "/test.key"]) {
    assert.equal(stringify(archive).includes(value), false, "credential in portable archive");
  }
  const { workflows, events, operations, role_mapping } = archive.payload;
  const [record] = workflows;
  assert.equal(record.id, workflow);
  assert.equal(record.revision, 3);
  assert.equal(record.documents.plan.revisions[0].content, "週日早診照常。\r\n晚診改至週一。\n");
  assert.equal(record.approvals.length, 1);
  assert.equal(record.approvals[0].document_id, "plan");
  assert.equal(record.approvals[0].revision, 1);
  assert.equal(record.approvals[0].principal, reviewer);
  assert.notEqual(author, reviewer);
  assert.deepEqual(events.map(e => e.principal), [author, author, reviewer]);
  assert.equal(events[2].identity_source, "local desktop reviewer binding");
  assert.deepEqual(role_mapping.find(r => r.principal === reviewer).roles, ["approve", "read"]);
  assert.ok(!role_mapping.find(r => r.principal === author).roles.includes("approve"));
  for (const [i, event] of events.entries()) {
    const op = operations.find(row => row.id === event.operation_id);
    const receipt = parse(op.result);
    assert.equal(receipt.revision, i + 1);
    assert.equal(receipt.principal, event.principal);
    assert.equal(receipt.payload_hash, sha(canonical(event.command)));
  }
}

// Recompute both payload digest and dependent data. A store that merely
// compares a manifest or trusts a role declaration cannot reject all three.
function* tampered(archive, author, reviewer) {
  for (const [error, change] of [
    ["missing_historical_role", p => {
      p.role_mapping.find(r => r.principal === reviewer).roles = ["read"];
    }],
    ["history_snapshot_mismatch", p => {
      p.workflows[0].documents.plan.revisions[0].content += "changed";
    }],
    ["independent_approval_required", p => {
      p.role_mapping.find(r => r.principal === author).roles.push("approve");
      const last = p.events[2];
      last.principal = author;
      const operation = p.operations.find(o => o.id === last.operation_id);
      operation.principal = author;
      operation.result = stringify({ ...parse(operation.result), principal: author });
      p.workflows[0].approvals[0].principal = author;
    }],
  ]) {
    const copy = parse(stringify(archive));
    change(copy.payload);
    copy.manifest.payload_sha256 = sha(canonical(copy.payload));
    yield { copy, error };
  }
}

async function receive(target, archive, author, reviewer, secret) {
  const { call } = target;
  const { namespace } = archive.manifest;
  const { workflows, events, operations } = archive.payload;
  for (const { copy, error } of tampered(archive, author, reviewer)) {
    assert.equal((await call("preflight", copy, 422)).data.error, error);
    assert.equal((await call("restore", { namespace, package: copy }, 422)).data.error, error);
    assert.deepEqual((await call("events")).data, []);
  }
  assert.equal((await call("preflight", archive)).data.valid, true);
  assert.equal((await call("restore", { namespace, package: archive })).data.valid, true);
  assert.deepEqual((await call("export")).data.payload, archive.payload);
  for (const value of [author, reviewer, secret]) await call("events", undefined, 401, value);
  for (const op of operations) {
    assert.deepEqual((await call("operations/" + op.id)).data, parse(op.result));
  }
  const approval = events.at(-1).command;
  await call("commands", approval, 403, target.writer);
  const mismatch = await call("commands", approval, 409, target.approver);
  assert.equal(mismatch.data.error, "idempotency_payload_mismatch");
  assert.deepEqual((await call("events")).data, events);

  const follow = {
    namespace, workflow_id: workflows[0].id, type: "log", operation_id: randomUUID(),
    expected_revision: 3, payload: { text: "接手後核對原始審閱者" },
  };
  const receipt = await call("commands", follow);
  assert.equal(receipt.data.revision, 4);
  assert.deepEqual(await call("commands", follow), receipt);
  const end = (await call("export")).data.payload;
  assert.equal(end.events.length, 4);
  assert.deepEqual(end.events.slice(0, 3), events);
  assert.equal(end.events.at(-1).principal, receipt.data.principal);
  assert.ok(![author, reviewer].includes(receipt.data.principal));
  assert.deepEqual(end.workflows[0].approvals, workflows[0].approvals);
}

export async function thenReviewTransfers(adapter, receivers, root, data, grant, credential) {
  const { workspace, product, workflow, subject_id, grant: { namespace } } = grant;
  const archive = desktopCalls(adapter, data, product, namespace)("export");
  verifyHistory(archive, workspace, subject_id, workflow, credential);
  await rename(data, data + ".offline");
  assert.equal(receivers.length, 2);
  for (const [index, executable] of receivers.entries()) {
    const target = await givenEndpoint(executable, root, "to" + index, product, namespace);
    try {
      await receive(target, archive, workspace, subject_id, credential);
      console.log("PASS DT-09 native reviewer, forged histories, rebind and resume ->", executable);
    } finally { await target.stop(); }
  }
}
