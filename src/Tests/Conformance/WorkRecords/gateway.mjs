import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { createHash, randomBytes, randomUUID } from "node:crypto";
import { mkdtemp, readFile, writeFile, rm, unlink } from "node:fs/promises";
import { join, resolve, dirname } from "node:path";
import { tmpdir } from "node:os";
import { fileURLToPath } from "node:url";
import { chromium } from "playwright-core";
import { createServer } from "node:http";
import { verifyRecordForms } from "../../Acceptance/WorkRecords/record-forms.mjs";

export async function verifyHandoff(startBoard, { inspectRestore }) {
  const scratch = await mkdtemp(join(process.env.BOARD_TEST_SCRATCH || tmpdir(), "board-records-"));
  const assembly = resolve(dirname(fileURLToPath(import.meta.url)),
    "../../../WorkRecords/Presentation/WorkRecords.Client/bin/Debug/net10.0/WorkRecords.Client.dll");
  const product = randomUUID(), target = randomUUID();
  const writer = randomBytes(32).toString("hex"), nextWriter = randomBytes(32).toString("hex");
  const reader = randomBytes(32).toString("hex"), reviewer = randomBytes(32).toString("hex");
  const formProduct = randomUUID(), formTarget = randomUUID();
  const formWriter = randomBytes(32).toString("hex"), formRestorer = randomBytes(32).toString("hex");
  const [humanA, humanB, humanOtherProduct, humanReader] = Array.from({length:4}, () => randomBytes(32).toString("hex"));

  for (const [i, [id, token, roles, principal, namespace]] of [[product,writer,["write","read","export"]],
    [target,nextWriter,["write","read","export"]],[product,reader,["read"]],[product,reviewer,["approve"]],
    [formProduct,formWriter,["write","read","export"]],[formTarget,formRestorer,["write","read","export"]],
    [product,humanA,["read","write"],"owner-a","personal"],[product,humanB,["read","write"],"owner-b","personal"],
    [target,humanOtherProduct,["read","write"],"owner-a","personal"],[product,humanReader,["read"],"owner-a","personal"]].entries()) {
    const name = "Board__WorkRecordBindings__"+i+"__";
    process.env[name + "ProductId"] = id;
    process.env[name + "TokenSha256"] = createHash("sha256").update(token).digest("hex");
    process.env[name + "Principal"] = principal ?? "test-writer-"+i;
    process.env[name + "Namespace"] = namespace ?? "demo";
    for (const [index,role] of roles.entries()) process.env[name + "Roles__"+index] = role;
  }

  let board, browser, bridge, source;
  async function cli(args, stdin = "", token = writer, origin=board.url, expectedExit=0) {
    const child = spawn("dotnet", [assembly, ...args,"--base",origin,"--product",product],{
      env:{...process.env, WORKFLOW_TOKEN:token}, windowsHide:true,stdio:"pipe"
    });
    let output="", error="";
    child.stdout.setEncoding("utf8").on("data",x=>output+=x);
    child.stderr.setEncoding("utf8").on("data",x=>error+=x);
    const finished = new Promise((ok,fail) => {
      child.once("error",fail);
      child.once("close", code=>code===expectedExit?ok(output):fail(new Error("CLI exited "+code+" "+error+" "+output)));
    });
    const timer = setTimeout(()=>child.kill(),20000);
    child.stdin.end(stdin);
    try { return await finished; } finally { clearTimeout(timer); }
  }

  async function request(id,token,route,body,host=board) {
    const url=new URL(host.url+"/api/local/products/"+id+"/records/local"+route);
    url.searchParams.set("namespace","demo");
    const response=await fetch(url,
      {method:body?"POST":"GET",headers:{Authorization:"Bearer "+token,"Content-Type":"application/json"},
        body:body ? JSON.stringify(body) : undefined});
    return {status:response.status,body:await response.json()};
  }

  // FT-H06. Both the authenticated owner and the product distinguish identical record IDs.
  async function verifyHumanIsolation() {
    const root = id => "/api/local/products/"+id+"/records/human";
    async function human(id,token,route,status,command) {
      const response = await fetch(board.url+root(id)+route,{
        method:command ? "POST" : "GET", body:command && JSON.stringify(command),
        headers:{"Content-Type":"application/json",...(token && {Authorization:"Bearer "+token})}
      });
      assert.equal(response.status,status,route);
      return response.json();
    }
    const contexts = [[product,humanA,"甲產品盤點"],[product,humanB,"乙負責人盤點"],[target,humanOtherProduct,"其他產品盤點"]];
    const shared = {service_contract_version:"framework-board/1",workflow_id:"contract-test"};
    for (const [id,token,title] of contexts) {
      await human(id,token,"/commands",200,{...shared,type:"create_workflow",operation_id:"O1",expected_revision:0,
        payload:{title,goal:"核對庫存",authorized_scope:"倉庫",workflow_kind:"audit",owner_skill:"ops",next_step:"排定工作",next_owner:"ops"}});
      await human(id,token,"/commands",200,{...shared,type:"add_task",operation_id:"O2",expected_revision:1,
        payload:{id:"T1",title:"複核 "+title,owner_skill:"ops"}});
    }
    const document = {...shared,type:"document",operation_id:"O3",expected_revision:2,
      payload:{id:"report.md",action:"create",content:"甲產品的盤點原件"}};
    const path = "/documents/report.md/1?workflow_id=contract-test";
    const receipt = await human(product,humanA,"/commands",200,document);
    assert.equal(receipt.revision,3);
    assert.deepEqual(await human(product,humanA,"/operations/O3",200),receipt);
    assert.equal((await human(product,humanReader,path,200)).content,document.payload.content);
    assert.deepEqual(await human(product,humanReader,"/commands",403,document),{error:"forbidden"});
    for (const [id,token,title] of contexts) {
      const {workflow} = await human(id,token,"/workflows/contract-test/context",200);
      assert.equal(workflow.title,title);
      assert.equal(workflow.steps.T1.title,"複核 "+title);
      assert.equal(workflow.revision,token === humanA ? 3 : 2);
      if (token !== humanA) {
        assert.deepEqual(await human(id,token,path,404),{error:"document_not_found"});
        assert.deepEqual(await human(id,token,"/operations/O3",404),{error:"not_found"});
      }
    }
    assert.deepEqual(await human(target,humanA,path,403),{error:"forbidden"});
    assert.deepEqual(await human(product,"invalid","/workflows",401),{error:"unauthenticated"});
    assert.deepEqual((await human(product,null,"/workflows",200)).workflows,[]);
    assert.equal((await fetch(board.backend+root(product)+"/workflows")).status,403);
  }

  try {
    board = await startBoard({port:0,database:join(scratch,"board.sqlite")});
    for (const id of [product,target,formProduct,formTarget]){
      const response=await fetch(board.url+"/api/local/products/"+id, {method:"PUT",
        headers:{"Content-Type":"application/json"},body:JSON.stringify({name:"驗收產品",operationId:randomUUID(),expectedRevision:0})});
      assert.equal(response.status,200);
    }
    await verifyHumanIsolation();
    const command = {namespace:"demo",workflow_id:"session-switch",operation_id:"reserve",expected_revision:0,type:"create_workflow",
      payload:{title:"接手巡檢",goal:"核對盤點結果",source:{repo:"local",branch:"main",commit:"r1"},authorized_scope:"機房",
        policy_version:"1",template_version:"1",next_step:"檢查清單",next_owner:"ops",required_documents:["plan"],external_links:["urn:lot:416"]}};
    const input=join(scratch,"command.json"), outbox=join(scratch,"outbox");
    await writeFile(input,JSON.stringify(command));
    const submit=["submit","--input",input,"--outbox",outbox];
    await cli(submit);
    await cli(submit);
    for (let i=1;i<=50;i++) {
      const added=await request(product,writer,"/commands",{...command,type:"add_step",operation_id:"step-"+i,expected_revision:i,
        payload:{id:"step-"+i,order:i,title:"盤點 "+i,owner_skill:"ops"}});
      assert.equal(added.status,200);
    }
    const logged={...command,type:"log",operation_id:"handoff-note",expected_revision:51,payload:{text:"請接手第 50 項"}};
    await writeFile(input,JSON.stringify(logged));
    await cli(submit);
    for (const [expectedRevision,type,payload] of [
      [52,"evidence",{id:"test-failure",command:"核對盤點",result:"附件缺失",outcome:"failed",source_commit:"r1",environment:{locale:"zh"}}],
      [53,"handoff",{next_step:"補齊附件",next_owner:"review",blockers:["缺件"],failures:[],limitations:[]}]
    ]) assert.equal((await request(product,writer,"/commands",{...command,expected_revision:expectedRevision,operation_id:type,type,payload})).status,200);
    const continuation={...command,type:"log",operation_id:"session-B",expected_revision:54,payload:{text:"接手者已讀回"}};
    const replies=(await cli(["mcp"],[
      {id:1,method:"initialize",params:{protocolVersion:"2025-03-26",capabilities:{},clientInfo:{name:"scenario",version:"1"}}},
      {method:"notifications/initialized"}, {id:2,method:"tools/list"},
      {id:3,method:"tools/call",params:{name:"workflow_context",arguments:{namespace:"demo",workflow_id:"session-switch"}}},
      {id:4,method:"tools/call",params:{name:"workflow_command",arguments:{command:continuation}}},
      {id:5,method:"tools/call",params:{name:"operation_result",arguments:{namespace:"demo",operation_id:"session-B"}}}
    ].map(o=>JSON.stringify({jsonrpc:"2.0",...o})).join("\n")+"\n")).trim().split(/\r?\n/).map(line=>JSON.parse(line));
    assert.deepEqual(replies.find(r=>r.id===2).result.tools.map(t=>t.name).sort(),["operation_result","workflow_command","workflow_context"]);
    const context=JSON.parse(replies.find(r=>r.id===3).result.content[0].text);
    assert.equal(context.data.workflow.title,"接手巡檢");
    assert.equal(Object.keys(context.data.workflow.steps).length,50);
    assert.equal(context.data.events.length,54);
    assert.equal(context.data.workflow.logs[0].text,"請接手第 50 項");
    assert.deepEqual(context.data.missing_required_documents,["plan"]);
    assert.equal(context.data.workflow.evidence["test-failure"].source_commit,"r1");
    assert.equal(context.data.workflow.handoffs[0].next_step,"補齊附件");
    assert.equal(JSON.parse(replies.find(r=>r.id===4).result.content[0].text).data.revision,55);
    assert.equal(JSON.parse(replies.find(r=>r.id===5).result.content[0].text).data.operation_id,"session-B");
    const onLink=await request(product,writer,"/workflows?external_link=urn:lot:416");
    assert.equal(onLink.body.workflows.length,1);
    assert.equal((await request(product,writer,"/workflows?external_link=urn:lot:41")).body.workflows.length,0);
    const exported=join(scratch,"portable.json");
    await cli(["export","--out",exported]);
    const packageBody=JSON.parse(await readFile(exported,"utf8"));
    assert.equal((await request(target,writer,"/workflows")).status,403);
    assert.equal((await request(target,"invalid","/workflows")).status,401);
    assert.equal((await request(target,nextWriter,"/preflight",packageBody)).status,200);
    assert.equal((await request(target,nextWriter,"/restore",{package:packageBody,namespace:"demo"})).status,200);
    assert.equal((await request(target,nextWriter,"/restore",{package:packageBody,namespace:"demo"})).status,409);
    const next={...command,type:"log",operation_id:"continued",expected_revision:55,payload:{text:"已於新產品接手"}};
    assert.equal((await request(target,nextWriter,"/commands",next)).body.revision,56);
    assert.equal((await request(product,writer,"/events")).body.length,55);

    browser=await chromium.launch(process.env.BOARD_BROWSER_PATH ? {executablePath:process.env.BOARD_BROWSER_PATH} :
      {channel:process.platform==="win32"?"msedge":"chrome"});
    const page=await browser.newPage();
    page.setDefaultTimeout(10000);
    const faults=[]; page.on("pageerror",e=>faults.push(e.message));
    await page.goto(board.url+"/?board=records#"+product);
    await page.getByRole("heading",{name:"工作紀錄",exact:true}).waitFor();
    await page.getByText(/按步驟記錄工作過程/).waitFor();
    await page.getByText(/從「新增工作紀錄」開始/).waitFor();
    await page.getByRole("button",{name:"新增工作紀錄",exact:true}).click();
    await page.getByLabel("紀錄編號 *",{exact:true}).waitFor();
    assert.equal(await page.getByRole("button",{name:/建立工作流/}).count(),0);
    for(const [field,value] of Object.entries({id:"manual",title:"人工巡檢",kind:"review",goal:"核對庫存",owner:"ops",scope:"機房",next:"取得紀錄",nextowner:"ops"}))
      await page.locator("#wr-cw-"+field).fill(value);
    // Opening the independent workflow board must preserve the unsubmitted record in this tab.
    const [workflowPage]=await Promise.all([
      page.context().waitForEvent("page",{timeout:10000}),
      page.getByRole("link",{name:"工作流（另開分頁）"}).click()
    ]);
    try {
      await workflowPage.waitForURL(board.url+"/?board=workflows#"+product,{timeout:10000});
      assert.equal(await page.locator("#wr-cw-title").inputValue(),"人工巡檢");
    } finally { await workflowPage.close(); }
    // Simulate an ambiguous reply after the real server commits. The next attempt must perform a receipt lookup.
    let count=0;
    await page.route("**/records/human/commands",async route=>{
      count++;
      const committed=await route.fetch();
      assert.equal(committed.status(),200);
      await route.abort("failed");
    });
    await page.getByRole("button",{name:"儲存紀錄",exact:true}).click();
    await page.getByRole("button",{name:/重試核對原命令/}).waitFor();
    await page.reload();
    await page.getByRole("button",{name:/重試核對原命令/}).click();
    await page.getByText("已確認工作紀錄儲存成功，沒有重複送出。").waitFor();
    const receipt=page.getByText("最近一次操作明細");
    const operation=page.locator("details").filter({has:receipt}).getByText(/operation_id：/);
    await receipt.waitFor();
    assert.equal(await operation.isVisible(),false);
    await receipt.click();
    await operation.waitFor();
    await receipt.click();
    await page.getByRole("tab",{name:/^步驟/}).click();
    await page.locator("#wr-panel-tasks").waitFor();
    await page.getByText("目前尚未建立步驟。").waitFor();
    await page.getByLabel("步驟編號 *",{exact:true}).waitFor();
    assert.equal(count,1);
    await page.unroute("**/records/human/commands");
    const markdown="# 庫存報告\n\n- [x] 已核對\n\n<script>window.wrong=true</script>\n\n[參考](https://example.invalid/report)";
    const href=board.url+"/api/local/products/"+product+"/records/human";
    const version=await fetch(href+"/commands",{method:"POST",headers:{"Content-Type":"application/json"},body:JSON.stringify({
      service_contract_version:"framework-board/1",workflow_id:"manual",operation_id:"doc",expected_revision:1,type:"document",
      payload:{action:"create",id:"report.md",name:"盤點文件",content:markdown,final:true}})});
    assert.equal(version.status,200);
    const detail=await (await fetch(href+"/workflows/manual/context")).json();
    assert.ok(!JSON.stringify(detail).includes("<script>"));
    await page.reload();
    await page.getByRole("button",{name:/人工巡檢/}).first().click();
    await page.locator("#wr-tab-documents").click();
    await page.getByRole("button",{name:/盤點文件/}).first().click();
    await page.getByRole("heading",{name:"庫存報告"}).waitFor();
    assert.equal(await page.evaluate(()=>window.wrong),undefined);
    assert.equal(await page.getByRole("link",{name:"參考"}).getAttribute("rel"),"noopener noreferrer");
    const readUrl=href+"/documents/report.md/1?workflow_id=manual";
    assert.equal((await (await fetch(readUrl)).json()).content,markdown);
    await page.route("**/documents/report.md/1?*", async route=>{
      const response=await route.fetch();
      const original=await response.json();
      await route.fulfill({response,json:{...original,content:"編造的內容"}});
    });
    await page.getByRole("button",{name:/盤點文件/}).first().click();
    await page.getByRole("alert").filter({hasText:"無法核對所選修訂的原文。"}).waitFor();
    assert.equal(await page.getByRole("button",{name:"下載此版本"}).isEnabled(),false);
    await verifyRecordForms(page,board.url,formProduct,formWriter,formTarget,formRestorer);
    assert.deepEqual(faults,[]);
    await browser.close();
    browser=null;
    // FT-X05. The target has separate credentials and physical storage, with the original
    // still online during restore. Only the new store may be available at continuation.
    source=board;
    board=null;
    const replacementToken=randomBytes(32).toString("hex");
    process.env.Board__WorkRecordBindings__0__TokenSha256=createHash("sha256").update(replacementToken).digest("hex");
    board=await startBoard({port:0,database:join(scratch,"cutover.sqlite")});
    const created=await fetch(board.url+"/api/local/products/"+product,{method:"PUT",headers:{"Content-Type":"application/json"},
      body:JSON.stringify({name:"異機接手",operationId:randomUUID(),expectedRevision:0})});
    assert.equal(created.status,200);
    const restore={package:packageBody,namespace:"demo"};
    assert.equal((await request(product,replacementToken,"/restore",restore)).status,200);
    assert.equal((await request(product,replacementToken,"/restore",restore)).status,409);
    assert.deepEqual((await request(product,writer,"/export",undefined,source)).body.payload,packageBody.payload);
    assert.deepEqual((await request(product,replacementToken,"/export")).body.payload,packageBody.payload);
    await source.stop();
    source=null;
    await unlink(join(scratch,"board.sqlite"));
    assert.equal((await request(product,writer,"/workflows")).status,401);
    assert.equal((await request(product,replacementToken,"/commands",next)).body.revision,56);
    const continued=(await request(product,replacementToken,"/events")).body;
    assert.deepEqual(continued.slice(0,-1),packageBody.payload.events);
    assert.deepEqual(continued.at(-1).command,next);
    await board.stop();
    board=null;
    board=await startBoard({port:0,database:join(scratch,"second.sqlite")});
    const registered=await fetch(board.url+"/api/local/products/"+product,{method:"PUT",headers:{"Content-Type":"application/json"},
      body:JSON.stringify({name:"獨立接手",operationId:randomUUID(),expectedRevision:0})});
    assert.equal(registered.status,200);
    // Stop the host during a real restore transaction, after it takes SQLite's writer lock.
    const inspection = inspectRestore(join(scratch,"second.sqlite"));
    try {
      const interrupted=request(product,replacementToken,"/restore",{package:packageBody,namespace:"demo"}).catch(()=>null);
      assert.ok(await inspection.writerVisible(),"restore obtained the write lock");
      assert.equal(inspection.storeCount(),0);
      await board.stop();
      board=null;
      await interrupted;
      assert.equal(inspection.storeCount(),0);
      inspection.resume();
    } finally { inspection.close(); }
    board=await startBoard({port:0,database:join(scratch,"second.sqlite")});
    // Two independent HTTP sessions race for the same target. Only the winner can publish.
    const restores=await Promise.all([1,2].map(()=>
      request(product,replacementToken,"/restore",{package:packageBody,namespace:"demo"})));
    assert.deepEqual(restores.map(r=>r.status).sort(),[200,409]);
    assert.equal((await request(product,writer,"/workflows")).status,401);
    const copied=(await request(product,replacementToken,"/export")).body;
    assert.deepEqual(copied.payload,packageBody.payload);
    assert.equal((await request(product,replacementToken,"/commands",next)).body.revision,56);
    // Lose one committed response, then drop all requests for a new operation across independent CLI sessions.
    let offline=false, writes=0, offlineCalls=0;
    bridge=createServer(async (incoming,response)=>{
      try {
        if(offline) {
          offlineCalls++;
          response.writeHead(503,{"content-type":"application/json"}).end(JSON.stringify({error:"unavailable"}));
          return;
        }
        const chunks=[];
        for await (const chunk of incoming) chunks.push(chunk);
        const writing=incoming.method==="POST";
        const targetUrl=new URL(incoming.url,board.url);
        assert.equal(targetUrl.origin,new URL(board.url).origin);
        assert.ok(targetUrl.pathname.startsWith("/api/local/products/"+product+"/records/local/"));
        const answer=await fetch(targetUrl,{method:incoming.method,
          headers:{"authorization":"Bearer "+replacementToken,"content-type":"application/json"},
          body:writing?Buffer.concat(chunks):undefined});
        const body=await answer.text();
        if(writing) { writes++; response.destroy(); return; }
        response.writeHead(answer.status,{"content-type":"application/json"}).end(body);
      } catch { response.destroy(); }
    });
    await new Promise(resolve=>bridge.listen(0,"127.0.0.1",resolve));
    const bridgeUrl="http://127.0.0.1:"+bridge.address().port;
    const uncertain={...next,operation_id:"cli-lost",expected_revision:56};
    await writeFile(input,JSON.stringify(uncertain));
    const pending=JSON.parse(await cli(submit,"",replacementToken,bridgeUrl,1));
    assert.equal(pending.status,"pending");
    assert.equal(JSON.parse(await cli(submit,"",replacementToken,bridgeUrl)).status,"accepted");
    assert.equal(writes,1);
    assert.equal((await request(product,replacementToken,"/operations/cli-lost")).body.revision,57);
    offline=true;
    const offCommand={...uncertain,operation_id:"cli-offline",expected_revision:57};
    await writeFile(input,JSON.stringify(offCommand));
    for(let i=1;i<=4;i++) {
      const result=JSON.parse(await cli(submit,"",replacementToken,bridgeUrl,1));
      assert.equal(result.attempts,Math.min(i,3));
      assert.equal(result.retry_exhausted,i>=3);
    }
    assert.equal(offlineCalls,5);
    // Independent delivery has completed while this client was offline. Read reconciliation still works after exhaustion.
    assert.equal((await request(product,replacementToken,"/commands",offCommand)).status,200);
    offline=false;
    const reconciled=JSON.parse(await cli(submit,"",replacementToken,bridgeUrl));
    assert.equal(reconciled.status,"accepted");
    assert.equal(reconciled.attempts,3);
    assert.equal(writes,1);
    const log=(op,rev)=>({...next,operation_id:op,expected_revision:rev,payload:{text:"核對 "+op}});
    const concurrent=[log("simultaneous-A",58),log("simultaneous-B",58)];
    const raced=await Promise.all(concurrent.map(c=>request(product,replacementToken,"/commands",c)));
    assert.deepEqual(raced.map(r=>r.status).sort(),[200,409]);
    const rejected=concurrent[raced.findIndex(r=>r.status===409)];
    assert.equal((await request(product,reader,"/operations/"+rejected.operation_id)).status,404);
    assert.equal((await request(product,reader,"/commands",log("reader-write",59))).status,403);
    assert.equal((await request(product,reviewer,"/commands",log("reviewer-write",59))).status,403);
    assert.equal((await request(product,reviewer,"/workflows")).status,403);
    assert.equal((await request(product,reader,"/export")).status,403);
    for(const type of ["acl","publish","sql","create_issue"]) {
      const refused=await request(product,replacementToken,"/commands",{...log(type,59),type});
      assert.equal(refused.status,403);
      assert.equal(refused.body.error,"unsupported_command");
    }
    const otherOrigin=await fetch(board.url+"/api/local/products/"+product+"/records/local/workflows?namespace=demo",{
      headers:{Authorization:"Bearer "+reader,Origin:"https://example.invalid"}});
    assert.equal(otherOrigin.status,403);
    const docCommand={...log("final-report",59),type:"document",
      payload:{action:"create",id:"checked",name:"核對報告",kind:"report",content:"初驗",final:true}};
    assert.equal((await request(product,replacementToken,"/commands",docCommand)).status,200);
    const approval={...log("review-checked",60),type:"approve",payload:{document_id:"checked"}};
    assert.equal((await request(product,replacementToken,"/commands",approval)).status,403);
    assert.equal((await request(product,reviewer,"/commands",approval)).status,200);
    const advancing=(async()=>{
      for(let revision=61;revision<75;revision++)
        assert.equal((await request(product,replacementToken,"/commands",log("serial-"+revision,revision))).status,200);
    })();
    const snapshots=await Promise.all(Array.from({length:10},()=>request(product,reader,"/workflows/session-switch/context")));
    await advancing;
    for(const snapshot of snapshots) assert.equal(snapshot.body.workflow.revision,snapshot.body.events.at(-1).after_revision);
    console.log("PASS YARP/React recovery and exact reads, 50-step CLI/MCP handoff, restore host interruption and race, physical portable exit, CLI uncertain delivery and retry budget");
  } finally {
    if(bridge){ bridge.closeAllConnections(); await new Promise(resolve=>bridge.close(resolve)); }
    await browser?.close();
    await source?.stop();
    await board?.stop();
    await rm(scratch,{force:true,recursive:true});
  }
}
