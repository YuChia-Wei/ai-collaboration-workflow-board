import assert from "node:assert/strict";
import {randomBytes,createHash,randomUUID} from "node:crypto";
import {mkdtemp,rm} from "node:fs/promises";
import {tmpdir} from "node:os";
import {join} from "node:path";
import {startBoard} from "../../Tooling/Local/run.mjs";
import examples from "../../BC-Contracts/Collaboration/examples.json" with {type:"json"};
import replicas from "../../BC-Contracts/SourceReplica/examples.json" with {type:"json"};

const directory=await mkdtemp(join(process.env.BOARD_TEST_SCRATCH || tmpdir(),"board-mcp-"));
const reader=randomBytes(32).toString("hex");
const binding={SubjectId:"test-reader",BindingId:"read-1",Kind:"agent",Capabilities__0:"read",
  TokenSha256:createHash("sha256").update(reader).digest("hex")};
for(const [field,value] of Object.entries(binding))process.env["Board__Collaboration__Bindings__0__"+field]=value;
const version="2025-11-25";
const headers={Accept:"application/json, text/event-stream","Content-Type":"application/json","MCP-Protocol-Version":version};
const send=(url,message,extra={})=>fetch(url+"/mcp",{method:"POST",headers:{...headers,...extra},
  body:typeof message==="string"?message:JSON.stringify(message),signal:AbortSignal.timeout(15000)});
const initialize={jsonrpc:"2.0",id:1,method:"initialize",params:{
  protocolVersion:version,capabilities:{},clientInfo:{name:"board-tests",version:"1"}}};

let board;
try{
  board=await startBoard({port:0,database:join(directory,"board.sqlite")});
  assert.equal((await send(board.backend,initialize)).status,403);
  const response=await send(board.url,initialize);
  assert.equal(response.status,200,"YARP must route /mcp to the Board API");
  async function read(res,id){
    const body=await res.text();
    assert.equal(res.status,200,body.slice(0,240));
    const data=res.headers.get("Content-Type").includes("text/event-stream")
      ? body.split(/\r?\n/).filter(line=>line.startsWith("data:")&&line.slice(5).trim()).map(line=>JSON.parse(line.slice(5))).find(x=>x.id===id)
      : JSON.parse(body);
    assert.equal(data?.id,id,body.slice(0,240));
    assert.equal(data.error,undefined,JSON.stringify(data.error));
    return data.result;
  }
  assert.equal((await read(response,1)).protocolVersion,version);
  assert.equal((await send(board.url,{jsonrpc:"2.0",method:"notifications/initialized"})).status,202);
  assert.equal((await send(board.url,initialize,{Origin:"https://wrong.invalid"})).status,403);
  assert.equal((await send(board.url,initialize,{Authorization:"Bearer unknown"})).status,401);
  let id=1;
  async function rpc(method,params,token){
    const message={jsonrpc:"2.0",id:++id,method,params};
    return read(await send(board.url,message,token?{Authorization:"Bearer "+token}:{}),message.id);
  }
  const list=async token=>(await rpc("tools/list",{},token)).tools;
  const call=(name,args,token)=>rpc("tools/call",{name,arguments:args},token);
  const tools=await list(reader);
  assert.ok(tools.some(t=>t.name==="board_project_list"));
  assert.ok(tools.every(t=>t.annotations.readOnlyHint));
  const sample=id=>structuredClone(examples.find(e=>e.id===id).value);
  const projects=await call("board_project_list",sample("P03"),reader);
  assert.equal(projects.isError,false,JSON.stringify(projects));
  assert.deepEqual(projects.structuredContent.items,[]);
  console.log("PASS MCP HTTP over YARP, anonymous and read-only discovery, project list, invalid bearer and Origin");
  const project_ref={store_id:"local",namespace:"personal",project_id:randomUUID()};
  const workflow_ref={...project_ref,record_kind:"collaboration",workflow_id:"WF-1"};
  const create={...sample("P01"),project_ref};
  const success=async(name,args,token)=>{
    const reply=await call(name,args,token);
    assert.equal(reply.isError,false,JSON.stringify(reply));
    assert.deepEqual(reply.structuredContent,JSON.parse(reply.content[0].text));
    return reply.structuredContent;
  };
  const bad=JSON.stringify({jsonrpc:"2.0",id:81,method:"tools/call",params:{name:"board_project_create",arguments:create}});
  for(const raw of ['"expected_revision":0,"expected_\\u0072evision":0','"expected_revision":-0','"expected_revision":0e0'])
    assert.equal((await send(board.url,bad.replace('"expected_revision":0',raw))).status,400);
  assert.equal((await call("board_project_create",create,reader)).isError,true);
  assert.equal((await call("board_project_list",create)).isError,true);
  assert.deepEqual((await success("board_project_list",sample("P03"))).items,[]);
  const created=await success("board_project_create",create);
  assert.equal(created.revision,1);
  assert.deepEqual(await success("board_project_create",create),created);
  const start={...sample("C01"),workflow_ref};
  const receipt=await success("board_workflow_create",start);
  assert.equal(receipt.revision,1);
  assert.deepEqual(await success("board_workflow_create",start),receipt);
  const context=sample("Q03");
  context.payload.workflow_ref=workflow_ref;
  assert.equal((await success("board_workflow_context",context,reader)).workflow.title,start.payload.title);
  const capability={...replicas.find(x=>x.id==="replica.capabilities").value,project_ref};
  assert.deepEqual((await success("source_replica_capabilities",capability,reader)).commands,[]);
  const writable=await list();
  assert.ok(writable.some(t=>t.name==="source_replica_begin"));
  assert.ok(!tools.some(t=>t.name==="source_replica_begin"));
  console.log("PASS strict wire input, project and workflow replay, collaboration and replica grants");
}finally{
  await board?.stop();
  await rm(directory,{recursive:true,force:true});
}
