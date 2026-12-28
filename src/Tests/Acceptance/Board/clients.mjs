import assert from "node:assert/strict";
import {spawnSync} from "node:child_process";
import {fileURLToPath} from "node:url";
import {randomBytes, createHash} from "node:crypto";
import {mkdir,mkdtemp,rm} from "node:fs/promises";
import {tmpdir} from "node:os";
import {join} from "node:path";
import {startBoard} from "../../../Tooling/Local/run.mjs";
import {createMcpServer} from "../../../Clients/WorkflowBoard.Mcp/main.mjs";
import {createRemoteCollaborationClient} from "../../../Clients/WorkflowBoard.Cli/client.mjs";
import examples from "../../../BC-Contracts/Collaboration/examples.json" with {type:"json"};
import wireVectors from "../../../BC-Contracts/Collaboration/vectors.json" with {type:"json"};
import sourceExamples from "../../../BC-Contracts/SourceReplica/examples.json" with {type:"json"};

const scratch=process.env.BOARD_BROWSER_SCRATCH||tmpdir();
await mkdir(scratch,{recursive:true});
const fixture=await mkdtemp(join(scratch,"client-contract-"));
const reader=randomBytes(32).toString("hex");
const credentials={TokenSha256:createHash("sha256").update(reader).digest("hex"),SubjectId:"reader",
  BindingId:"reader-session",Kind:"agent",Capabilities__0:"read"};
