// Exercise both transfer directions, with no access to either implementation's tables.
import { spawnSync } from "node:child_process";
import assert from "node:assert/strict";
import { createHash, randomBytes, randomUUID } from "node:crypto";
import { mkdir, mkdtemp, realpath, rename, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { parseArgs } from "node:util";
import { launchApi } from "../../../Tooling/Local/run.mjs";

const { values } = parseArgs({ options: { api: {type:"string"}, reference: {type:"string"}, desktop: {type:"string"} } });
if (!values.api || !values.reference) throw new Error("Pass --api <candidate> --reference <reference>.");
const files = await Promise.all([values.reference, values.api].map(file => realpath(file)));
assert.notEqual(files[0], files[1], "Use distinct executables");
const scratch = resolve(process.env.BOARD_TEST_SCRATCH || tmpdir());
await mkdir(scratch, { recursive:true });

const sha = bytes => createHash("sha256").update(bytes).digest("hex");
const token = () => randomBytes(32).toString("hex");
// Preserve the token as well as its numeric value. The authenticated history
// includes the original decimal spelling, exponent and negative zero.
const stringify = value => JSON.stringify(value, (_, v) => typeof v === "bigint" ? JSON.rawJSON(v.toString()) : v);
const parse = raw => JSON.parse(raw, (_, v, ctx) => {
  if (typeof v !== "number") return v;
  if (/^-?\d+$/.test(ctx.source) && !Number.isSafeInteger(v)) return BigInt(ctx.source);
  return ctx.source === JSON.stringify(v) ? v : JSON.rawJSON(ctx.source);
});
function canonical(value) {
  if (Array.isArray(value)) return "[" + value.map(canonical).join(",") + "]";
  if (!value || typeof value !== "object" || JSON.isRawJSON(value)) return stringify(value);
  const keys = Object.keys(value).sort((x,y) => Buffer.compare(Buffer.from(x),Buffer.from(y)));
  return "{" + keys.map(k => stringify(k) + ":" + canonical(value[k])).join(",") + "}";
}
const namespace = "demo", serial = 9007199254740993n, bytes = Buffer.from([0, 3, 255, 13, 10]);
const workflow_id = "stock";
const lot = 18446744073709551616n;
const readings = ["1.00", "4.50E+02", "1e2", "-0", "1.234567890123456789", "1e-8"];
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

function givenEntries() {
  return [
    command(0,"create_workflow",{title:"清點 🏷",goal:"核對",authorized_scope:"測試",source:{repo:"local",commit:"v1",branch:"main"},
      policy_version:"1",template_version:"1",next_step:"查驗",next_owner:"ops",required_documents:["plan"]}),
    command(1,"add_step",{id:"A",order:1,title:"核對原件",owner_skill:"ops"}),
    command(2,"document",{action:"create",id:"plan",content:"甲\r\n乙\n",final:true}),
    command(3,"evidence",{id:"test",command:"read",result:"ok",outcome:"passed",source_commit:"v1",
      environment:{"$serde_json::private::RawValue":"10",serial,lot,...Object.fromEntries(readings.map((s,i) => ["value"+i,JSON.rawJSON(s)])),"𐀀":"A","\ue000":"B"},blob_base64:bytes.toString("base64")}),
    command(4,"handoff",{next_owner:"review",next_step:"驗收",blockers:[],failures:[],limitations:[]}),
  ];
}

async function givenArchive(source) {
  const entries = [...givenEntries(),command(5,"approve",{document_id:"plan"})];
  for (const entry of entries) {
    const auth = entry.type === "approve" ? source.approver : source.writer;
    const {data} = await source.call("commands",entry,200,auth);
    assert.equal(data.revision,entry.expected_revision+1);
    assert.equal(data.payload_hash,sha(canonical(entry)));
  }
  const original = entries[3];
  assert.deepEqual((await source.call("commands",original)).data,(await source.call("operations/o-3")).data);
  for (const changed of [{lot:lot + 1n}, {value0:1}]) {
    const other = givenEntries()[3];
    Object.assign(other.payload.environment,changed);
    const rejected = await source.call("commands",other,409);
    assert.equal(rejected.data.error,"idempotency_payload_mismatch");
  }
  const {data:archive} = await source.call("export");
  assert.equal(archive.manifest.payload_sha256,sha(canonical(archive.payload)));
  assert.equal(archive.manifest.external_effects_enabled,false);
  assert.equal(archive.manifest.identity_rebinding_required,true);
  assert.equal(archive.manifest.secrets_included,false);
  assert.deepEqual(archive.manifest.counts,{workflows:1,events:6,operations:6,blobs:1,role_mapping:2});
  assert.equal(archive.payload.workflows[0].evidence.test.environment.serial,serial);
  thenNumbersAreExact(archive);
  assert.equal(archive.payload.blobs[sha(bytes)],bytes.toString("base64"));
  for (const credential of [source.writer,source.approver]) assert.ok(!stringify(archive).includes(credential));
  return archive;
}

function thenNumbersAreExact(archive) {
  for (const environment of [archive.payload.workflows[0].evidence.test.environment,
    archive.payload.events[3].command.payload.environment]) {
    assert.equal(environment["$serde_json::private::RawValue"],"10");
    assert.equal(environment.serial,serial);
    assert.equal(environment.lot,lot);
    assert.deepEqual(readings.map((_,i) => stringify(environment["value"+i])),readings);
  }
}

function* givenForgeries(archive) {
  for (const change of [
    p => { p.workflows[0].title = "modified"; },
    p => { p.events[0].after_revision = true; },
    p => { p.operations[2].result = "{}"; },
    p => { p.role_mapping[0].roles = []; },
    p => { p.blobs[sha(bytes)] = "AA=="; },
    p => { p.events[2].client = "changed"; },
    p => { p.workflows[0].steps.A.status = "missing"; },
  ]) {
    const forged = parse(stringify(archive));
    change(forged.payload);
    forged.manifest.payload_sha256 = sha(canonical(forged.payload));
    yield forged;
  }
}
async function thenForgeriesLeaveNoState(target, archive) {
  for (const forged of givenForgeries(archive)) {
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

// DT-09 exercises the same commands through the desktop Workspace.
// It intentionally has no way to invent a second local reviewer.
function givenWorkspace(adapter,dir,product) {
  const database = join(dir,"workspace");
  function call(action, body, expectedError) {
    const result = spawnSync(adapter,[database,product,namespace,action],{
      input:stringify(body ?? null),encoding:"utf8",timeout:30000,maxBuffer:32000000,
    });
    assert.equal(result.status,0,action+" "+(result.error||result.stderr));
    const response = parse(result.stdout);
    if (expectedError) {
      assert.equal(response.data,undefined);
      assert.match(response.error,expectedError);
    } else {
      assert.equal(response.error,undefined,action+" "+response.error);
      assert.ok(Object.hasOwn(response,"data"));
    }
    return response.data;
  }
  assert.equal(call("create").accepted,true);
  return {call,database,stop:async()=>{}};
}

async function thenDesktopContinues(reference, desktop, archive) {
  for (const forged of givenForgeries(archive)) {
    desktop.call("preflight",forged,/./);
    desktop.call("restore",forged,/./);
    assert.deepEqual(desktop.call("export").payload.events,[]);
  }
  const info = desktop.call("preflight",archive);
  assert.deepEqual(info.manifest,archive.manifest);
  assert.equal(info.empty,true);
  assert.equal(info.originals.includes(info.principal),false);
  const restored = desktop.call("restore",archive);
  assert.equal(restored.accepted,true);
  assert.equal(restored.cutoff_seq,6);
  assert.deepEqual(desktop.call("recover"),[restored]);
  desktop.call("restore",archive,/restore_requires_new_store/);
  await reference.stop();
  await rename(reference.database,reference.database+".offline");
  assert.deepEqual(desktop.call("export").payload,archive.payload);
  desktop.call("command",command(6,"approve",{document_id:"plan"}),/forbidden/);
  const update = command(6,"log",{text:"桌面已接手"});
  const receipt = desktop.call("command",update);
  assert.equal(receipt.principal,info.principal);
  assert.equal(receipt.revision,7);
  assert.deepEqual(desktop.call("command",update),receipt);
  const payload = desktop.call("export").payload;
  assert.equal(payload.events.length,7);
  assert.deepEqual(payload.events.slice(0,6),archive.payload.events);
  assert.equal(payload.blobs[sha(bytes)],bytes.toString("base64"));
  assert.equal(payload.workflows[0].documents.plan.revisions[0].content,"甲\r\n乙\n");
  assert.equal(payload.events[3].command.payload.environment.serial,serial);
}

if (values.desktop) {
  const adapter = await realpath(values.desktop);
  assert.ok(!files.includes(adapter));
  for (const fromDesktop of [false,true]) {
    const dir = await mkdtemp(join(scratch,"records-desktop-"));
    const product = randomUUID();
    let reference;
    try {
      reference = await givenEndpoint(files[0],dir,fromDesktop ? "to" : "from",product);
      const desktop = givenWorkspace(adapter,dir,product);
      if (fromDesktop) {
        for (const entry of [...givenEntries(),command(5,"log",{text:"桌面封存前核對"})]) {
          const receipt = desktop.call("command",entry);
          assert.equal(receipt.payload_hash,sha(canonical(entry)));
          assert.equal(receipt.revision,entry.expected_revision+1);
        }
        const archive = desktop.call("export");
        thenNumbersAreExact(archive);
        assert.equal(archive.manifest.payload_sha256,sha(canonical(archive.payload)));
        assert.equal(archive.payload.events[3].command.payload.environment.serial,serial);
        await thenForgeriesLeaveNoState(reference,archive);
        await whenCompetingForAnEmptyStore(reference,archive);
        // The desktop has no bearer. Its public principal must never authorize a request.
        const principal = archive.payload.events[0].principal;
        assert.match(principal,/^desktop-[0-9a-f-]+$/);
        await thenContinueAfterCutover(reference,{...desktop,writer:principal},archive);
        console.log("PASS DT-09 desktop workspace -> reference");
      } else {
        const archive = await givenArchive(reference);
        await thenDesktopContinues(reference,desktop,archive);
        console.log("PASS DT-09 reference -> desktop workspace");
      }
    } finally {
      await Promise.allSettled([reference?.stop()]);
      await rm(dir,{recursive:true,force:true,maxRetries:3});
    }
  }
}
