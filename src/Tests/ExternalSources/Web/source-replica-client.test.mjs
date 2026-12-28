import test, { afterEach } from "node:test";
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { buildCommandEnvelope, postQuery, executeCommandWithReconciliation,
  assertSameReplicaRef, verifyReconstructedManifest } from "../../../Frontend/Web/src/external-sources/archive/sourceReplicaClient.js";

const projectId = "test-project";
const ref = { store_id:"local", namespace:"personal", project_id:projectId };
const ids = { source_id:"source", workflow_id:"work", source_revision:"rev-1" };
const envelope = buildCommandEnvelope(projectId, "replica.activate", {...ids,manifest_hash:"sha256:"+"3".repeat(64)}, "op-1", 1);
const savedFetch = globalThis.fetch;
afterEach(() => { globalThis.fetch = savedFetch; });

test("Empty project scope, a missing identity and a changed source revision fail closed", async () => {
  const selection = givenSelectedReplica();
  const different = givenDifferentRevision();
  const anonymous = givenRevisionWithoutIdentity();
  givenServerResponse({});

  const unscoped = whenListingReplicas();
  const changed = whenComparingRevision(selection, different);
  const incomplete = whenComparingRevision(selection, anonymous);

  await thenUnscopedQueryIsRejected(unscoped);
  thenSelectionIsRejected(changed);
  thenSelectionIsRejected(incomplete);
});

test("Unidentifiable command response followed by an unknown operation stays unknown", async () => {
  const calls = givenLostReplyAndUnknownOperation();

  const result = await whenActivatingReplica();

  thenOutcomeIsUnknown(result);
  thenOnlyTheInitialCommandAndLookupWereSent(calls);
});

test("Saved receipt for a different version or command cannot complete activation", async () => {
  givenRecoveredReceipt({ source_revision: "other" });

  const result = await whenRecoveringActivation();

  thenOutcomeIsUnknown(result);
});

test("Recovery rejects a receipt for a different manifest with the same operation and version IDs", async () => {
  givenRecoveredReceipt({}, { confirmAccess: true });

  const result = await whenRecoveringActivation();

  thenOutcomeIsUnknown(result);
});

test("Rebuild the published manifest from exact metadata and ordered files", async () => {
  const replica = givenPublishedFile("note.txt", "alpha\n");

  const verified = await whenRebuildingManifest(replica);
  thenVerificationIs(verified, true);

  for (const change of givenChangedFileCountSizeOrDigest()) {
    const altered = await whenRebuildingManifest(replica, change);
    thenVerificationIs(altered, false);
  }
});

function givenSelectedReplica() {
  return { sourceId: "source", workflowId: "work", sourceRevision: "rev-1" };
}

function givenDifferentRevision() {
  return { ...ids, source_revision: "rev-2" };
}

function givenRevisionWithoutIdentity() {
  return { source_revision: "rev-1" };
}

function givenServerResponse(body) {
  globalThis.fetch = async () => Response.json(body);
}

function givenLostReplyAndUnknownOperation() {
  const calls = [];
  globalThis.fetch = async url => {
    calls.push(url);
    return Response.json(url.endsWith("/commands") ? {} : { project_ref: ref, operation_id: "op-1", outcome: "unknown" });
  };
  return calls;
}

function givenRecoveredReceipt(change, { confirmAccess = false } = {}) {
  const receipt = { project_ref: ref, accepted: true, operation_id: "op-1", command: "replica.activate",
    request_digest: "sha256:" + "4".repeat(64), expected_revision: 1, revision: 2, error: null, ...ids, ...change };
  const recovered = { project_ref: ref, operation_id: "op-1", outcome: "accepted", receipt };
  const access = { owner: "local-owner", actorRef: { subject_id: "local", kind: "human", binding_id: "planner" }, canPlan: true };
  globalThis.fetch = async url => Response.json(confirmAccess && url === "/api/local/access" ? access : recovered);
}

const hash = data => "sha256:" + createHash("sha256").update(data).digest("hex");

function givenPublishedFile(path, content) {
  const file = { mode: "100644", path, sha256: hash(content), size: 6 };
  const metadata = { source: { id: "source" }, workflow: { id: "work", status: "active", title: "Work" } };
  // Explicit canonical key order, independent of the production serializer.
  const manifest_hash = hash(JSON.stringify({ files: [file], ...metadata }));
  return { readResult: { project_ref: ref, metadata, file_count: 1, total_bytes: 6, manifest_hash }, manifestFiles: [file] };
}

function givenChangedFileCountSizeOrDigest() {
  return [{ file_count: 2 }, { total_bytes: 7 }, { manifest_hash: hash("tampered") }];
}

function whenListingReplicas() {
  return postQuery({ projectId, query: "replica.list", payload: { limit: 5, cursor: null } });
}

function whenComparingRevision(selection, actual) {
  try {
    assertSameReplicaRef(actual, selection);
    return null;
  } catch (error) {
    return error;
  }
}

function whenActivatingReplica() {
  return executeCommandWithReconciliation({ projectId, envelope });
}

function whenRecoveringActivation() {
  return executeCommandWithReconciliation({ projectId, envelope, checkOperationFirst: true });
}

function whenRebuildingManifest({ readResult, manifestFiles }, change = {}) {
  return verifyReconstructedManifest({ readResult: { ...readResult, ...change }, manifestFiles });
}

async function thenUnscopedQueryIsRejected(query) {
  await assert.rejects(query, { code: "project_ref_mismatch" });
}

function thenSelectionIsRejected(error) {
  assert.equal(error?.code, "replica_ref_mismatch");
}

function thenOutcomeIsUnknown(result) {
  assert.equal(result.outcome, "unknown");
}

function thenOnlyTheInitialCommandAndLookupWereSent(calls) {
  assert.deepEqual(calls, ["/api/local/source-replica/commands", "/api/local/source-replica/queries"]);
}

function thenVerificationIs(result, expected) {
  assert.equal(result.verified, expected);
}
