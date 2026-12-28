import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";

// FT-U04. Equal revisions cannot protect against writing A's form to newly selected B.
async function verifySelection(page, origin, product) {
  const api=origin+"/api/local/products/"+product+"/records/human";
  for (const id of ["one","two"]) {
    const response=await fetch(api+"/commands",{method:"POST",headers:{"Content-Type":"application/json"},
      body:JSON.stringify({service_contract_version:"framework-board/1",workflow_id:id,
        operation_id:"create-"+id,expected_revision:0,type:"create_workflow",
        payload:{title:"人工清點-"+id,goal:"清點",workflow_kind:"review",owner_skill:"ops",
          authorized_scope:"機房",next_step:"核對",next_owner:"ops"}})});
    assert.equal((await response.json()).revision,1);
  }
  await page.goto(origin+"/?board=records#"+product);
  await page.getByRole("button",{name:/人工清點-one/}).click();
  await page.locator("#wr-up-title").fill("未存草稿");
  const second=api+"/workflows/two/context";
  const pending=Promise.withResolvers();
  await page.route(second,async route=>{
    await pending.promise;
    await route.fulfill({status:503,json:{error:"offline"}});
  },{times:1});
  const details=page.getByRole("main",{name:"工作紀錄詳細內容"});
  try {
    await page.getByRole("button",{name:/人工清點-two/}).click();
    await details.getByText(/正在載入工作紀錄詳情/).waitFor();
    assert.equal(await details.locator("form").count(),0);
    assert.equal(await details.getByText("人工清點-one").count(),0);
  } finally { pending.resolve(); }
  await details.getByRole("alert").filter({hasText:"offline"}).waitFor();
  assert.equal(await details.locator("form").count(),0);
  await page.getByRole("button",{name:/人工清點-two/}).click();
  await page.locator("#wr-up-title").waitFor();
  assert.equal(await page.locator("#wr-up-title").inputValue(),"人工清點-two");
  assert.equal((await (await fetch(second)).json()).workflow.revision,1);
}

async function openLocal(page,origin,id,token) {
  await page.goto(origin+"/?board=records&session="+id+"#"+id);
  await page.getByRole("button",{name:"本機可攜紀錄",exact:true}).click();
  await page.locator("#wr-local-token").fill(token);
}

export async function verifyRecordForms(page,origin,product,writer,target,restorer) {
  await verifySelection(page,origin,product);
  await openLocal(page,origin,product,writer);
  await page.getByText(/依命名空間保存工作步驟、文件與附件/).waitFor();
  const click=name=>page.getByRole("button",{name,exact:true}).click();
  const details=page.getByRole("main",{name:"工作紀錄詳細內容"});
  const submit=async (name,revision)=>{
    const response=page.waitForResponse(r=>r.url().includes("/records/local/commands?"));
    await click(name);
    const result=await response;
    assert.equal(result.status(),200,await result.text());
    assert.equal((await result.json()).revision,revision);
    await details.locator("code").filter({hasText:new RegExp("^"+revision+"$")}).first().waitFor();
  };

  // LR-01..04. All mutations start in the actual portable forms.
  await click("新增工作紀錄");
  await page.getByLabel("紀錄編號",{exact:true}).waitFor();
  for (const [key,value] of Object.entries({id:"portable",title:"可攜盤點",goal:"記錄結果",scope:"機房",
    repo:"inventory",branch:"main",commit:"r77",policy:"3",template:"5",next:"執行",nextowner:"ops"})) {
    await page.locator("#wr-cw-"+key).fill(value);
  }
  await submit("儲存紀錄",1);
  await page.getByText("已建立工作紀錄。").waitFor();
  await page.locator("#wr-up-next").fill("核對設備");
  await page.locator("#wr-up-status").selectOption("active");
  await submit("儲存變更",2);
  await page.getByRole("tab",{name:/^步驟/}).click();
  for(const [key,value] of Object.entries({id:"check",title:"確認設備",owner:"ops",order:"7"}))
    await page.locator("#wr-task-"+key).fill(value);
  await submit("提交新增步驟",3);
  await page.locator("#wr-tr-task").selectOption("check");
  await page.locator("#wr-tr-status").selectOption("active");
  await submit("更新步驟狀態",4);
  await page.locator("#wr-tab-evidence").click();
  for(const [key,value] of Object.entries({id:"proof",commit:"r77",cmd:"清點",result:"一台",
    env:'{"serial":9007199254740993}'}))
    await page.locator("#wr-ev-"+key).fill(value);
  await submit("提交證據",5);
  await page.locator("#wr-tab-tasks").click();
  await page.locator("#wr-tr-task").selectOption("check");
  await page.locator("#wr-tr-status").selectOption("completed");
  await page.locator("#wr-tr-summary").fill("盤點完畢");
  await page.getByRole("checkbox",{name:/proof/}).check();
  await submit("更新步驟狀態",6);
  await details.getByText(/盤點完畢/).first().waitFor();
  const context=await fetch(origin+"/api/local/products/"+product+"/records/local/workflows/portable/context?namespace=demo",
    {headers:{Authorization:"Bearer "+writer}});
  const {workflow}=await context.json();
  assert.deepEqual(workflow.source,{repo:"inventory",branch:"main",commit:"r77"});
  assert.equal(workflow.policy_version,"3");
  assert.equal(workflow.template_version,"5");
  assert.equal(workflow.next_step,"核對設備");
  assert.equal(workflow.status,"active");
  assert.equal(workflow.steps.check.order,7);
  assert.equal(workflow.steps.check.status,"completed");
  assert.equal(workflow.steps.check.result,"盤點完畢");
  assert.deepEqual(workflow.steps.check.evidence_ids,["proof"]);

  // LP-04 and FT-X01. Check the actual downloaded bytes before the destination verifies the digest.
  await click("匯出與還原");
  const download=page.waitForEvent("download");
  await click("下載 workflow-portable JSON");
  const file=await (await download).path();
  const text=await readFile(file,"utf8");
  assert.match(text,/"serial":9007199254740993/);
  assert.ok(!text.includes(writer));
  assert.ok(!JSON.stringify(await page.evaluate(()=>[localStorage,sessionStorage])).includes(writer));

  // Changing either binding or namespace must remove the previous list, context and forms.
  await page.locator("#wr-local-ns").fill("forbidden");
  await page.getByRole("alert").filter({hasText:"forbidden"}).waitFor();
  assert.equal(await page.getByText("可攜盤點").count(),0);
  await page.locator("#wr-local-ns").fill("demo");
  await page.getByRole("button",{name:/可攜盤點/}).click();
  await page.locator("#wr-up-next").waitFor();
  await click("清除");
  assert.equal(await page.getByText("可攜盤點").count(),0);
  assert.equal(await page.locator("#wr-up-next").count(),0);

  await openLocal(page,origin,target,restorer);
  await click("匯出與還原");
  await page.locator("#wr-import-file").setInputFiles(file);
  await click("執行 Preflight 檢查（POST /preflight）");
  await page.getByRole("checkbox",{name:/我已核對 Preflight/}).check();
  await click("確認執行還原（POST /restore）");
  await page.getByText(/還原完成！/).waitFor();
  const restored=await fetch(origin+"/api/local/products/"+target+"/records/local/export?namespace=demo",
    {headers:{Authorization:"Bearer "+restorer}});
  const copy=await restored.text();
  assert.match(copy,/"serial":9007199254740993/);
  assert.equal(JSON.parse(copy).manifest.payload_sha256,JSON.parse(text).manifest.payload_sha256);
}
