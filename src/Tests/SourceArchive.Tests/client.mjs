import test, { afterEach } from "node:test";
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { buildCommandEnvelope, postQuery, executeCommandWithReconciliation,
  assertSameReplicaRef, verifyReconstructedManifest } from "../../Frontend/Web/src/external-sources/archive/sourceReplicaClient.js";

const projectId = "test-project";
const ref = { store_id:"local", namespace:"personal", project_id:projectId };
const ids = { source_id:"source", workflow_id:"work", source_revision:"rev-1" };
const envelope = buildCommandEnvelope(projectId, "replica.activate", {...ids,manifest_hash:"sha256:"+"3".repeat(64)}, "op-1", 1);
const savedFetch = globalThis.fetch;
afterEach(() => { globalThis.fetch = savedFetch; });

test("Empty project scope, a missing identity and a changed source revision fail closed", async () => {
  globalThis.fetch = async () => Response.json({});
  await assert.rejects(() => postQuery({ projectId, query:"replica.list", payload:{limit:5,cursor:null} }));
  const target = {sourceId:"source",workflowId:"work",sourceRevision:"rev-1"};
  assert.throws(() => assertSameReplicaRef({...ids,source_revision:"rev-2"},target));
  assert.throws(() => assertSameReplicaRef({source_revision:"rev-1"},target));
});

test("Unidentifiable command response followed by an unknown operation stays unknown", async () => {
  const calls = [];
  globalThis.fetch = async url => {
    calls.push(url);
    return Response.json(url.endsWith("/commands") ? {} : {project_ref:ref, operation_id:"op-1",outcome:"unknown"});
  };
  const result = await executeCommandWithReconciliation({projectId,envelope});
  assert.equal(result.outcome, "unknown");
  assert.deepEqual(calls, ["/api/local/source-replica/commands","/api/local/source-replica/queries"]);
});

test("Saved receipt for a different version or command cannot complete activation", async () => {
  const receipt = {project_ref:ref, accepted:true, operation_id:"op-1",command:"replica.activate", request_digest:"sha256:"+"4".repeat(64),
    expected_revision:1, revision:2, error:null, ...ids, source_revision:"other"};
  globalThis.fetch = async () => Response.json({project_ref:ref, operation_id:"op-1",outcome:"accepted",receipt});
  assert.equal((await executeCommandWithReconciliation({projectId,envelope,checkOperationFirst:true})).outcome, "unknown");
});

test("Recovery rejects a receipt for a different manifest with the same operation and version IDs", async () => {
  const receipt = {project_ref:ref, accepted:true, operation_id:"op-1",command:"replica.activate",
    request_digest:"sha256:"+"4".repeat(64), expected_revision:1, revision:2, error:null, ...ids};
  globalThis.fetch = async url => Response.json(url === "/api/local/access" ? {owner:"local-owner",actorRef:{subject_id:"local",kind:"human",binding_id:"planner"},canPlan:true} :
    {project_ref:ref, operation_id:"op-1",outcome:"accepted",receipt});
  assert.equal((await executeCommandWithReconciliation({projectId,envelope,checkOperationFirst:true})).outcome, "unknown");
});

test("Rebuild the published manifest from exact metadata and ordered files", async () => {
  const hash = data => "sha256:" + createHash("sha256").update(data).digest("hex");
  const expectedFile = {mode:"100644",path:"note.txt",sha256:hash("alpha\n"),size:6};
  const metadata = {source:{id:"source"}, workflow:{id:"work",status:"active",title:"Work"}};
  // These keys are explicitly ordered per the canonical contract; no production serializer computes the oracle.
  const manifest_hash = hash(JSON.stringify({files:[expectedFile],...metadata}));
  const readResult = {project_ref:ref,metadata,file_count:1,total_bytes:6,manifest_hash};
  assert.equal((await verifyReconstructedManifest({readResult,manifestFiles:[expectedFile]})).verified,true);
  for (const delta of [{file_count:2},{total_bytes:7},{manifest_hash:hash("tampered")}]) {
    assert.equal((await verifyReconstructedManifest({readResult:{...readResult,...delta},manifestFiles:[expectedFile]})).verified,false);
  }
});
