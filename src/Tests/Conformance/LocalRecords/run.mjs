// Exercise both transfer directions, with no access to either implementation's tables.
import assert from "node:assert/strict";
import { createHash, randomBytes, randomUUID } from "node:crypto";
import { mkdir, mkdtemp, realpath, rename, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { parseArgs } from "node:util";
import { launchApi } from "../../../Tooling/Local/run.mjs";

const { values } = parseArgs({ options: { api: {type:"string"}, reference: {type:"string"} } });
if (!values.api || !values.reference) throw new Error("Pass --api <candidate> --reference <reference>.");
const files = await Promise.all([values.reference, values.api].map(file => realpath(file)));
assert.notEqual(files[0], files[1], "Use distinct executables");
const scratch = resolve(process.env.BOARD_TEST_SCRATCH || tmpdir());
await mkdir(scratch, { recursive:true });

const sha = bytes => createHash("sha256").update(bytes).digest("hex");
const token = () => randomBytes(32).toString("hex");
// Do not pass a portable integer through a JavaScript double.
const stringify = value => JSON.stringify(value, (_, v) => typeof v === "bigint" ? JSON.rawJSON(v.toString()) : v);
const parse = raw => JSON.parse(raw, (_, v, ctx) =>
  typeof v === "number" && !Number.isSafeInteger(v) && /^-?\d+$/.test(ctx.source) ? BigInt(ctx.source) : v);
function canonical(value) {
  if (Array.isArray(value)) return "[" + value.map(canonical).join(",") + "]";
  if (!value || typeof value !== "object") return stringify(value);
  const keys = Object.keys(value).sort((x,y) => Buffer.compare(Buffer.from(x),Buffer.from(y)));
  return "{" + keys.map(k => stringify(k) + ":" + canonical(value[k])).join(",") + "}";
}
const namespace = "demo", serial = 9007199254740993n, bytes = Buffer.from([0, 3, 255, 13, 10]);
const workflow_id = "stock";
function command(expected_revision, type, payload) {
  return {namespace,workflow_id,expected_revision,type,payload,operation_id:"o-" + expected_revision,client:"test",session:"switch"};
}

async function givenEndpoint(apiExecutable, directory, side, product) {
  const database = join(directory,side+".sqlite"), key = token(), writer = token(), approver = token();
  const env = { Board__GatewayKey:key, Board__Access:"Planner", Board__ContainerNetwork:"false",
    Logging__LogLevel__Default:"Warning", "Logging__LogLevel__Microsoft.Hosting.Lifetime":"Information" };
  for (const [name, secret, roles] of [["writer",writer,["read","write","export"]],["review",approver,["approve"]]]) {
    const prefix = "Board__WorkRecordBindings__"+name+"__";
    for (const [k,v] of Object.entries({Namespace:namespace,ProductId:product,TokenSha256:sha(secret),Principal:side+"-"+name}))
      env[prefix+k] = v;
    roles.forEach((role,i) => { env[prefix+"Roles__"+i] = role; });
  }
  const shutdown = new AbortController();
  const api = launchApi({apiExecutable,database,signal:shutdown.signal,env});
  const stop = async () => { shutdown.abort(); await api.exited; };
  try {
    const base = await api.address + "/api/local/products/" + product;
    const headers = {"X-Board-Gateway-Key":key,"Content-Type":"application/json"};
    const registered = await fetch(base,{method:"PUT",headers,signal:AbortSignal.timeout(10000),
      body:stringify({operationId:randomUUID(),expectedRevision:0,name:"交接"})});
    assert.equal(registered.status,200);
    await registered.arrayBuffer();
    async function call(route, body, expected = 200, auth = writer) {
      const res = await fetch(base+"/records/local/"+route+"?namespace="+namespace,{
        method:body === undefined ? "GET" : "POST",redirect:"error",signal:AbortSignal.timeout(15000),
        headers:{...headers,Authorization:"Bearer "+auth},body:stringify(body),
      });
      const raw = await res.text();
      assert.ok([expected].flat().includes(res.status),route+" received "+res.status+" "+raw.slice(0,240));
      return {status:res.status, data:parse(raw)};
    }
    return {call,stop,writer,approver,database};
  } catch (e) { await stop(); throw e; }
}

async function givenArchive(source) {
  const entries = [
    command(0,"create_workflow",{title:"清點 🏷",goal:"核對",authorized_scope:"測試",source:{repo:"local",commit:"v1",branch:"main"},
      policy_version:"1",template_version:"1",next_step:"查驗",next_owner:"ops",required_documents:["plan"]}),
    command(1,"add_step",{id:"A",order:1,title:"核對原件",owner_skill:"ops"}),
    command(2,"document",{action:"create",id:"plan",content:"甲\r\n乙\n",final:true}),
    command(3,"evidence",{id:"test",command:"read",result:"ok",outcome:"passed",source_commit:"v1",
      environment:{serial,"𐀀":"A","\ue000":"B"},blob_base64:bytes.toString("base64")}),
    command(4,"handoff",{next_owner:"review",next_step:"驗收",blockers:[],failures:[],limitations:[]}),
    command(5,"approve",{document_id:"plan"}),
  ];
  for (const entry of entries) {
    const auth = entry.type === "approve" ? source.approver : source.writer;
    const {data} = await source.call("commands",entry,200,auth);
    assert.equal(data.revision,entry.expected_revision+1);
    assert.equal(data.payload_hash,sha(canonical(entry)));
  }
  const {data:archive} = await source.call("export");
  assert.equal(archive.manifest.payload_sha256,sha(canonical(archive.payload)));
  assert.equal(archive.manifest.external_effects_enabled,false);
  assert.equal(archive.manifest.identity_rebinding_required,true);
  assert.equal(archive.manifest.secrets_included,false);
  assert.deepEqual(archive.manifest.counts,{workflows:1,events:6,operations:6,blobs:1,role_mapping:2});
  assert.equal(archive.payload.workflows[0].evidence.test.environment.serial,serial);
  assert.equal(archive.payload.blobs[sha(bytes)],bytes.toString("base64"));
  for (const credential of [source.writer,source.approver]) assert.ok(!stringify(archive).includes(credential));
  return archive;
}

async function thenForgeriesLeaveNoState(target, archive) {
  for (const change of [
    p => { p.workflows[0].title = "modified"; },
    p => { p.events[0].after_revision = true; },
    p => { p.operations[2].result = "{}"; },
    p => { p.role_mapping[0].roles = []; },
    p => { p.blobs[sha(bytes)] = "AA=="; },
    p => { p.events[2].client = "changed"; },
    p => { p.workflows[0].steps.A.status = "missing"; },
  ]) {
    const forged = structuredClone(archive);
    change(forged.payload);
    forged.manifest.payload_sha256 = sha(canonical(forged.payload));
    await target.call("preflight",forged,422);
    await target.call("restore",{namespace,package:forged},422);
    assert.deepEqual((await target.call("events")).data,[]);
  }
}
async function whenCompetingForAnEmptyStore(target, archive) {
  const request = {namespace,package:archive};
  await target.call("restore",request,401,token());
  await target.call("restore",request,403,target.approver);
  assert.equal((await target.call("preflight",archive)).data.valid,true);
  const attempts = await Promise.all([1,2].map(() => target.call("restore",request,[200,409])));
  assert.deepEqual(attempts.map(r=>r.status).sort(),[200,409]);
  await target.call("restore",request,409);
  assert.deepEqual((await target.call("export")).data.payload,archive.payload);
}
async function thenContinueAfterCutover(target, source, archive) {
  await source.stop();
  await rename(source.database,source.database+".offline");
  await target.call("events",undefined,401,source.writer);
  assert.deepEqual((await target.call("export")).data.payload,archive.payload);
  assert.equal((await target.call("blobs/"+sha(bytes))).data.blob_base64,bytes.toString("base64"));
  const next = command(6,"log",{text:"接手"});
  const sent = await target.call("commands",next);
  assert.equal(sent.data.revision,7);
  assert.deepEqual(await target.call("commands",next),sent);
  const {data:events} = await target.call("events");
  assert.equal(events.length,7);
  assert.equal(events.at(-1).principal,"to-writer");
  assert.equal(events[3].command.payload.environment.serial,serial);
}
for (const [from,to] of [files,files.toReversed()]) {
  const dir = await mkdtemp(join(scratch,"records-transfer-"));
  const product = randomUUID();
  let source,target;
  try {
    source = await givenEndpoint(from,dir,"from",product);
    target = await givenEndpoint(to,dir,"to",product);
    const archive = await givenArchive(source);
    await thenForgeriesLeaveNoState(target,archive);
    await whenCompetingForAnEmptyStore(target,archive);
    await thenContinueAfterCutover(target,source,archive);
    console.log("PASS portable records",from,"->",to);
  } finally {
    await Promise.allSettled([source?.stop(),target?.stop()]);
    await rm(dir,{recursive:true,force:true,maxRetries:3});
  }
}
