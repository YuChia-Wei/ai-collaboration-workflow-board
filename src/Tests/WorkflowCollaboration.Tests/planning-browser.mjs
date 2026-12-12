import assert from "node:assert/strict";
import {randomUUID} from "node:crypto";

export async function verifyPlanningLinks(page, board, project, send) {
  const base = "/api/local/products/" + project;
  const cardId = randomUUID();
  const timestamp = "2026-01-15T00:00:00.000Z";
  const observations = [
    {repository_id:"repo-A",issue_id:"I-12",number:12,title:"來源甲",source_version:"A-v1",observed_at:timestamp,issue_state:"open",project_status:null},
    {repository_id:"repo-B",issue_id:"I-12",number:12,title:"來源乙",source_version:"B-v1",observed_at:timestamp,issue_state:"closed",project_status:"Done"}
  ];
  async function observe(expected_revision,coverage,pbis) {
    const result = await send(base+"/catalog/operations/"+randomUUID(),{expected_revision,catalog:{coverage,observed_at:timestamp,pbis}},"PUT");
    assert.equal(result.accepted,true);
  }
  await observe(0,"partial",observations);
  await send(base+"/backlog/operations/"+randomUUID(),{type:"create",expectedRevision:0,data:{kind:"Epic",itemId:cardId,title:"院內預約"}},"PUT");
  const readPlanning = async ()=>(await page.request.get(board.url+base+"/planning")).json();
  await page.goto(board.url+"/?board=workflows#"+project);
  await page.getByRole("button",{name:"建立工作流",exact:true}).click();
  const form = page.getByTestId("create-workflow-form");
  await form.getByLabel("建立工作流時的外部項目分組").selectOption("state");
  await form.getByText("open",{exact:true}).waitFor();
  await form.getByText("closed",{exact:true}).waitFor();
  const external = form.getByRole("checkbox",{name:/repo-B.*#12.*來源乙.*closed/});
  await external.check();
  assert.equal(await form.getByRole("checkbox",{name:/repo-A.*#12/}).isChecked(),false);
  await form.getByLabel("建立工作流時的外部項目分組").selectOption("project_status");
  await form.getByText("Done",{exact:true}).waitFor();
  assert.equal(await external.isChecked(),true);
  await form.getByLabel("工作流名稱",{exact:true}).fill("跨來源工作");
  await form.getByLabel("工作流目標",{exact:true}).fill("核對兩張獨立的來源卡");

  // The write reaches the real host and commits; only the page's first response is lost.
  const attempts=[];
  let lookups=0;
  page.on("request",request=>{
    if (request.url().endsWith("/collaboration/queries") && request.postDataJSON()?.query==="operation.get") lookups++;
  });
  const routePattern = "**/workflows/*/operations/*";
  await page.route(routePattern,async route=>{
    const req=route.request();
    attempts.push({url:req.url(),body:req.postData()});
    if (attempts.length===1) {
      assert.equal((await route.fetch()).status(),200);
      await route.abort("failed");
    } else await route.continue();
  });
  const submit = form.getByRole("button",{name:"建立工作流草稿"});
  await submit.click();
  const pending = page.getByTestId("board-pending-operation");
  await pending.getByRole("button",{name:"重送相同請求"}).waitFor();
  const guid = /[a-f0-9]{8}-(?:[a-f0-9]{4}-){3}[a-f0-9]{12}/i;
  assert.doesNotMatch(await pending.innerText(),guid);
  assert.equal(await submit.isDisabled(),true);
  await pending.getByRole("button",{name:"重送相同請求"}).click();
  const details = page.getByRole("region",{name:"工作流詳情"});
  await details.getByRole("heading",{name:"跨來源工作",exact:true}).waitFor();
  assert.doesNotMatch(await details.innerText(),guid);
  assert.doesNotMatch(await page.getByTestId("board-op-receipt").innerText(),guid);
  assert.equal(lookups,1);
  assert.equal(attempts.length,2);
  assert.deepEqual(attempts[0],attempts[1]);
  await page.unroute(routePattern);
  const workflow = new URL(page.url()).searchParams.get("workflow");
  const record = async ()=>(await readPlanning()).workflows.filter(w=>w.title==="跨來源工作");
  const created = await record();
  assert.equal(created.length,1);
  assert.equal(created[0].revision,1);
  assert.equal(created[0].pbis[0].repository_id,"repo-B");
  assert.equal(created[0].pbis[0].source_version,"B-v1");

  const links = details.getByRole("button",{name:"關聯需求",exact:true});
  await links.click();
  await details.getByLabel("院內預約").check();
  await details.getByRole("button",{name:"連結所選項目"}).click();
  const native = details.getByRole("link",{name:/原生.*院內預約/});
  await native.click();
  const related = page.getByTestId("pbi-workflows");
  await related.getByText("跨來源工作",{exact:true}).waitFor();
  assert.equal(new URL(page.url()).searchParams.get("item"),cardId);
  await related.getByRole("button",{name:/跨來源工作/}).click();
  await details.getByRole("heading",{name:"跨來源工作",exact:true}).waitFor();
  assert.equal(new URL(page.url()).searchParams.get("workflow"),workflow);
  assert.equal(new URL(page.url()).searchParams.has("item"),false);
  const saved = details.getByRole("link",{name:/外部.*repo-B.*來源乙/});
  await links.click();
  await saved.click();
  assert.equal(new URL(page.url()).searchParams.get("issue"),"I-12");
  await related.getByText(/狀態：closed/).waitFor();
  await related.getByRole("button",{name:/跨來源工作/}).click();
  await details.getByRole("heading",{name:"跨來源工作",exact:true}).waitFor();
  assert.equal(new URL(page.url()).searchParams.has("repo"),false);
  await observe(1,"complete",[]);
  await links.click();
  await saved.locator("..").getByRole("button",{name:"解除關聯"}).click();
  await details.getByText("工作流版本 3",{exact:true}).waitFor();
  const history = details.locator("details").filter({hasText:"建立與關聯歷史"});
  await history.locator("summary").click();
  await history.getByRole("link",{name:/外部.*repo-B.*來源乙/}).last().click();
  await page.getByText(/歷史選取快照 · repo-B · B-v1/).waitFor();
  await related.getByText(/歷史儲存版本：B-v1/).waitFor();
  await related.getByRole("button",{name:/跨來源工作/}).click();
  await details.getByRole("heading",{name:"跨來源工作",exact:true}).waitFor();
  const [stored] = await record();
  assert.deepEqual(stored.history.map(e=>e.action),["created","linked","unlinked"]);
  assert.equal(stored.pbis[0].item_id,cardId);

  // A malformed successful response must be distinguishable from an empty product.
  await page.route("**/planning",route=>route.fulfill({json:{product:{id:project},workflows:[]}}),{times:1});
  await details.getByRole("button",{name:"重新讀取工作流"}).click();
  await page.getByText(/產品規劃資料缺漏/).waitFor();
  await page.getByRole("button",{name:"重試",exact:true}).click();
  await details.getByRole("heading",{name:"跨來源工作",exact:true}).waitFor();
  await links.click();
  await native.click();
  await related.getByRole("button",{name:"建立工作流",exact:true}).click();
  await related.getByPlaceholder("工作流名稱（選填）").fill("快速建立的院內工作");
  const submitted = [];
  await page.route(routePattern, async route => {
    submitted.push([route.request().url(), route.request().postData()]);
    if (submitted.length === 1) {
      assert.equal((await route.fetch()).status(), 200);
      return route.abort("failed");
    }
    return route.continue();
  });
  await related.getByRole("button",{name:"送出建立並關聯"}).click();
  const retry = page.getByTestId("pbi-pending-op").getByRole("button",{name:"重送相同請求"});
  await retry.waitFor();
  assert.ok(await page.getByRole("button",{name:"關閉詳情", exact:true}).isDisabled());
  assert.ok(await page.getByRole("button",{name:"設定",exact:true}).isDisabled());
  assert.ok(await page.getByRole("button",{name:"新增需求",exact:true}).isDisabled());
  await page.getByRole("navigation",{name:"產品功能"}).getByRole("link",{name:"Workflow Board"}).click();
  assert.equal(new URL(page.url()).searchParams.get("item"),cardId);
  await retry.click();
  await related.getByRole("heading",{name:"關聯工作流 · 2"}).waitFor();
  await page.unroute(routePattern);
  assert.equal(submitted.length,2);
  assert.deepEqual(submitted[0],submitted[1]);
  const quick = (await readPlanning()).workflows.filter(w=>w.title==="快速建立的院內工作");
  assert.equal(quick.length,1);
  const [second] = quick;
  assert.equal(second.pbis.length,1);
  assert.equal(second.pbis[0].item_id,cardId);
  const feedback = related.getByRole("status");
  await feedback.getByText("已建立工作流草稿「快速建立的院內工作」並關聯此需求。",{exact:true}).waitFor();
  assert.doesNotMatch(await related.innerText(),guid);
  await feedback.getByText("操作明細",{exact:true}).click();
  await feedback.getByText(new RegExp("操作 OP-.*產品 "+project+".*工作流 "+second.workflow_id+".*修訂 1")).waitFor();
  await feedback.getByText("操作明細",{exact:true}).click();

  // Another writer unlinks the card after Planning was read and before the context read.
  const race = "**/collaboration/queries";
  let unlinked = false;
  await page.route(race, async route => {
    const {query, payload} = route.request().postDataJSON();
    if (!unlinked && query === "workflow.context" && payload.workflow_ref.workflow_id === second.workflow_id) {
      unlinked = true;
      const receipt = await send(base+"/workflows/"+second.workflow_id+"/operations/"+randomUUID(), {
        type:"workflow.unlink", expectedRevision:1,
        pbis:[{source:"native",item_id:cardId,source_version:second.pbis[0].source_version}]
      }, "PUT");
      assert.equal(receipt.accepted, true);
    }
    return route.continue();
  });
  await feedback.getByRole("button",{name:"開啟工作流",exact:true}).click();
  await links.click();
  assert.equal(new URL(page.url()).searchParams.get("workflow"),second.workflow_id);
  await details.getByText("目前沒有關聯需求。").waitFor();
  assert.ok(unlinked);
  await details.getByText("工作流版本 2",{exact:true}).waitFor();
  assert.equal(await details.getByRole("button",{name:"解除關聯"}).count(),0);
  await page.unroute(race);

  // Two consecutive races must stop automatic refresh and keep all mutations unavailable.
  let changes = 0;
  await page.route(race, async route => {
    const {query,payload} = route.request().postDataJSON();
    if (query === "workflow.context" && payload.workflow_ref.workflow_id === second.workflow_id) {
      const expectedRevision = 2 + changes++;
      assert.ok(changes <= 2, "Repeated context conflicts must not loop");
      const receipt = await send(base+"/workflows/"+second.workflow_id+"/operations/"+randomUUID(), {
        type:changes === 1 ? "workflow.link" : "workflow.unlink", expectedRevision,
        pbis:[{source:"native",item_id:cardId,source_version:second.pbis[0].source_version}]
      }, "PUT");
      assert.equal(receipt.accepted,true);
    }
    await route.continue();
  });
  const latest = page.waitForResponse(async response =>
    response.url().endsWith("/collaboration/queries") && (await response.json()).revision === 4);
  await page.reload();
  await latest;
  await details.getByRole("alert").filter({hasText:"工作流版本已變更"}).waitFor();
  assert.equal(changes,2);
  assert.equal(await details.getByText("管理工作流",{exact:true}).count(),0);
  for (const name of ["解除關聯", "連結所選項目", "交接紀錄", "審閱草稿"]) {
    assert.equal(await details.getByRole("button",{name,exact:true}).count(),0);
  }
  await page.unroute(race);
  await details.getByRole("button",{name:"重新讀取工作流",exact:true}).click();
  await details.getByText("工作流版本 4",{exact:true}).waitFor();
  await links.click();
  await details.getByText("目前沒有關聯需求。").waitFor();
  await details.getByRole("button",{name:"交接紀錄",exact:true}).waitFor();

  // A valid native selection must not be committed if the second, external selection expired.
  await observe(2,"complete",observations);
  const selected = await readPlanning();
  const card = selected.backlog.items.find(item=>item.id===cardId);
  const nativeRef = {source:"native",item_id:cardId,source_version:card.sourceVersion};
  const externalRef = ({repository_id,issue_id,source_version})=>({repository_id,issue_id,source_version});
  const stale = externalRef(selected.catalog.pbis.find(pbi=>pbi.repository_id==="repo-A"));
  const refreshed = {...observations[0],source_version:"A-v2",title:"來源甲修正版"};
  await observe(3,"complete",[refreshed,observations[1]]);
  for (const [workflow_id,request] of [
    [randomUUID(),{type:"workflow.create",expectedRevision:0,title:"混合建立",goal:"同時納入兩張卡"}],
    [second.workflow_id,{type:"workflow.link",expectedRevision:4}]
  ]) {
    const before = (await readPlanning()).workflows;
    const operations = base+"/workflows/"+workflow_id+"/operations/";
    const rejected = await page.request.put(board.url+operations+randomUUID(),{data:{...request,pbis:[nativeRef,stale]}});
    assert.equal(rejected.status(),409);
    assert.equal((await rejected.json()).failure.error,"pbi_version_conflict");
    assert.deepEqual((await readPlanning()).workflows,before);

    const operation_id=randomUUID();
    const receipt=await send(operations+operation_id,{...request,pbis:[nativeRef,externalRef(refreshed)]},"PUT");
    assert.equal(receipt.accepted,true);
    assert.equal(receipt.revision,request.expectedRevision+1);
    const workflow_ref={store_id:"local",namespace:"personal",project_id:project,record_kind:"collaboration",workflow_id};
    const lookup=await send("/api/local/collaboration/queries",{
      service_contract_version:"workflow-board/collaboration/2",schema_version:"2.0",query:"operation.get",
      payload:{workflow_ref,operation_id}
    });
    assert.deepEqual(lookup.receipt,receipt);
    const linked=(await readPlanning()).workflows.find(w=>w.workflow_id===workflow_id);
    assert.equal(linked.revision,receipt.revision);
    assert.equal(linked.pbis.length,2);
    const savedCard=linked.pbis.find(p=>p.source==="native");
    assert.deepEqual([savedCard.item_id,savedCard.title,savedCard.source_version],[cardId,card.title,card.sourceVersion]);
    assert.deepEqual(linked.pbis.find(p=>p.repository_id==="repo-A"),refreshed);
    assert.deepEqual(linked.history.at(-1).pbis,linked.pbis);
  }
}
