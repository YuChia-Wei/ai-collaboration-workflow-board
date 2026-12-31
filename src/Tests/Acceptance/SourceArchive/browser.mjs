import assert from "node:assert/strict";
import { execFile } from "node:child_process";
import { createHash, randomBytes } from "node:crypto";
import { mkdir, mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { chromium } from "playwright-core";
import { startBoard } from "../board.mjs";

const scratch = process.env.BOARD_BROWSER_SCRATCH || tmpdir();
await mkdir(scratch, {recursive:true});
const fixture = await mkdtemp(join(scratch,"source-acceptance-"));
const product = crypto.randomUUID();
const wire = {service_contract_version:"workflow-board/source-replica/1",schema_version:"1.0",
  project_ref:{store_id:"local",namespace:"personal",project_id:product}};
const ids = {source_id:"local-files",workflow_id:"WF-001",source_revision:"r-2026"};
const payload = {...ids,offset:0,limit:20};
const q = {...wire,query:"replica.board",payload};
const checked = [];
let board, browser, page, activateRequest;
const reader = randomBytes(32).toString("hex"), planner = randomBytes(32).toString("hex");
const envChanges = [];
for(const [index, token] of [reader,planner].entries()) {
  const values = { TokenSha256:createHash("sha256").update(token).digest("hex"),SubjectId:"agent",Kind:"agent",
    BindingId:index ? "planning-session":"read-session",Capabilities__0:"read",...(index && {Capabilities__1:"plan"}) };
  for(const [name,value] of Object.entries(values)){
    const key="Board__Collaboration__Bindings__"+index+"__"+name;
    envChanges.push([key,process.env[key]]); process.env[key]=value;
  }
}
function client(executable, args, input, expectedExit = 0, token) {
  return new Promise((resolve,reject) => {
    const child = execFile(process.execPath,[fileURLToPath(new URL(executable,import.meta.url)),...args],
      {windowsHide:true,timeout:20000,env:{...process.env,BOARD_ENDPOINT:board.url,BOARD_PROJECT_ID:product,...(token && {WORKFLOW_BOARD_TOKEN:token})}},(err,out,stderr) => {
        if((err?.code ?? 0) !== expectedExit) reject(new Error(stderr + " " + out)); else resolve(out.trim());
      });
    child.stdin.end(input);
  });
}
try {
  const files = join(fixture,"selected");
  await mkdir(join(files,"tasks"),{recursive:true});
  const original = Buffer.from('{"id":"done-1","title":"診所選擇","status":"done","status":"done","result":{"summary":"結果原文"}}');
  await writeFile(join(files,"tasks","choice.json"),original);
  await writeFile(join(files,"tasks","conflict.json"),'{"id":"ambiguous","status":"done","status":"todo"}');
  await writeFile(join(files,"tasks","malformed.json"),"{broken");
  await writeFile(join(files,"empty.txt"),new Uint8Array());
  await writeFile(join(files,"report.md"),"# 閱讀報告\n\n[查看固定版本卡片](tasks/choice.json)\n\n[查看空檔](empty.txt)");
  const binary = Buffer.from([0,1,255,42]);
  await writeFile(join(files,"binary.dat"),binary);
  board = await startBoard({port:0,database:join(fixture,"board.sqlite")});
  const create = await fetch(board.url+"/api/local/products/"+product,{method:"PUT",headers:{"Content-Type":"application/json"},
    body:JSON.stringify({operationId:crypto.randomUUID(),expectedRevision:0,name:"來源驗收"})});
  assert.equal(create.status,200);
  browser = await chromium.launch(process.env.BOARD_BROWSER_PATH ? {executablePath:process.env.BOARD_BROWSER_PATH}
    : {channel:process.platform === "win32" ? "msedge":"chrome"});
  page = await browser.newPage();
  page.setDefaultTimeout(15000);
  const faults = [];
  page.on("pageerror",err=>faults.push(err.message));
  await page.goto(board.url+"/?board=sources#"+product);
  await page.setViewportSize({width:320,height:780});
  await page.getByText("目前此專案尚無已發布的來源副本。").waitFor();
  assert.equal(await page.evaluate(() => document.documentElement.scrollWidth),320);
  await page.setViewportSize({width:1280,height:800});
  await page.getByRole("button",{name:"本地 Manifest 與檔案匯入"}).click();
  await page.getByPlaceholder("例如 logical-0001 或 commit SHA").fill(ids.source_revision);
  await page.locator("input[webkitdirectory]").setInputFiles(files);
  // Lose activation after commit. Recovery must query its receipt without publishing a second time.
  await page.route("**/api/local/source-replica/commands",async route=>{
    const envelope = route.request().postDataJSON();
    checked.push(envelope.command);
    if(envelope.command === "replica.activate") { activateRequest = envelope; assert.equal((await route.fetch()).status(),200); return route.abort(); }
    return route.continue();
  });
  await page.getByRole("button",{name:/開始安全暫存與啟用/}).click();
  await page.getByText("投影不完整 (projection_complete: false)",{exact:true}).waitFor();
  await page.getByText("診所選擇",{exact:true}).waitFor();
  await page.getByText("原始狀態：done",{exact:true}).waitFor();
  await page.getByText("成果 · 結果原文",{exact:true}).waitFor();
  await page.getByRole("button",{name:"驗證完整 Manifest 雜湊"}).click();
  await page.getByText("重建 Manifest 雜湊與檔案數皆驗證通過",{exact:true}).waitFor();
  assert.deepEqual(checked,["replica.begin","replica.chunk.put","replica.activate"]);
  await page.getByRole("button",{name:/Manifest 檔案與驗證下載/}).click();
  for(const [name,bytes] of [["empty.txt",Buffer.alloc(0)],["binary.dat",binary],["tasks/choice.json",original]]) {
    const row = page.getByRole("row").filter({hasText:name});
    const download = page.waitForEvent("download");
    await row.getByRole("button",{name:"驗證下載"}).click();
    assert.deepEqual(await readFile(await (await download).path()),bytes);
  }
  const report = page.getByRole("row").filter({hasText:"report.md"});
  await report.getByRole("button",{name:"預覽",exact:true}).click();
  await page.getByRole("heading",{name:"閱讀報告",exact:true}).waitFor();
  // A later document selection must remain visible after an earlier chunk arrives.
  const slow = Promise.withResolvers(), release = Promise.withResolvers();
  await page.route("**/api/local/source-replica/queries",async route=>{
    if(route.request().postDataJSON().query==="replica.chunks.read") {
      const response = await route.fetch();
      slow.resolve(); await release.promise; await route.fulfill({response}); return;
    }
    return route.continue();
  });
  await page.getByRole("button",{name:"查看固定版本卡片",exact:true}).click();
  await slow.promise;
  await page.getByRole("button",{name:"查看空檔",exact:true}).click();
  const emptyPreview = page.getByText("已驗證原文預覽：empty.txt",{exact:true});
  await emptyPreview.waitFor();
  release.resolve();
  await page.waitForLoadState("networkidle");
  assert.equal(await emptyPreview.isVisible(),true,"Earlier file read replaced the selected empty.txt");
  await page.unroute("**/api/local/source-replica/queries");
  await report.getByRole("button",{name:"預覽",exact:true}).click();
  await page.getByRole("button",{name:"查看固定版本卡片",exact:true}).click();
  await page.getByText("已驗證原文預覽：tasks/choice.json",{exact:true}).waitFor();
  const expected = await (await fetch(board.url+"/api/local/source-replica/queries",{method:"POST", headers:{"Content-Type":"application/json"},body:JSON.stringify(q)})).json();
  assert.equal(expected.complete,true);
  assert.equal(expected.projection_complete,false);
  assert.equal(expected.issue_count,2);
  assert.deepEqual(expected.tasks.map(t=>[t.id,t.result_summary]),[["done-1","結果原文"]]);
  assert.equal(expected.revision,1);
  async function boundRequest(token, route, envelope) {
    return fetch(board.url+"/api/local/source-replica/"+route, {method:"POST",headers:{
      "Content-Type":"application/json", Authorization:"Bearer "+token},body:JSON.stringify(envelope)});
  }
  const caps = await boundRequest(reader,"queries",{...wire,query:"replica.capabilities",payload:{}});
  assert.deepEqual((await caps.json()).commands,[]);
  const readByBinding = await boundRequest(reader,"queries",q);
  assert.deepEqual(await readByBinding.json(),expected);
  assert.equal((await boundRequest(reader,"commands",activateRequest)).status,403);
  const wrongPrincipal = await boundRequest(planner,"commands",activateRequest);
  assert.equal(wrongPrincipal.status,409);
  assert.equal((await wrongPrincipal.json()).error,"operation_payload_conflict");
  const file = join(fixture,"query.json");
  await writeFile(file,JSON.stringify(q));
  const cli = JSON.parse(await client("../../../Clients/WorkflowBoard.Cli/main.mjs",
    ["query","--file",file,"--project",product,"--endpoint",board.url,"--json"]));
  assert.deepEqual(cli.data,expected);
  // The same operation ID and target with a different manifest is a definite rejection.
  const conflict = {...activateRequest,payload:{...activateRequest.payload,manifest_hash:"sha256:"+"0".repeat(64)}};
  const conflictFile = join(fixture,"changed-command.json");
  await writeFile(conflictFile,JSON.stringify(conflict));
  const rejected = JSON.parse(await client("../../../Clients/WorkflowBoard.Cli/main.mjs",
    ["submit","--file",conflictFile,"--project",product,"--endpoint",board.url,"--json"],undefined,4));
  assert.equal(rejected.status,"rejected");
  assert.equal(rejected.error.code,"operation_payload_conflict");
  const forbidden = JSON.parse(await client("../../../Clients/WorkflowBoard.Cli/main.mjs",
    ["submit","--file",conflictFile,"--project",product,"--endpoint",board.url,"--json"],undefined,4,reader));
  assert.equal(forbidden.error.code,"plan_required");
  const messages = [
    {jsonrpc:"2.0",id:1,method:"initialize",params:{protocolVersion:"2025-11-25",capabilities:{},clientInfo:{name:"acceptance",version:"1"}}},
    {jsonrpc:"2.0",method:"notifications/initialized"},
    {jsonrpc:"2.0",id:2,method:"tools/call",params:{name:"source_replica_board",arguments:q}}
  ].map(JSON.stringify).join("\n")+"\n";
  const responses = (await client("../../../Clients/WorkflowBoard.Mcp/main.mjs",[],messages)).split(/\r?\n/).map(JSON.parse);
  const mcp = responses.find(r=>r.id===2).result;
  assert.equal(mcp.isError,false,JSON.stringify(mcp));
  assert.deepEqual(mcp.structuredContent,expected);
  assert.deepEqual(faults,[]);
  console.log("Source replica YARP upload, receipt recovery, verified downloads and CLI/MCP board read passed");
} catch (e) {
  console.error("來源副本驗收畫面", (await page?.locator("main").innerText().catch(()=>""))?.slice(-2200));
  throw e;
} finally {
  for (const [key,value] of envChanges) { if(value === undefined) delete process.env[key]; else process.env[key]=value; }
  await browser?.close(); await board?.stop(); await rm(fixture,{force:true,recursive:true});
}
