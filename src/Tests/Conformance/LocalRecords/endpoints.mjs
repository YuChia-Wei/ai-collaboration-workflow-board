// Test adapters shared by the portable archive and native reviewer cases.
// Calls use a private HTTP server or the desktop Workspace example.
import { spawnSync } from "node:child_process";
import assert from "node:assert/strict";
import { createHash, randomBytes, randomUUID } from "node:crypto";
import { join } from "node:path";
import { launchApi } from "../../../Tooling/Local/run.mjs";

// Never let a developer's installed bindings or database paths participate
// in an isolated conformance process.
for (const name of Object.keys(process.env)) if (/^Board__/i.test(name)) delete process.env[name];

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
async function givenEndpoint(apiExecutable, directory, side, product, namespace) {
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

function desktopCalls(adapter,database,product,namespace) {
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
  return call;
}

export { canonical, desktopCalls, givenEndpoint, parse, sha, stringify, token };
