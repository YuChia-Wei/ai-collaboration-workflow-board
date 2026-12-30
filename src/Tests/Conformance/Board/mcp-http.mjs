import assert from "node:assert/strict";
import {randomBytes,createHash,randomUUID} from "node:crypto";
import {mkdtemp,rm,writeFile} from "node:fs/promises";
import {spawnSync} from "node:child_process";
import {tmpdir} from "node:os";
import {join} from "node:path";
import {productTools} from "../../../Clients/WorkflowBoard.Cli/product-tools.mjs";
import examples from "../../../BC-Contracts/Collaboration/examples.json" with {type:"json"};
import handoff from "../WorkflowCollaboration/handoff.json" with {type:"json"};
import replicas from "../../../BC-Contracts/SourceReplica/examples.json" with {type:"json"};
import {Client,StreamableHTTPClientTransport} from "@modelcontextprotocol/client";
import {StdioClientTransport} from "@modelcontextprotocol/client/stdio";
import {fileURLToPath} from "node:url";

export async function verifyMcp(startBoard, { blockReceiptWrites }) {
  const directory=await mkdtemp(join(process.env.BOARD_TEST_SCRATCH || tmpdir(),"board-mcp-"));
  function grant(index,subject,rights){
    const token=randomBytes(32).toString("hex");
    const prefix="Board__Collaboration__Bindings__"+index+"__";
    const binding={SubjectId:subject,BindingId:"grant-"+subject,Kind:"agent",
      TokenSha256:createHash("sha256").update(token).digest("hex")};
    for(const [field,value] of Object.entries(binding))process.env[prefix+field]=value;
    rights.forEach((right,i)=>process.env[prefix+"Capabilities__"+i]=right);
    return token;
  }
  const reader=grant(0,"test-reader",["read"]);
  assert.equal(handoff.scenario, "workflow/task-handoff/v1");
  assert.notEqual(handoff.reporter, handoff.successor);
  const alice=grant(1,handoff.reporter,["read","execute"]);
  const bob=grant(2,handoff.successor,["read","execute"]);
  const version="2025-11-25";
  const headers={Accept:"application/json, text/event-stream","Content-Type":"application/json","MCP-Protocol-Version":version};
  const send=(url,message,extra={})=>fetch(url+"/mcp",{method:"POST",headers:{...headers,...extra},
    body:typeof message==="string"?message:JSON.stringify(message),signal:AbortSignal.timeout(15000)});
  const initialize={jsonrpc:"2.0",id:1,method:"initialize",params:{
    protocolVersion:version,capabilities:{},clientInfo:{name:"board-tests",version:"1"}}};

  async function whenCreatingThroughBothEntrypoints(url,call,create) {
    const http=await fetch(url+"/api/local/collaboration/commands",{
      method:"POST",headers:{"Content-Type":"application/json"},body:JSON.stringify(create),
      signal:AbortSignal.timeout(15000)
    });
    const mcp=await call("board_project_create",create);
    return {status:http.status,body:await http.json(),mcp};
  }

  function thenBothReportStorageUnavailable({status,body,mcp}) {
    assert.equal(status,503);
    assert.equal(mcp.isError,true);
    for(const result of [body,mcp.structuredContent]){
      assert.equal(result.error,"storage_unavailable");
      assert.equal(result.category,"unavailable");
    }
  }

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
    assert.equal((await read(await send(board.url,initialize,{Origin:board.url}),1)).protocolVersion,version);
    assert.equal((await send(board.url,initialize,{Origin:board.backend})).status,403);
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
    const exercised=new Set();
    const success=async(name,args,token)=>{
      const reply=await call(name,args,token);
      assert.equal(reply.isError,false,JSON.stringify(reply));
      assert.deepEqual(reply.structuredContent,JSON.parse(reply.content[0].text));
      exercised.add(name);
      return reply.structuredContent;
    };
    const bad=JSON.stringify({jsonrpc:"2.0",id:81,method:"tools/call",params:{name:"board_project_create",arguments:create}});
    for(const raw of ['"expected_revision":0,"expected_\\u0072evision":0','"expected_revision":-0','"expected_revision":0e0'])
      assert.equal((await send(board.url,bad.replace('"expected_revision":0',raw))).status,400);
    assert.equal((await call("board_project_create",create,reader)).isError,true);
    assert.equal((await call("board_project_list",create)).isError,true);
    assert.deepEqual((await success("board_project_list",sample("P03"))).items,[]);
    const resumeReceiptWrites = blockReceiptWrites(join(directory,"board.sqlite"));
    try {
      const failures=await whenCreatingThroughBothEntrypoints(board.url,call,create);
      thenBothReportStorageUnavailable(failures);
      assert.deepEqual((await success("board_project_list",sample("P03"))).items,[]);
    } finally { resumeReceiptWrites(); }
    const created=await success("board_project_create",create);
    assert.equal(created.revision,1);
    assert.deepEqual(await success("board_project_create",create),created);
    console.log("PASS HTTP and MCP report unavailable receipt storage, roll back the product and allow one retry");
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

    const product={project_id:project_ref.project_id};
    const change=(expected_revision,data)=>({...product,operation_id:randomUUID(),expected_revision,data});
    const backlog=()=>success("board_backlog_read",product,reader);
    const sprintId=randomUUID(),itemId=randomUUID();
    const sprint=change(0,{sprintId,name:"Sprint 1",startDate:"2026-12-14"});
    assert.equal((await call("board_sprint_create",sprint,reader)).isError,true);
    assert.equal((await backlog()).calendarRevision,0);
    const scheduled=await success("board_sprint_create",sprint);
    assert.equal(scheduled.revision,1);
    assert.deepEqual(await success("board_sprint_create",sprint),scheduled);
    const card=change(0,{itemId,kind:"Epic",title:"Local MCP",sprintId});
    assert.equal((await call("board_backlog_create",{...card,actor:"spoof"})).isError,true);
    const saved=await success("board_backlog_create",card);
    assert.equal(saved.revision,1);
    assert.deepEqual(await success("board_backlog_operation_get",{...product,operation_id:card.operation_id},reader),saved);
    const stale=await call("board_backlog_create",change(0,{...card.data,itemId:randomUUID()}));
    assert.equal(stale.isError,true);
    const first=await backlog();
    assert.equal(first.items.length,1);
    assert.equal(first.items[0].sprintId,sprintId);
    const edit={itemId,title:"Edited",description:"",relatedStoryId:null,expectedBehavior:"",actualBehavior:""};
    await success("board_backlog_edit",change(1,edit));
    assert.equal((await backlog()).items[0].sprintId,sprintId);
    await success("board_backlog_edit",change(2,{...edit,sprintId:null}));
    await success("board_sprint_reschedule",change(1,{sprintId,startDate:"2026-12-21",durationWeeks:1,startWeekday:1,includeFollowing:false}));
    const current=await backlog();
    assert.deepEqual([current.revision,current.calendarRevision],[3,2]);
    assert.equal(current.items[0].sprintId,null);
    assert.equal(current.sprints[0].startDate,"2026-12-21");
    assert.ok(!tools.some(t=>t.name==="board_backlog_create"));
    const createSchema=writable.find(t=>t.name==="board_backlog_create").inputSchema;
    assert.ok(createSchema.properties.data.properties.itemId);
    assert.deepEqual(createSchema.required.sort(),["data","expected_revision","operation_id","project_id"]);
    console.log("PASS Scrum and Sprint revisions, scoped receipts, replay, denied and stale commands");

    const ref={source:"native",item_id:itemId,source_version:current.items[0].sourceVersion};
    const link={...product,workflow_id:"WF-1",operation_id:"link-1",expected_revision:1,pbis:[ref]};
    const planning=()=>success("board_planning_read",product,reader);
    assert.equal((await call("board_workflow_link",link,reader)).isError,true);
    const staleLink=await call("board_workflow_link",{...link,operation_id:"link-stale",pbis:[{...ref,source_version:"stale"}]});
    assert.equal(staleLink.isError,true);
    assert.equal(staleLink.structuredContent.failure.error,"pbi_version_conflict");
    assert.equal((await planning()).workflows[0].pbis.length,0);
    const linked=await success("board_workflow_link",link);
    assert.deepEqual(await success("board_workflow_link",link),linked);
    assert.equal(linked.revision,2);
    assert.equal((await planning()).workflows[0].pbis[0].title,"Edited");
    const op=sample("Q06");
    op.payload={workflow_ref,operation_id:link.operation_id};
    assert.deepEqual((await success("board_operation_get",op,reader)).receipt,linked);
    await success("board_workflow_unlink",{...link,expected_revision:2,operation_id:"unlink-1"});
    assert.equal((await planning()).workflows[0].pbis.length,0);
    await success("board_workflow_create_with_pbis",{...link,workflow_id:"WF-2",operation_id:"create-with-link",
      expected_revision:0,title:"Linked",goal:"Preserve selected version"});
    assert.equal((await planning()).workflows.find(w=>w.workflow_id==="WF-2").pbis[0].source_version,ref.source_version);
    console.log("PASS PBI selection, stale refusal, receipt lookup, link, unlink and creation");

    const delivery=(expected_revision,payload)=>({...product,operation_id:randomUUID(),expected_revision,payload});
    const environment=delivery(0,{environment_id:"qa",name:"QA",purpose:"Check",retired:false});
    assert.equal((await call("board_delivery_environment",environment,reader)).isError,true);
    assert.equal((await success("board_delivery_read",product,reader)).revision,0);
    const registered=await success("board_delivery_environment",environment);
    assert.deepEqual(await success("board_delivery_environment",environment),registered);
    assert.deepEqual(await success("board_delivery_operation_get",{...product,operation_id:environment.operation_id},reader),registered);
    const recipient="clinic",artifact="v1",handoff_id="h1",evidence_kind="acceptance";
    const scope=[{item_id:itemId,outcome:"available",included:true,coverage:"full"}];
    await success("board_delivery_policy",delivery(1,{primary_environment_id:"qa",recipient,evidence_kind}));
    await success("board_delivery_applicability",delivery(2,{item_id:itemId,deployable:true}));
    await success("board_delivery_draft",delivery(3,{handoff_id,artifact,recipient,scope}));
    await success("board_delivery_record",delivery(4,{handoff_id,artifact,recipient,evidence_kind,
      evidence:"receipt 1",occurred_at:"2026-12-01T01:00:00.000Z"}));
    const attempt=delivery(5,{attempt_id:"a1",environment_id:"qa",artifact,mode:"deploy",previous_id:null,
      result:"succeeded",evidence:"log 1",occurred_at:"2026-12-01T01:01:00.000Z",scope,handoff_id});
    await success("board_delivery_attempt",attempt);
    const milestones=()=>success("board_delivery_milestones",{...product,recipient,environment:"qa"},reader);
    const pending=await milestones();
    assert.deepEqual(pending.delivered,[itemId]);
    assert.deepEqual(pending.deployed,[]);
    assert.equal(pending.awaiting_observation,true);
    await success("board_delivery_observe",delivery(6,{observation_id:"o1",environment_id:"qa",artifact,
      evidence:"version page",occurred_at:"2026-12-01T01:02:00.000Z"}));
    assert.deepEqual((await milestones()).deployed,[itemId]);
    assert.equal((await call("board_delivery_read",{project_id:randomUUID()},reader)).structuredContent.error,"product_not_found");
    assert.equal((await call("board_delivery_item",{...product,item_id:randomUUID()},reader)).structuredContent.error,"delivery_item_not_found");
    assert.equal((await call("board_delivery_environment",{...environment,payload:null})).structuredContent.error,"invalid_json");
    const detail=await success("board_delivery_item",{...product,item_id:itemId},reader);
    assert.equal(detail.deployed,true);
    assert.equal(detail.attempts[0].handoff_id,handoff_id);
    assert.equal((await backlog()).revision,3);
    console.log("PASS delivery evidence, handoff, deployment attempts and independent observation");

    const httpClient=new Client({name:"board-http-test",version:"1"});
    const stdioClient=new Client({name:"board-stdio-test",version:"1"});
    try{
      await httpClient.connect(new StreamableHTTPClientTransport(new URL("/mcp?group=backlog",board.url)));
      const scoped=(await httpClient.listTools()).tools;
      assert.ok(scoped.some(t=>t.name==="board_sprint_create"));
      assert.ok(scoped.every(t=>/^board_(sprint|backlog)_/.test(t.name)));
      const wrongGroup=await httpClient.callTool({name:"board_delivery_read",arguments:product});
      assert.equal(wrongGroup.isError,true);
      await stdioClient.connect(new StdioClientTransport({command:process.execPath,
        args:[fileURLToPath(new URL("../../../Clients/WorkflowBoard.Mcp/main.mjs",import.meta.url))],
        env:{...process.env,BOARD_ENDPOINT:board.url,BOARD_PROJECT_ID:product.project_id}}));
      const offered=(await stdioClient.listTools()).tools;
      assert.deepEqual(offered.map(t=>t.name).sort(),writable.map(t=>t.name).sort());
      const operation=change(3,{itemId:randomUUID(),title:"from stdio",kind:"Epic"});
      const submit={name:"board_backlog_create",arguments:operation};
      const fromStdio=await stdioClient.callTool(submit);
      assert.equal(fromStdio.structuredContent.revision,4);
      assert.deepEqual((await httpClient.callTool(submit)).structuredContent,fromStdio.structuredContent);
      assert.equal((await backlog()).items.length,2);
      await assert.rejects(stdioClient.callTool({name:"board_backlog_read",arguments:{project_id:randomUUID()}}));
      const deliveryRead=await stdioClient.callTool({name:"board_delivery_read",arguments:product});
      assert.equal(deliveryRead.structuredContent.revision,7);
    }finally{
      await stdioClient.close();
      await httpClient.close();
    }
    console.log("PASS official SDK HTTP groups, stdio project boundary and shared receipt");

    async function cli(name,args,token,exit=0){
      const path=join(directory,"arguments.json");
      if(name)await writeFile(path,JSON.stringify(args));
      const command=name?["tool","--name",name,"--file",path]:["tools"];
      const result=spawnSync(process.execPath,[fileURLToPath(new URL("../../../Clients/WorkflowBoard.Cli/main.mjs",import.meta.url)),
        ...command,"--project",product.project_id,"--endpoint",board.url,"--json"],{encoding:"utf8",
        windowsHide:true,timeout:20000,env:{...process.env,WORKFLOW_BOARD_TOKEN:token}});
      assert.equal(result.status,exit,result.stderr+result.stdout.slice(0,300));
      return JSON.parse(result.stdout);
    }
    const readCatalog=await cli(null,null,reader);
    assert.ok(readCatalog.data.some(t=>t.name==="board_backlog_read"));
    assert.ok(readCatalog.data.every(t=>t.annotations.readOnlyHint));
    assert.equal((await cli("board_delivery_read",product,reader)).data.revision,7);
    assert.equal((await cli("board_planning_read",{project_id:randomUUID()},reader,2)).error.code,"invalid_project_scope");
    const reorder={...change(4,{itemId,beforeId:null}),operation_id:"ABCDEF01-1234-4321-ABCD-0123456789AB"};
    const moved=await cli("board_backlog_move",reorder);
    assert.equal(moved.status,"accepted");
    assert.deepEqual(await success("board_backlog_move",reorder),moved.data);
    assert.deepEqual((await cli("board_workflow_link",link)).data,linked);
    assert.deepEqual((await cli("board_delivery_environment",environment)).data,registered);
    const alteredReceipt=async(name,args,from,to)=>{
      const substitute=async(input,init)=>{
        const response=await fetch(input,init);
        if(!response.ok || response.status===202) return response;
        const body=await response.text();
        return new Response(body.replaceAll(from,to),{headers:{"Content-Type":response.headers.get("Content-Type")}});
      };
      await assert.rejects(productTools({project:product.project_id,endpoint:board.url},
        {name,arguments:args},substitute),/invalid_receipt/);
    };
    await alteredReceipt("board_backlog_move",reorder,product.project_id,randomUUID());
    await alteredReceipt("board_workflow_link",link,link.workflow_id,"WF-2");
    await alteredReceipt("board_delivery_environment",environment,environment.operation_id,randomUUID());
    assert.equal((await cli("board_backlog_move",reorder,reader,2)).error.code,"unknown_or_forbidden_tool");
    console.log("PASS CLI tool selection, scoped read, write and HTTP replay");

    const story={itemId:randomUUID(),title:"Reserve a slot",featureId:randomUUID(),featureTitle:"Schedule",
      epicId:randomUUID(),epicTitle:"Bookings",sprintId};
    const hierarchy=change(5,story);
    const added=await success("board_backlog_create_story_with_parents",hierarchy);
    assert.deepEqual(await success("board_backlog_create_story_with_parents",hierarchy),added);
    const flow=structuredClone(current.flows.Epic);
    flow.states.find(s=>s.id==="active").label="In development";
    await success("board_backlog_configure_flow",change(6,{kind:"Epic",flow}));
    await success("board_backlog_transition",change(7,{itemId:story.epicId,toState:"active"}));
    await success("board_sprint_configure",change(2,{durationWeeks:3,startWeekday:3}));
    const result=await backlog();
    assert.deepEqual([result.revision,result.calendarRevision,result.items.length],[8,3,5]);
    assert.equal(result.items.find(i=>i.id===story.itemId).parentId,story.featureId);
    assert.equal(result.items.find(i=>i.id===story.featureId).parentId,story.epicId);
    assert.equal(result.items.find(i=>i.id===story.epicId).history.at(-1).to.label,"In development");
    const native=(await cli(null,null)).data;
    assert.equal(native.length,26);
    assert.deepEqual(native.filter(t=>!exercised.has(t.name)).map(t=>t.name),[]);
    console.log("PASS all 26 product tools, including atomic story creation, flow transitions and calendar defaults");

    const executeTools=await list(alice);
    assert.ok(executeTools.some(t=>t.name==="board_task_claim"));
    assert.ok(!executeTools.some(t=>["board_delivery_record","board_plan_revise","board_decision_resolve"].includes(t.name)));
    const command=(id,expected_revision)=>({...sample(id),workflow_ref,expected_revision});
    async function readTaskFromSummary(revision, token) {
      const snapshot = await success("board_workflow_context", context, token);
      assert.equal(snapshot.revision, revision);
      const summary = snapshot.tasks.items.find(t => t.id === "T1");
      const read = sample("Q07");
      Object.assign(read.payload, { workflow_ref, at_revision: revision, definition_revision: summary.definition_revision });
      const task = await success("board_task_read", read, token);
      assert.equal(task.snapshot_revision, revision);
      assert.deepEqual(task.summary, summary);
      return task;
    }

    async function givenAliceReportsTwiceAndReleases() {
      await success("board_plan_revise", command("C07", 3));
      await success("board_workflow_start", command("C02", 4));
      const claim = await success("board_task_claim", command("C09", 5), alice);
      assert.equal(claim.actor.subject_id, "agent-A");
      const assignment = (await readTaskFromSummary(6, alice)).summary.assignment.ref;
      const first = command("C10", 6);
      Object.assign(first.payload, { assignment, summary: handoff.first });
      const impostor = { ...first, operation_id: "other-actor" };
      assert.equal((await call("board_task_progress", impostor, bob)).isError, true);
      const logged = await success("board_task_progress", first, alice);
      assert.deepEqual(await success("board_task_progress", first, alice), logged);

      const next = { ...command("C10", 7), operation_id: "announcement-found" };
      Object.assign(next.payload, { assignment, ...handoff.next });
      const reported = await success("board_task_progress", next, alice);
      const release = command("C11", 8);
      release.payload.assignment = assignment;
      await success("board_task_release", release, alice);
      const released = await readTaskFromSummary(9, bob);
      assert.equal(released.summary.assignment, null);
      const expected = { ...handoff.expected.progress, at: reported.accepted_at };
      assert.deepEqual(released.progress, expected);
      return { expected, assignment };
    }

    async function whenBobTakesOver() {
      const claim = await success("board_task_claim", { ...command("C09", 9), operation_id: "second-claim" }, bob);
      assert.equal(claim.actor.subject_id, "agent-B");
      return readTaskFromSummary(10, bob);
    }

    function thenBobHoldsTheTaskWithAlicesLatestProgress(task, reported) {
      assert.equal(task.summary.assignment.actor.subject_id, "agent-B");
      assert.equal(task.summary.assignment.ref.generation, handoff.expected.generation);
      assert.deepEqual(task.progress, reported);
      assert.equal(task.result, null);
    }

    async function restartWithAccess(access) {
      await board.stop();
      process.env.Board__Access = access;
      board = await startBoard({ port: 0, database: join(directory, "board.sqlite") });
    }

    async function whenBobCompletesWithoutReportingProgress(assignment) {
      await success("board_document_append", command("C08", 10));
      const finish = command("C14", 11);
      finish.payload.assignment = assignment;
      const receipt = await success("board_task_complete", finish, bob);
      assert.equal(receipt.actor.subject_id, "agent-B");
      return readTaskFromSummary(12, reader);
    }

    function thenCompletionAndProgressKeepTheirAuthors(task, reported) {
      assert.deepEqual(task.progress, reported);
      assert.equal(task.summary.assignment, null);
      assert.equal(task.summary.status, "completed");
      assert.equal(task.result.actor.subject_id, handoff.expected.completedBy);
      assert.equal(task.result.summary, handoff.expected.result.summary);
      assert.deepEqual(task.result.criterion_results, handoff.expected.result.criterion_results);
    }

    const { expected: reported, assignment } = await givenAliceReportsTwiceAndReleases();
    const takeover = await whenBobTakesOver();
    thenBobHoldsTheTaskWithAlicesLatestProgress(takeover, reported);
    const expired = { ...command("C10", 10), operation_id: "old-assignment" };
    expired.payload.assignment = assignment;
    const refused = await call("board_task_progress", expired, bob);
    assert.equal(refused.isError, true);
    assert.equal(refused.structuredContent.failure.error, "assignment_expired");
    assert.deepEqual(await readTaskFromSummary(10, bob), takeover);

    await restartWithAccess("ReadOnly");
    assert.ok((await list()).every(t => t.annotations.readOnlyHint));
    assert.ok((await list(bob)).every(t => t.annotations.readOnlyHint));
    assert.equal((await call("board_backlog_create", card)).isError, true);
    assert.equal((await call("board_document_append", command("C08", 10))).isError, true);
    const denied = { ...command("C10", 10), operation_id: "blocked-progress" };
    denied.payload.assignment = takeover.summary.assignment.ref;
    assert.equal((await call("board_task_progress", denied, bob)).isError, true);
    assert.deepEqual(await readTaskFromSummary(10, bob), takeover);
    console.log("PASS ReadOnly restart preserves the assignment and prevents anonymous and bearer writes");

    await restartWithAccess("Planner");
    const completed = await whenBobCompletesWithoutReportingProgress(takeover.summary.assignment.ref);
    thenCompletionAndProgressKeepTheirAuthors(completed, reported);
    console.log("PASS FT-Q05 the latest evidence stays with A after B takes over and submits the result");
  }finally{
    await board?.stop();
    await rm(directory,{recursive:true,force:true});
  }
}
