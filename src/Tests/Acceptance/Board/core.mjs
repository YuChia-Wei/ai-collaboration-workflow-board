import assert from "node:assert/strict";
import { execFile, spawn } from "node:child_process";
import { createHash, randomUUID } from "node:crypto";
import { mkdir, mkdtemp, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { promisify } from "node:util";
import { chromium } from "playwright-core";
import { startBoard } from "../../../Tooling/Local/run.mjs";
import examples from "../../../BC-Contracts/Collaboration/examples.json" with {type:"json"};
import replicaExamples from "../../../BC-Contracts/SourceReplica/examples.json" with {type:"json"};

const run = promisify(execFile);
const hash = value => createHash("sha256").update(value).digest("hex");
const parent = process.env.BOARD_BROWSER_SCRATCH || tmpdir();
await mkdir(parent,{recursive:true});
const directory = await mkdtemp(join(parent,"board-core-"));
const dataset = "a".repeat(40);
const source = "local-fixture";
const product = randomUUID(), item = randomUUID();
const profileToken = randomUUID();
const binding = "Board__Collaboration__Bindings__profile__";
for (const [key, value] of Object.entries({TokenSha256:hash(profileToken),SubjectId:"profile-reader",
  BindingId:"win-reader",Kind:"agent",Capabilities__0:"read"})) process.env[binding + key] = value;
const text = "# 接手時先查來源版本。\n\n[統計原件](stats.json)\n";
const digest = hash(text);
const stats='{"sample":9007199254740993456789,"count":1,"count":2}';
const statsDigest=hash(stats);
const metadata = {source_commit:dataset,workflow_count:31,document_count:3,workflows:{
  W1:{id:"W1",workflow_id:"W1",title:"固定來源工作",goal:"保留原文",status:null,mapped_status:"deferred",
    owner_skill:"inspector",workflow_kind:"audit",updated_at:"2026-09-23T16:10:34+00:00",
    source:{repo:source,commit:dataset,path:"docs/W1",locator:"docs/W1/next.md"},
    steps:{T1:{id:"T1",title:"核對貨架",status:"done",source_path:"docs/W1/next.md",result_summary:"當日已讀取",model:"fixture-model"},
      T2:{id:"T2",title:"複核貨架",source_status:"waiting"}},
    unparsed_task_documents:[{id:"D1",name:"保留未解析的任務原文"}],
    logs:[{text:"已重新讀回首頁"}],handoffs:[{next_step:"請檢查翌日紀錄"}],
    evidence:{scan:{id:"scan",result:"掃描器列印 3 行"}},
    documents:{D1:{
      id:"D1",name:"交接原文",source_path:"docs/W1/next.md",source_hash:digest,
      binary_reference:false,revisions:[{revision:1,hash:digest,created_at:null}]},
      D2:{id:"D2",name:"統計原件",source_path:"docs/W1/stats.json",revisions:[{revision:1,hash:statsDigest}]},
      D3:{id:"D3",name:"示意圖",source_path:"docs/W1/plan.png",size_bytes:140,binary_reference:true,
        source_url:"https://example.invalid/fixture/blob/"+dataset+"/docs/W1/plan.png",revisions:[{revision:1,hash:hash("reference only")}]}}}}};
for(let i=2;i<=31;i++) metadata.workflows["W"+i]={id:"W"+i,title:"其餘工作 "+i,source:{repo:source,commit:dataset}};
const file = join(directory,"datasets",dataset);
await mkdir(join(file,"blobs"),{recursive:true});
await writeFile(join(file,"blobs",digest),text);
await writeFile(join(file,"blobs",statsDigest),stats);
await writeFile(join(file,"catalog.json"),JSON.stringify(metadata));
await writeFile(join(directory,"active.json"),JSON.stringify({dataset,manifest_hash:"sha256:"+hash(JSON.stringify(metadata))}));
process.env.Board__SourceCatalog=directory;

const board=await startBoard({port:0,database:join(directory,"board.sqlite")});
let browser, rpc;
async function http(path, method="GET", body) {
  const response = await fetch(board.url+path,{method,headers:{"Content-Type":"application/json"},body:body && JSON.stringify(body)});
  const data=await response.json();
  assert.ok(response.ok,JSON.stringify(data));
  return data;
}
async function expectRejection(path,status,code,body,token) {
  const response = await fetch(board.url+path,{method:body ? "POST" : "GET",body:body && JSON.stringify(body),
    headers:{"Content-Type":"application/json",...(token && {Authorization:"Bearer "+token})}});
  assert.equal(response.status,status,path);
  if (code) assert.equal((await response.json()).error,code);
}
// FT-S04. The fixed snapshot and a native workflow share an ID but have independent authority.
async function verifyReadOnlyCatalog(base) {
  const catalog = "/api/local/source-catalog";
  const document = catalog+"/document?"+new URLSearchParams({dataset,source,workflow:"W1",doc:"D1",revision:1})+"&hash=";
  const workflow = catalog+"/workflow?"+new URLSearchParams({dataset,source,workflow:"W1"});
  const before = await http(workflow);
  for (const token of [undefined,profileToken])
    await expectRejection(catalog+"/import",403,null,{dataset,workflows:{}},token);
  await expectRejection(base+"/records/human/commands",404,"workflow_not_found",{
    service_contract_version:"framework-board/1",workflow_id:"W1",operation_id:"source-log",
    expected_revision:1,type:"log",payload:{text:"不可變更來源"}});
  await expectRejection(base+"/records/human/operations/source-log",404,"not_found");
  assert.deepEqual(await http(workflow),before);
  await expectRejection(document+hash("wrong"),404,"document_not_found");
  assert.deepEqual(Buffer.from((await http(document+digest)).content_base64,"base64"),Buffer.from(text));
  const catalogFile = join(file,"catalog.json"), blob = join(file,"blobs",digest);
  try {
    await writeFile(blob,text+"!");
    await expectRejection(document+digest,503,"digest_mismatch");
    await writeFile(catalogFile,JSON.stringify({...metadata,workflow_count:0}));
    await expectRejection(catalog+"/status",503,"digest_mismatch");
    await expectRejection(workflow,503,"digest_mismatch");
  } finally {
    await writeFile(blob,text);
    await writeFile(catalogFile,JSON.stringify(metadata));
  }
}
// Only product replicas have a staging and publication protocol.
async function verifyReplicaPublication(otherProduct) {
  const request = (name,id=product) => ({...replicaExamples.find(x=>x.id===name).value,
    project_ref:{store_id:"local",namespace:"personal",project_id:id}});
  const commands = "/api/local/source-replica/commands", queries = "/api/local/source-replica/queries";
  const list = async id => (await http(queries,"POST",request("replica.list",id))).items;
  const begin = request("replica.begin"), put = request("replica.chunk.put"), activate = request("replica.activate");
  await expectRejection(commands,403,null,begin,profileToken);
  const staged = await http(commands,"POST",begin);
  assert.equal(staged.revision,0);
  assert.deepEqual(await http(commands,"POST",begin),staged);
  const corrupted = structuredClone(put);
  corrupted.payload.chunks[0].content_base64 = Buffer.from("changed").toString("base64");
  await expectRejection(commands,400,"chunk_hash_mismatch",corrupted);
  await expectRejection(commands,409,"missing_chunks",activate);
  assert.deepEqual(await list(product),[]);
  await http(commands,"POST",put);
  assert.deepEqual(await list(product),[]);
  const published = await http(commands,"POST",activate);
  assert.equal(published.revision,1);
  assert.deepEqual(await http(commands,"POST",activate),published);
  assert.deepEqual((await list(product)).map(row=>row.source_revision),[begin.payload.source_revision]);
  assert.deepEqual(await list(otherProduct),[]);
  const chunk = await http(queries,"POST",request("replica.file.chunk"));
  assert.deepEqual(Buffer.from(chunk.content_base64,"base64"),Buffer.from("sample\n"));
}
async function verifyDeliveryIndependence(page,id) {
  const base="/api/local/products/"+id;
  const epic=randomUUID(), feature=randomUUID(), story=randomUUID();
  const backlog = (expectedRevision,type,data) => http(base+"/backlog/operations/"+randomUUID(),"PUT",{expectedRevision,type,data});
  const record = (expected_revision,command,payload) => http(base+"/delivery/operations/"+randomUUID(),"PUT",{expected_revision,command,payload});
  await backlog(0,"create",{kind:"Epic",itemId:epic,title:"門診"});
  await backlog(1,"create",{kind:"Feature",itemId:feature,title:"預約",parentId:epic});
  await backlog(2,"create",{kind:"User Story",itemId:story,title:"選擇日期",parentId:feature});
  await backlog(3,"transition",{itemId:story,toState:"active"});
  await backlog(4,"transition",{itemId:story,toState:"testing"});
  await record(0,"delivery.environment",{environment_id:"qa",name:"QA",purpose:"測試",retired:false});
  await record(1,"delivery.policy",{primary_environment_id:"qa",recipient:"院方",evidence_kind:"驗收單"});
  await record(2,"delivery.attempt",{attempt_id:"qa-1",environment_id:"qa",artifact:"v1",mode:"deploy",
    previous_id:null,result:"succeeded",occurred_at:"2026-12-01T01:00:00.000Z",evidence:"部署紀錄 #1",
    scope:[{item_id:story,outcome:"已可選取日期",included:true,coverage:"full"}]});
  const before=await http(base+"/delivery");
  assert.equal(before.revision,3);
  assert.equal(before.attempts[0].evidence,"部署紀錄 #1");
  await backlog(5,"transition",{itemId:story,toState:"done"});
  assert.equal((await http(base+"/backlog")).items.find(item=>item.id===story).status,"closed");
  assert.deepEqual(await http(base+"/delivery"),before);
  await page.goto(board.url+"/?board=delivery&deliveryItem="+story+"#"+id);
  const item=page.getByRole("region",{name:"待辦交付狀態"});
  await item.getByText("待核對實際版本",{exact:true}).waitFor();
  await item.getByText("尚無已交付成果",{exact:true}).waitFor();
  assert.equal(await item.getByText("已部署",{exact:true}).count(),0);
  await record(3,"delivery.observe",{observation_id:"qa-2",environment_id:"qa",artifact:"v1",
    occurred_at:"2026-12-01T02:00:00.000Z",evidence:"QA 環境讀回 v1"});
  await page.reload();
  await item.getByText("已部署",{exact:true}).waitFor();
  await item.getByText("尚無已交付成果",{exact:true}).waitFor();
}
async function cli(...args) {
  const {stdout}=await run(process.execPath,["Clients/WorkflowBoard.Cli/main.mjs",...args,"--json","--project",product,"--endpoint",board.url],
    {cwd:new URL("../../../",import.meta.url),windowsHide:true,timeout:15000});
  return JSON.parse(stdout);
}
function givenTwoReferencesWithDifferentAvailability() {
  return [
    { original: "PBI416 週日排班", provider: "clinic", scope: "appointments", work_id: "416",
      url: "https://example.invalid/416", observed_at: "2026-12-01T00:00:00.000Z",
      source_version: "v1", availability: "available" },
    { original: "PBI417 待確認", provider: "clinic", scope: null, work_id: "417",
      url: null, observed_at: null, source_version: null, availability: "unresolved" },
  ];
}

async function whenTwoWorkflowsCiteTheSameReferences(ref, references) {
  const create = examples.find(example => example.id === "C01").value;
  const targets = ["check-hours", "check-notice"].map(workflow_id => ({ ...ref, workflow_id }));
  for (const target of targets) {
    const receipt = await http("/api/local/collaboration/commands", "POST", {
      ...create, workflow_ref: target, operation_id: "start-" + target.workflow_id,
      payload: { ...create.payload, external_work_refs: references },
    });
    assert.equal(receipt.accepted, true);
    assert.deepEqual(receipt.workflow_ref, target);
  }
  return targets;
}

async function thenEachHandoffIdentifiesOnlyTheUnresolvedReference(targets, references) {
  for (const target of targets) {
    const { data } = await cli("context", "--workflow", target.workflow_id, "--all");
    assert.deepEqual(data.workflow_ref, target);
    assert.equal(data.revision, 1);
    assert.deepEqual(data.workflow.external_work_refs, references);
    assert.deepEqual(data.missing.map(({ kind, ref }) => [kind, ref]), [["external", "PBI417 待確認"]]);
  }
}

async function checkWindowsProfile() {
  const name = "board-test-" + randomUUID();
  const script = "Clients/WorkflowBoard.Cli/windows-cli.ps1";
  const invoke = (action, args = [], input) => {
    const pending = run("pwsh", ["-NoProfile","-NonInteractive","-File",script,action,name,...args],
      {cwd:new URL("../../../",import.meta.url),windowsHide:true,timeout:20000});
    pending.child.stdin.end(input);
    return pending;
  };
  try {
    const configured = await invoke("configure", ["--stdin"], JSON.stringify({
      version:1, endpoint:board.url, store:"local", namespace:"personal", board_token:profileToken,
      expires_at:new Date(Date.now()+600000).toISOString()
    }));
    assert.equal(JSON.parse(configured.stdout).credential_configured,true);
    for (const result of [configured, await invoke("status")])
      assert.equal((result.stdout+result.stderr).includes(profileToken),false);
    const response=JSON.parse((await invoke("run", ["capabilities","--project",product,"--json"])).stdout);
    assert.deepEqual(response.data.commands,[]);
  } finally { await invoke("remove"); }
}
try {
  const base="/api/local/products/"+product;
  await http(base,"PUT",{operationId:randomUUID(),expectedRevision:0,name:"內部核心驗收"});
  if (process.platform === "win32") await checkWindowsProfile();
  await http(base+"/backlog/operations/"+randomUUID(),"PUT",{expectedRevision:0,type:"create",data:{
    itemId:item,kind:"Bug",title:"同一份工作",expectedBehavior:"星期日休診",actualBehavior:"仍可預約"}});
  const card=(await http(base+"/backlog")).items[0];
  const rejected = await fetch(board.url+base+"/backlog/operations/"+randomUUID(),{method:"PUT",headers:{"Content-Type":"application/json"},
    body:JSON.stringify({expectedRevision:1,type:"edit",data:{itemId:item,title:card.title,description:"",relatedStoryId:null,
    expectedBehavior:"星期日休診",actualBehavior:"仍可預約",status:"closed"}})});
  assert.equal(rejected.status,409);
  assert.equal((await http(base+"/backlog")).revision,1);
  const created=await http(base+"/workflows/W1/operations/create","PUT",{type:"workflow.create",expectedRevision:0,title:"核對週日資料",
    goal:"保留來源選取版本",pbis:[{source:"native",item_id:item,source_version:card.sourceVersion}]});
  assert.equal(created.accepted,true);
  const ref={store_id:"local",namespace:"personal",project_id:product,record_kind:"collaboration",workflow_id:"W1"};
  const envelope={service_contract_version:"workflow-board/collaboration/2",schema_version:"2.0"};
  const selected=await cli("context","--workflow","W1","--all");
  assert.equal(selected.data.workflow.title,"核對週日資料");
  const input=join(directory,"start.json");
  const plan=examples.find(e=>e.id==="C07").value;
  await http("/api/local/collaboration/commands","POST",{...plan,workflow_ref:ref});
  await writeFile(input,JSON.stringify({...envelope,workflow_ref:ref,operation_id:"start-once",expected_revision:2,command:"workflow.start",payload:{}}));
  assert.equal((await cli("submit","--file",input)).data.revision,3);
  assert.equal((await cli("submit","--file",input)).data.revision,3);
  const planning=await http(base+"/planning");
  assert.equal(planning.workflows[0].status,"active");
  assert.equal(planning.workflows[0].pbis[0].source_version,card.sourceVersion);

  rpc=spawn(process.execPath,["Clients/WorkflowBoard.Mcp/main.mjs"],{cwd:new URL("../../../",import.meta.url),
    env:{...process.env, BOARD_PROJECT_ID:product,BOARD_ENDPOINT:board.url},stdio:["pipe","pipe","inherit"],windowsHide:true});
  const lines=createInterface({input:rpc.stdout})[Symbol.asyncIterator]();
  let nextId=0;
  async function call(method,params){
    const id=++nextId;rpc.stdin.write(JSON.stringify({jsonrpc:"2.0",id,method,params})+"\n");
    const timeout=AbortSignal.timeout(10000);
    const line=await Promise.race([lines.next(),new Promise((_,reject)=>timeout.addEventListener("abort",()=>reject(Error("MCP timeout")),{once:true}))]);
    assert.equal(line.done,false);
    const response=JSON.parse(line.value);assert.equal(response.id,id);assert.ok(response.result,JSON.stringify(response));return response.result;
  }
  await call("initialize",{protocolVersion:"2025-11-25",clientInfo:{name:"acceptance",version:"1"},capabilities:{}});
  assert.ok((await call("tools/list",{})).tools.some(t=>t.name==="board_workflow_context"));
  const read=await call("tools/call",{name:"board_workflow_context",arguments:{...envelope,query:"workflow.context",payload:{workflow_ref:ref,limit:10}}});
  assert.equal(read.isError,false,JSON.stringify(read));
  assert.equal(read.structuredContent.workflow.status,"active");
  assert.equal(read.structuredContent.revision,3);
  const decision=examples.find(e=>e.id==="C16").value;
  const opened=await http("/api/local/collaboration/commands","POST",{
    ...decision,workflow_ref:ref,expected_revision:3
  });
  assert.equal(opened.revision,4);
  const unavailableProduct = randomUUID();
  await http("/api/local/products/"+unavailableProduct,"PUT",{
    operationId:randomUUID(),expectedRevision:0,name:"部分讀取範例"
  });
  const status=await http("/api/local/source-catalog/status");
  assert.equal(status.available,true,JSON.stringify(status));
  assert.equal(status.workflow_count,31);
  const before = await http(base+"/planning");
  await verifyReadOnlyCatalog(base);
  await verifyReplicaPublication(unavailableProduct);
  assert.deepEqual(await http(base+"/planning"),before);
  assert.deepEqual(await http("/api/local/source-catalog/status"),status);
  browser=await chromium.launch(process.env.BOARD_BROWSER_PATH?{executablePath:process.env.BOARD_BROWSER_PATH}:{channel:process.platform==="win32"?"msedge":"chrome"});
  const page=await browser.newPage();page.setDefaultTimeout(10000);
  const faults=[];page.on("pageerror",err=>faults.push(err.message));
  const beforeOverview=await http(base+"/planning");
  assert.deepEqual([beforeOverview.product.revision,beforeOverview.backlog.revision,
    beforeOverview.workflows[0].revision,beforeOverview.delivery.revision],[1,1,4,0]);
  const summary=await http(base+"/overview");
  assert.deepEqual(summary.catalog,{revision:0,coverage:"unknown",observed_at:null});
  assert.equal(summary.active_workflows[0].pbi_count,1);
  assert.equal(summary.workflow_count,1);
  assert.equal(summary.can_plan,true);
  await page.route("**/api/local/products/"+unavailableProduct+"/overview",
    route=>route.fulfill({status:503,contentType:"application/json",body:'{"error":"read_unavailable"}'}));
  await page.goto(board.url);
  await page.getByRole("alert").filter({hasText:"有 1 個產品讀取失敗"}).waitFor();
  await page.getByRole("article").filter({has:page.getByRole("heading",{name:"部分讀取範例",exact:true})})
    .getByRole("alert").filter({hasText:"此產品的工作流暫時無法讀取"}).waitFor();
  await page.getByText("待決事項 · 採用哪個方案",{exact:true}).waitFor();
  await page.getByText("已讀取 1 個產品 · 共 1 個工作流 · 1 個執行中",{exact:true}).waitFor();
  await page.getByRole("link",{name:/有阻礙或待決/}).click();
  await page.getByText("待決事項 · 採用哪個方案",{exact:true}).waitFor();
  await page.keyboard.press("Control+k");
  const search = page.getByRole("dialog");
  await search.getByLabel("搜尋關鍵字").fill("同一份工作");
  assert.equal(new URL(await search.getByRole("link",{name:/同一份工作/}).getAttribute("href"), board.url).searchParams.get("item"), item);
  await search.getByLabel("搜尋關鍵字").fill("核對週日");
  assert.equal(new URL(await search.getByRole("link",{name:/核對週日資料/}).getAttribute("href"), board.url).searchParams.get("workflow"), "W1");
  await page.keyboard.press("Escape");
  await search.waitFor({state:"hidden"});
  assert.deepEqual(await http(base+"/planning"),beforeOverview);
  await page.getByRole("link",{name:"核對週日資料"}).click();
  await page.getByText("保留來源選取版本",{exact:false}).first().waitFor();
  await page.getByText("管理與資料",{exact:true}).click();
  await page.getByRole("link",{name:"固定來源目錄"}).click();
  await page.getByRole("status").filter({hasText:"顯示第 1 至 30 筆"}).waitFor();
  assert.equal(await page.getByRole("list",{name:"來源工作清單"}).getByRole("listitem").count(),30);
  await page.getByRole("button",{name:"下一頁"}).click();
  await page.getByRole("status").filter({hasText:"第 31 至 31 筆"}).waitFor();
  await page.getByLabel("搜尋",{exact:true}).fill("no-fixed-match");
  await page.getByRole("button",{name:"套用篩選"}).click();
  await page.getByText("沒有符合條件的工作",{exact:true}).waitFor();
  await page.getByLabel("搜尋",{exact:true}).fill("固定來源工作");
  await page.getByRole("button",{name:"套用篩選"}).click();
  await page.getByRole("button",{name:"固定來源工作"}).click();
  const fixed=page.getByRole("region",{name:"來源工作詳情"});
  for (const value of ["ID W1","原始狀態 未記錄","對應狀態 deferred","類型 audit","負責 skill inspector",
    "任務完成 1/2（僅計已辨識任務）","文件 3","2026-09-23T16:10:34+00:00"])
    await fixed.getByText(value,{exact:true}).waitFor();
  let originalReads=0;
  page.on("request",req=>{if(new URL(req.url()).pathname.endsWith("/source-catalog/document"))originalReads++;});
  await fixed.getByRole("button",{name:"任務",exact:true}).click();
  await fixed.getByRole("heading",{name:"核對貨架",exact:true}).waitFor();
  await fixed.getByText("原始狀態 done（歷史狀態）",{exact:true}).waitFor();
  await fixed.getByText("原始狀態 waiting",{exact:true}).waitFor();
  await fixed.getByText("fixture-model",{exact:true}).waitFor();
  await fixed.getByRole("button",{name:"保留未解析的任務原文"}).waitFor();
  for(const [tab,value] of [["日誌","已重新讀回首頁"],["交接","請檢查翌日紀錄"],["證據","掃描器列印 3 行"]]){
    await fixed.getByRole("button",{name:tab,exact:true}).click();
    await fixed.getByText(value,{exact:true}).waitFor();
  }
  await fixed.getByRole("button",{name:"文件",exact:true}).click();
  assert.equal(originalReads,0);
  assert.equal(await fixed.getByRole("link",{name:"開啟來源原件"}).getAttribute("href"),
    "https://example.invalid/fixture/blob/"+dataset+"/docs/W1/plan.png");
  const report=fixed.getByRole("listitem").filter({hasText:"交接原文"});
  await report.getByRole("button",{name:"閱讀第 1 版"}).click();
  const original=page.getByRole("article",{name:"已核對文件"});
  await original.getByRole("heading",{name:"接手時先查來源版本。"}).waitFor();
  await original.getByRole("button",{name:"統計原件"}).click();
  await original.getByRole("alert").filter({hasText:"重複鍵"}).waitFor();
  await original.getByText("9007199254740993456789",{exact:true}).waitFor();
  assert.equal(await original.locator("pre").innerText(),stats);
  const readyToDownload=page.waitForEvent("download");
  await original.getByRole("button",{name:"下載已核對原檔"}).click();
  const downloaded=await readyToDownload;
  assert.equal(downloaded.suggestedFilename(),"stats.json");
  const chunks=[];
  for await(const chunk of await downloaded.createReadStream()) chunks.push(chunk);
  assert.equal(Buffer.concat(chunks).toString("utf8"),stats);
  let signalSlow,startLate;
  const intercepted=new Promise(resolve=>signalSlow=resolve), resumeLate=new Promise(resolve=>startLate=resolve);
  await page.route("**/source-catalog/document?*",async route=>{
    if(new URL(route.request().url()).searchParams.get("doc")!=="D1")return route.continue();
    const response=await route.fetch();
    signalSlow(); await resumeLate;
    try { await route.fulfill({response}); } catch (err) { if(!/abort|cancel|closed|Invalid Interception/i.test(err.message))throw err; }
  });
  await report.getByRole("button",{name:"閱讀第 1 版"}).click();
  await intercepted;
  await fixed.getByRole("listitem").filter({hasText:"統計原件"}).getByRole("button",{name:"閱讀第 1 版"}).click();
  await original.getByText("9007199254740993456789",{exact:true}).waitFor();
  startLate(); await page.unrouteAll({behavior:"wait"});
  assert.equal(await original.getByRole("heading",{name:"接手時先查來源版本。"}).count(),0);
  await verifyDeliveryIndependence(page,unavailableProduct);
  assert.deepEqual(faults,[]);
  // A task saved through the CLI can be read through MCP without inventing a plan document.
  const draftRef={...ref,workflow_id:"draft-first"};
  await http(base+"/workflows/draft-first/operations/create-draft","PUT",{
    type:"workflow.create",expectedRevision:0,title:"先新增任務",goal:"跨入口核對計畫依據",pbis:[]});
  const addTask=structuredClone(plan);
  addTask.workflow_ref=draftRef;
  addTask.operation_id="add-before-plan";
  addTask.payload.plan=null;
  addTask.payload.task_changes[0].definition.plan_basis=null;
  const taskFile=join(directory,"add-task.json");
  await writeFile(taskFile,JSON.stringify(addTask));
  assert.equal((await cli("submit","--file",taskFile)).data.revision,2);
  const unbound=await call("tools/call",{name:"board_task_read",arguments:{...envelope,query:"task.read",
    payload:{workflow_ref:draftRef,task_id:"T1",definition_revision:1,at_revision:2}}});
  assert.equal(unbound.isError,false,JSON.stringify(unbound));
  assert.equal(unbound.structuredContent.definition.plan_basis,null);
  assert.equal(unbound.structuredContent.summary.plan_basis,null);
  assert.equal(unbound.structuredContent.summary.ready,false);
  const bind=await call("tools/call",{name:"board_plan_revise",arguments:{...plan,workflow_ref:draftRef,
    operation_id:"bind-first-plan",expected_revision:2,payload:{...plan.payload,task_changes:[],unaffected_task_ids:["T1"]}}});
  assert.equal(bind.isError,false,JSON.stringify(bind));
  const bound=await cli("task","--workflow","draft-first","--task","T1","--definition-revision","2","--at-revision","3");
  assert.deepEqual(bound.data.definition.plan_basis,plan.payload.task_changes[0].definition.plan_basis);
  assert.equal(bound.data.summary.ready,true);
  const references = givenTwoReferencesWithDifferentAvailability();
  const cited = await whenTwoWorkflowsCiteTheSameReferences(ref, references);
  await thenEachHandoffIdentifiesOnlyTheUnresolvedReference(cited, references);
  console.log("PASS FT-Q11 two workflows retain both external references and report only the missing one");
  console.log("PASS YARP, cross-product overview, native PBI link, CLI replay, MCP handoff, pinned catalog and exact document");
} finally {
  rpc?.stdin.end();
  rpc?.kill();
  await browser?.close();
  await board.stop();
}
