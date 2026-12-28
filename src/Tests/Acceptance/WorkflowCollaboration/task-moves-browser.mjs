import assert from "node:assert/strict";

// Both tasks are assigned. Move only T-02 and verify each drop against the persisted workflow.
export async function verifyTaskMoves(page,section,context) {
  await page.setViewportSize({width:1440,height:1050});
  const lane = name=>section.getByRole("region",{name,exact:true});
  const card = name=>lane(name).getByRole("button",{name:"聯絡診所",exact:true});
  const modal = section.getByRole("dialog");
  const submit = name=>modal.getByRole("button",{name,exact:true}).click();
  const fill = (name,value)=>modal.getByLabel(name,{exact:true}).fill(value);
  const writes = [];
  function record(request) {
    if (request.method()==="POST" && request.url().endsWith("/collaboration/commands"))
      writes.push(request.postDataJSON());
  }
  await card("進行中").waitFor();
  let previous = await context();
  page.on("request",record);

  async function drag(from,to) {
    assert.equal(await card(from).evaluate(el=>el.draggable),true);
    await card(from).dragTo(lane(to));
  }
  async function unchanged(source) {
    await card(source).waitFor();
    assert.equal(await modal.count(),0);
    assert.deepEqual(await context(),previous);
    assert.equal(writes.length,0);
  }
  async function moved(command,destination,status,nextStep) {
    await card(destination).waitFor();
    const current = await context();
    assert.equal(writes.length,1);
    const request = writes.shift();
    assert.equal(request.command,command);
    assert.equal(request.payload.task_id,"T-02");
    assert.equal(request.expected_revision,previous.revision);
    assert.equal(current.revision,previous.revision+1);
    assert.equal(current.tasks.items.find(t=>t.id==="T-02").status,status);
    assert.deepEqual(current.tasks.items.find(t=>t.id==="T-01"),previous.tasks.items.find(t=>t.id==="T-01"));
    assert.equal(current.handoffs.total,previous.handoffs.total+(nextStep ? 1 : 0));
    if (nextStep) {
      const record = current.handoffs.items.find(h=>h.workflow_revision===current.revision);
      assert.equal(record.task_id,"T-02");
      assert.equal(record.handoff.next_step,nextStep);
    }
    previous = current;
  }
  async function handoff(nextStep) {
    await fill("已完成","已查閱門診時間");
    await fill("待完成","確認例外日期");
    await fill("下一步",nextStep);
  }
  try {
    await drag("進行中","受阻");
    await modal.getByText("T-02 · 聯絡診所",{exact:true}).waitFor();
    await page.keyboard.press("Escape");
    await modal.waitFor({state:"hidden"});
    await unchanged("進行中");

    await drag("進行中","受阻");
    await fill("原因或處置","診所休診");
    await handoff("明天致電");
    await submit("記錄阻礙並交接");
    await moved("task.block","受阻","blocked","明天致電");
    await drag("受阻","進行中");
    await unchanged("受阻");

    await drag("受阻","待開始");
    await fill("原因或處置","診所已復診");
    await submit("解除阻礙");
    await moved("task.unblock","待開始","pending");
    await drag("待開始","已完成");
    await unchanged("待開始");

    // Another writer updates the workflow after this tab has loaded the card.
    const {workflow_ref,service_contract_version,schema_version} = previous;
    const checkpoint = await page.request.post(new URL("/api/local/collaboration/commands",page.url()).href,{
      data:{workflow_ref,service_contract_version,schema_version,expected_revision:previous.revision,
        operation_id:crypto.randomUUID(),command:"checkpoint.append",
        payload:{observation:"已核對時段",next_step:"確認回覆",document_refs:[]}}
    });
    assert.ok(checkpoint.ok());
    const newer = await context();
    assert.equal(newer.revision,previous.revision+1);
    await drag("待開始","進行中");
    await section.getByRole("alert").filter({hasText:"無法認領「聯絡診所」"}).waitFor();
    assert.equal(writes.length,1);
    assert.equal(writes.shift().expected_revision,previous.revision);
    previous = newer;
    await unchanged("待開始");
    await page.reload();
    await card("待開始").waitFor();

    // The narrow board provides drop targets even when the other lanes are off screen.
    await page.setViewportSize({width:390,height:844});
    await card("待開始").dragTo(section.getByRole("button",{name:"進行中",exact:true}));
    await moved("task.claim","進行中","in_progress");
    assert.ok(await card("進行中").evaluate(e=>e.getBoundingClientRect().right<=innerWidth));
    await page.setViewportSize({width:1440,height:1050});
    await drag("進行中","待開始");
    await handoff("請同事接續追蹤");
    await submit("交接並釋出任務");
    await moved("task.release","待開始","pending","請同事接續追蹤");

    await drag("待開始","進行中");
    await moved("task.claim","進行中","in_progress");
    await drag("進行中","已完成");
    await fill("成果或進度摘要","已聯繫診所");
    await fill("完成條件 1 · 取得回覆","已確認週末休診");
    await submit("提交任務成果");
    await moved("task.complete","已完成","completed");
    await page.reload();
    await card("已完成").waitFor();
    assert.equal(await card("已完成").evaluate(el=>el.draggable),false);
    await card("已完成").click();
    await modal.getByText("已確認週末休診",{exact:true}).waitFor();
    await submit("關閉視窗");
    assert.deepEqual(await context(),previous);
    console.log("PASS five task drag transitions, cancelled and invalid drops, persisted handoffs and results");
  } finally {
    page.off("request",record);
  }
}