const prior=new Map();
for(const [field,value] of Object.entries(credentials)){
  const key="Board__Collaboration__Bindings__0__"+field;
  prior.set(key,process.env[key]); process.env[key]=value;
}
let board;
try{
  board=await startBoard({port:0,database:join(fixture,"board.sqlite")});
  const project=crypto.randomUUID(), project_ref={store_id:"local",namespace:"personal",project_id:project};
  async function session(options={}){
    const handle=createMcpServer({endpoint:board.url,project,...options});
    let id=0;
    const call=(method,params)=>handle({jsonrpc:"2.0",id:++id,method,params});
    await call("initialize",{protocolVersion:"2025-11-25",capabilities:{},clientInfo:{name:"contract-test",version:"1"}});
    await handle({jsonrpc:"2.0",method:"notifications/initialized"});
    return call;
  }
  const create={...examples.find(x=>x.value.command==="project.create").value,project_ref};
  // Send raw bytes through stdio: object fixtures would erase duplicate keys and exponents.
  const call=JSON.stringify({jsonrpc:"2.0",id:2,method:"tools/call",params:{name:"board_project_create",arguments:create}});
  const malformed=['"expected_revision":0,"expected_\\u0072evision":0','"expected_revision":0e0','"expected_revision":-0']
    .map(token=>call.replace('"expected_revision":0',token));
  for (const {json} of wireVectors.invalid)
    malformed.push(call.replace('"expected_revision":0','"expected_revision":'+json));
  const child=spawnSync(process.execPath,[fileURLToPath(new URL("../../../Clients/WorkflowBoard.Mcp/main.mjs",import.meta.url))],{
    input:[JSON.stringify({jsonrpc:"2.0",id:1,method:"initialize",params:{protocolVersion:"2025-11-25",
      capabilities:{},clientInfo:{name:"stdio",version:"1"}}}),
      JSON.stringify({jsonrpc:"2.0",method:"notifications/initialized"}),...malformed,
      JSON.stringify({jsonrpc:"2.0",id:3,method:"tools/list",params:{}})].join("\n")+"\n",
    env:{...process.env,BOARD_ENDPOINT:board.url,BOARD_PROJECT_ID:project},encoding:"utf8",timeout:30000
  });
  assert.equal(child.status,0,child.stderr);
  const replies=child.stdout.trim().split(/\r?\n/).map(line=>JSON.parse(line));
  assert.deepEqual(replies.slice(1,-1).map(x=>x.error?.code),malformed.map(()=>-32700));
  assert.ok(replies.at(-1).result.tools.some(t=>t.name==="board_project_create"));
  assert.equal((await fetch(board.url+"/api/local/products/"+project)).status,404);
  const unscoped=await session({project:null});
  assert.deepEqual((await unscoped("tools/list",{})).result.tools.map(t=>t.name),["board_project_list"]);
  const planner=await session();
  assert.ok((await planner("tools/list",{})).result.tools.some(t=>t.name==="board_project_create"));
  const created=await planner("tools/call",{name:"board_project_create",arguments:create});
  assert.equal(created.result.isError,false,JSON.stringify(created));
  assert.equal(created.result.structuredContent.revision,1);

  const unauthenticated=await session({token:randomBytes(32).toString("hex")});
  const refused=await unauthenticated("tools/call",{name:"board_project_create",arguments:create});
  assert.deepEqual(JSON.parse(refused.result.content[0].text),{error:"signin_required",category:"unauthenticated",details:{}});
  assert.equal(refused.result.isError,true);
  const listRefused=await unauthenticated("tools/list",{});
  assert.deepEqual(listRefused.error.data,refused.result.structuredContent);
  const read=await session({token:reader});
  const tools=(await read("tools/list",{})).result.tools;
  assert.ok(tools.some(t=>t.name==="board_workflow_context"));
  assert.ok(tools.some(t=>t.name==="source_replica_board"));
  assert.ok(tools.every(t=>t.annotations.readOnlyHint));
  assert.equal((await read("tools/call",{name:"board_project_create",arguments:create})).result.structuredContent.category,"forbidden");
  assert.equal((await read("tools/call",{name:"unknown_tool",arguments:{}})).error.code,-32602);

  // Limit one real capability response to exercise service-side capability selection.
  const restricted=await session({fetcher:async(url,init)=>{
    const response=await fetch(url,init);
    if(init.body && JSON.parse(init.body).query==="replica.capabilities"){
      const data=await response.json();
      return Response.json({...data,queries:["replica.list"],commands:[]});
    }
    return response;
  }});
  assert.deepEqual((await restricted("tools/list",{})).result.tools.map(t=>t.name).filter(name=>name.startsWith("source_")),["source_replica_list"]);
  assert.equal((await planner("tools/call",{name:"board_project_read",arguments:{
    service_contract_version:"workflow-board/collaboration/2",schema_version:"2.0",query:"project.read",payload:{project_ref,unexpected:true}
  }})).error.code,-32602);

  const begin={...sourceExamples.find(x=>x.id==="replica.begin").value,project_ref};
  const trace=[];
  let changeDigest=true, refuseLookup=false;
  const cli=createRemoteCollaborationClient({endpoint:board.url,store:"local",namespace:"personal",project,timeoutMs:15000},
    async(url,init)=>{
      const body=init.body && JSON.parse(init.body);
      if(body)trace.push(body.query??body.command);
      if(refuseLookup&&body?.query==="replica.operation.get")return Response.json(
        {error:"forbidden",category:"forbidden",details:{}},{status:403});
      const response=await fetch(url,init);
      if(changeDigest && body?.command==="replica.begin"){
        const receipt=await response.json();
        return Response.json({...receipt,request_digest:"sha256:"+"0".repeat(64)},{status:response.status});
      }
      return response;
    });
  const uncertain=await cli.submit(begin);
  assert.deepEqual(trace,["replica.operation.get","replica.begin","replica.operation.get"]);
  assert.equal(uncertain.status,"unknown");
  assert.equal(uncertain.reconciliation.data.outcome,"accepted");
  changeDigest=false; trace.length=0;
  const verified=await cli.submit(begin);
  assert.equal(verified.status,"accepted");
  assert.deepEqual(trace,["replica.operation.get","replica.begin"]);
  assert.deepEqual(verified.data,uncertain.reconciliation.data.receipt);
  trace.length=0; refuseLookup=true;
  const denied=await cli.submit(begin);
  assert.equal(denied.command_sent,false);
  assert.equal(denied.data.category,"forbidden");
  assert.deepEqual(trace,["replica.operation.get"]);
  console.log("MCP discovery, scoped permission errors and CLI digest-bound recovery passed through YARP");
} finally {
  await board?.stop();
  for(const [key,value] of prior){if(value===undefined)delete process.env[key];else process.env[key]=value;}
  await rm(fixture,{recursive:true,force:true});
}
