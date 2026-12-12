import assert from "node:assert/strict";
import {mkdir, mkdtemp, readFile} from "node:fs/promises";
import {tmpdir} from "node:os";
import {join} from "node:path";
import {createHash, randomBytes} from "node:crypto";
import {chromium} from "playwright-core";
import {startBoard} from "../../Tooling/Local/run.mjs";
import {verifyPlanningLinks} from "./planning-browser.mjs";

const scratch = process.env.BOARD_BROWSER_SCRATCH || tmpdir();
await mkdir(scratch, {recursive:true});
const fixture = await mkdtemp(join(scratch,"collaboration-browser-"));
const project = crypto.randomUUID();
const workflow = "clinical-schedule";
const workflowRef = {store_id:"local", namespace:"personal", record_kind:"collaboration", project_id:project, workflow_id:workflow};
const profile = {service_contract_version:"workflow-board/collaboration/2", schema_version:"2.0"};
const bindings = new Map();
function binding(index, subject, id, caps, options={}) {
  const token = randomBytes(32).toString("base64url");
  const fields = {TokenSha256:createHash("sha256").update(token).digest("hex"),SubjectId:subject,BindingId:id,
    Kind:"agent",Enabled:"true",...options,...Object.fromEntries(caps.map((c,i)=>["Capabilities__"+i,c]))};
  for (const [k,v] of Object.entries(fields)) {
    const variable = "Board__Collaboration__Bindings__"+index+"__"+k;
    bindings.set(variable,process.env[variable]);
    process.env[variable]=v;
  }
  return token;
}
const a = binding(0,"agent-A","grant-A",["read","plan","execute"]);
const rotatedA = binding(1,"agent-A","grant-A",["read","plan","execute"]);
const b = binding(2,"agent-B","grant-B",["read","plan","execute"]);
const reader = binding(3,"agent-R","grant-R",["read"]);
const revoked = binding(4,"retired","old",["read","plan"],{Enabled:"false"});
const expired = binding(5,"expired","expired",["read"],{ExpiresAt:"2000-01-01T00:00:00Z"});
let browser, board;
try {
  board = await startBoard({port:0,database:join(fixture,"board.sqlite")});
  async function send(url, body, method="POST") {
    const r = await fetch(board.url+url,{method,headers:{"Content-Type":"application/json"},body:JSON.stringify(body)});
    const data = await r.json();
    assert.ok(r.ok,JSON.stringify(data));
    return data;
  }
  await send("/api/local/products/"+project,{name:"預約產品",operationId:crypto.randomUUID(),expectedRevision:0},"PUT");
  await send("/api/local/products/"+project+"/workflows/"+workflow+"/operations/first",
    {type:"workflow.create",expectedRevision:0,title:"預約流程",goal:"排定時段",pbis:[]},"PUT");
  async function bound(path,body,token,method="POST") {
    const res = await fetch(board.url+path,{method,headers:{"Content-Type":"application/json",Authorization:"Bearer "+token},body:JSON.stringify(body)});
    return {status:res.status,body:await res.json()};
  }
  const cmdPath="/api/local/collaboration/commands", queryPath="/api/local/collaboration/queries";
  const cmd = {...profile,workflow_ref:{...workflowRef,workflow_id:"bound-workflow"},operation_id:"tokens",expected_revision:0,
    command:"workflow.create",payload:{title:"獨立身分",goal:"核對綁定",scope:{included:"當地資料",excluded:""},skill:{id:"test",version:null},external_work_refs:[]}};
  const first = await bound(cmdPath,cmd,a);
  assert.equal(first.status,200,JSON.stringify(first.body));
  assert.deepEqual(first.body.actor,{kind:"agent",subject_id:"agent-A",binding_id:"grant-A"});
  assert.deepEqual((await bound(cmdPath,cmd,rotatedA)).body,first.body);
  assert.equal((await bound(cmdPath,cmd,b)).body.error,"operation_payload_conflict");
  assert.equal((await bound(cmdPath,cmd,reader)).status,403);
  const lookup={...profile,query:"operation.get",payload:{workflow_ref:cmd.workflow_ref,operation_id:"tokens"}};
  for (const key of [expired,revoked,randomBytes(32).toString("hex")]) {
    const rejected = await bound(queryPath,lookup,key);
    assert.equal(rejected.status,401);
    assert.equal(rejected.body.receipt,undefined);
    assert.equal(rejected.body.current_revision,undefined);
  }
  const planPath="/api/local/products/"+project+"/workflows/bound-plan/operations/plan";
  const plan={type:"workflow.create",expectedRevision:0,title:"介面身分",goal:"規劃檢查",pbis:[]};
  assert.equal((await bound(planPath,plan,reader,"PUT")).status,403);
  assert.deepEqual((await bound(planPath,plan,b,"PUT")).body.actor,{kind:"agent",subject_id:"agent-B",binding_id:"grant-B"});
  console.log("PASS scoped command/Planning bearer identities, rotation, revocation and expiration");
  browser = await chromium.launch(process.env.BOARD_BROWSER_PATH ? {executablePath:process.env.BOARD_BROWSER_PATH}
    : {channel:process.platform === "win32"?"msedge":"chrome"});
  const page = await browser.newPage();
  const errors = [];
  page.on("pageerror", e=>errors.push(e.message));
  page.setDefaultTimeout(15000);
  await page.goto(board.url+"/?board=workflows&workflow="+workflow+"#"+project);
  const section = page.getByRole("region",{name:"工作詳情"});
  const button = name=>section.getByRole("button",{name,exact:true});
  await button("協作操作").click();
  await section.getByLabel("計畫原文").fill("檢查時段\n結束");
  await section.getByLabel("新增任務 ID（可留空）").fill("T1");
  await section.getByLabel("任務名稱").fill("檢查時段");
  await section.getByLabel("任務說明").fill("核對每週可用時段");
  await section.getByLabel("完成條件（每行一項）").fill("涵蓋週日");
  await button("修訂計畫與任務").click();
  async function context() {
    return send("/api/local/collaboration/queries",{...profile,query:"workflow.context",payload:{workflow_ref:workflowRef,limit:20}});
  }
  async function revision(rev) {
    await section.getByText(new RegExp(" · r"+rev+" · "+workflow+"$")).waitFor();
    await section.getByLabel("選擇操作").waitFor();
    assert.equal((await context()).revision,rev);
  }
  await revision(2);
  await section.getByLabel("選擇操作").selectOption("workflow.start");
  await button("開始工作").click(); await revision(3);
  await section.getByLabel("選擇操作").selectOption("task.claim");
  await button("認領任務").click(); await revision(4);
  await section.getByLabel("選擇操作").selectOption("task.complete");
  await section.getByLabel("成果或進度摘要").fill("已確認");
  await section.getByLabel("依工作定義順序，每行說明一項完成條件的成果").fill("週日無可用時段");
  await button("提交任務成果").click(); await revision(5);
  await button("工作內容").click();
  await button("檢查時段").click();
  await section.getByText("週日無可用時段",{exact:true}).waitFor();
  await button("收合任務").click();
  assert.equal(await button("檢查時段").evaluate(el=>el===document.activeElement),true);
  await button("plan · r1").click();
  await section.locator("pre").filter({hasText:"檢查時段\n結束"}).waitFor();
  await button("審閱草稿").click();
  await button("檢查時段 · r1").click();
  await section.getByLabel("建議處置").selectOption("accept");
  await section.getByLabel("審閱意見").fill("已核對週日的資料。");
  await button("確認審閱草稿").click();
  const received = page.waitForEvent("download");
  await button("下載未送出草稿").click();
  const download = await received;
  const draft = JSON.parse(await readFile(await download.path(),"utf8"));
  assert.equal(draft.format,"workflow-board/review-draft/1");
  assert.equal(draft.status,"unsent");
  assert.deepEqual(draft.workflow_ref,workflowRef);
  assert.deepEqual(draft.target,{kind:"task",id:"T1",revision:1});
  assert.equal(draft.snapshot_revision,5);
  page.once("dialog",dialog=>dialog.dismiss());
  await button("工作內容").click();
  assert.equal(await section.getByLabel("審閱意見").inputValue(),"已核對週日的資料。");
  assert.equal(await button("下載未送出草稿").count(),1);
  await section.getByLabel("審閱意見").fill("修訂意見");
  assert.equal(await button("下載未送出草稿").count(),0);
  page.once("dialog",dialog=>dialog.dismiss());
  await page.getByRole("navigation",{name:"看板導覽"}).getByRole("button",{name:"Scrum Board",exact:true}).click();
  assert.equal(await section.getByLabel("審閱意見").inputValue(),"修訂意見");
  page.once("dialog",dialog=>dialog.accept());
  await button("工作內容").click();
  await button("審閱草稿").click();
  assert.equal(await section.getByLabel("審閱意見").count(),0);
  assert.equal((await context()).revision,5);
  assert.deepEqual(errors,[]);
  console.log("PASS gateway workflow plan, task execution, exact document and unsent review draft");
  await verifyPlanningLinks(page,board,project,send);
  assert.deepEqual(errors,[]);
  console.log("PASS real Planning DTO, scoped PBI round trips, saved versions, lost reply recovery and incomplete reads");
  await browser.close();
  browser = undefined;
  await board.stop();
  board = undefined;
  process.env.Board__Collaboration__Bindings__0__Enabled = "false";
  board = await startBoard({port:0,database:join(fixture,"board.sqlite")});
  assert.equal((await bound(queryPath,lookup,a)).status,401);
  assert.equal((await bound(cmdPath,cmd,a)).status,401);
  assert.deepEqual((await bound(cmdPath,cmd,rotatedA)).body,first.body);
  console.log("PASS revoked actor credential cannot read or replay an existing operation after restart");
} finally {
  await browser?.close();
  await board?.stop();
  for (const [name,value] of bindings) {
    if (value===undefined) delete process.env[name]; else process.env[name]=value;
  }
}
