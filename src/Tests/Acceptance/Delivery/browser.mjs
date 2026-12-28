import assert from "node:assert/strict";
import { mkdir, mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { chromium } from "playwright-core";
import { startBoard } from "../../../Tooling/Local/run.mjs";

const scratch = process.env.BOARD_BROWSER_SCRATCH || tmpdir();
await mkdir(scratch, { recursive: true });
const fixture = await mkdtemp(join(scratch, "delivery-ui-"));
const options = { port: 0, database: join(fixture, "board.sqlite") };
const second = crypto.randomUUID();
const product = crypto.randomUUID(), card = crypto.randomUUID();
let board, browser, page;
const previousAccess = process.env.Board__Access;
const apiPath = "/api/local/products/" + product;
const faults = [];

async function put(path, data, expectedStatus = 200) {
  const response = await fetch(board.url + apiPath + path, {
    method: "PUT", headers: { "Content-Type": "application/json" }, body: JSON.stringify(data)
  });
  const body = await response.json();
  assert.equal(response.status, expectedStatus, JSON.stringify(body));
  return body;
}

try {
  process.env.Board__Access = "Planner";
  board = await startBoard(options);
  await put("", { operationId: crypto.randomUUID(), expectedRevision: 0, name: "交付驗收產品" });
  await put("/backlog/operations/" + crypto.randomUUID(), { expectedRevision: 0, type: "create", data: {
    itemId: card, kind: "Epic", title: "預約成果" } });
  await put("/backlog/operations/" + crypto.randomUUID(), { expectedRevision: 1, type: "create", data: {
    itemId: second, kind: "Epic", title: "提醒簡訊" } });
  browser = await chromium.launch(process.env.BOARD_BROWSER_PATH
    ? { executablePath: process.env.BOARD_BROWSER_PATH } : { channel: process.platform === "win32" ? "msedge" : "chrome" });
  page = await browser.newPage();
  page.setDefaultTimeout(15000);
  page.on("pageerror", e => faults.push(e.message));
  const deliveryPage = "/?board=delivery&deliveryItem=" + card + "#" + product;
  await page.goto(board.url + deliveryPage);
  const click = name => page.getByRole("button", { name, exact: true }).click();
  const dialog = page.getByRole("dialog");
  const field = name => dialog.getByLabel(name, { exact: true });
  const submit = async name => {
    await dialog.getByRole("button", { name, exact: true }).click();
    await dialog.waitFor({state:"hidden"});
    await status.waitFor();
  };
  const reminder = page.getByRole("status", { name: "未關單提醒" });
  const status = page.getByRole("region", { name: "待辦交付狀態" });
  await status.getByRole("heading", { name: "預約成果" }).waitFor();
  await status.getByText("工作階段", { exact: true }).waitFor();
  await status.getByText("尚無已交付成果", { exact: true }).waitFor();
  const returnLink = new URL(await status.getByRole("link", {name: /返回需求/}).getAttribute("href"), board.url);
  assert.equal(returnLink.searchParams.get("item"), card);
  assert.equal(returnLink.hash, "#" + product);
  await click("新增交付");
  assert.equal(await field("操作").count(), 0);
  assert.equal(await field("需求").inputValue(), card);
  await field("交付對象").fill("診所甲");
  await field("範圍").selectOption("full");
  await field("包含的成果").fill("全部預約成果");
  await click("加入需求");
  await field("需求").last().selectOption(second);
  await field("範圍").last().selectOption("deferred");
  await field("延期原因").fill("等待確認簡訊格式");
  // Drop the response after the real API commits, so a client retry must find the original receipt.
  await page.route("**/delivery/operations/*", async route => {
    const accepted = await route.fetch();
    assert.equal(accepted.status(), 200);
    await route.abort();
  }, { times: 1 });
  await click("儲存草案");
  await page.getByText("尚未確認交付操作結果", { exact: false }).waitFor();
  await page.reload();
  await click("查回並重送原交付操作");
  await page.getByText("等待確認簡訊格式", {exact:true}).waitFor();
  await status.getByText("尚無已交付成果", { exact: true }).waitFor();
  await click("確認交付");
  await field("交付版本").fill("appointment:1.4");
  await field("交付證據").fill("簽收文件 A");
  await submit("確認交付");
  await page.getByText("整項已交付", { exact: true }).waitFor();
  const read = async path => {
    const response = await fetch(board.url + apiPath + path);
    assert.equal(response.status, 200);
    return response.json();
  };
  assert.equal(await reminder.count(), 0);
  const handoff = await read("/delivery");
  assert.equal(handoff.handoffs.length, 1);
  assert.equal(handoff.policy.evidence_kind, "交付紀錄");
  assert.equal(handoff.policy.primary_environment_id, null);
  assert.deepEqual((await read("/planning")).delivery, handoff);
  await page.getByLabel("篩選交付對象", { exact: true }).selectOption("診所甲");
  await status.getByText("交付給診所甲", { exact: true }).waitFor();
  await page.getByRole("link", { name: "整個產品" }).click();
  await click("依需求查看");
  await page.getByLabel("搜尋需求").fill("預約");
  await page.getByRole("link", { name: /預約成果/ }).click();
  assert.equal(new URL(page.url()).searchParams.get("recipient"), "診所甲");
  await status.getByText("整項已交付", { exact: true }).waitFor();
  await page.goto(board.url + "/?board=scrum&layout=stages&kind=Epic&recipient=" + encodeURIComponent("診所甲") + "#" + product);
  const delivered = page.locator(".lanes section").filter({ has: page.getByRole("heading", { name: "已交付", exact: true }) });
  await delivered.getByRole("link", { name: "預約成果" }).click();
  assert.equal(new URL(page.url()).searchParams.get("deliveryItem"), card);
  await page.getByText("整項已交付", { exact: true }).waitFor();

  const version = "appointment:1.4";
  const saveAttempt = async (result, proof) => {
    assert.equal(await field("部署結果").inputValue(), "");
    await field("部署結果").selectOption(result);
    await field("部署證據").fill(proof);
    await submit("儲存部署紀錄");
    await page.getByText(proof, {exact:true}).waitFor();
  };
  const observe = async (artifact, proof) => {
    await click("核對版本");
    assert.equal(await field("實際版本").inputValue(), "");
    await field("實際版本").fill(artifact);
    await field("查核證據").fill(proof);
    await submit("儲存環境紀錄");
    await page.getByText(proof, {exact:true}).waitFor();
  };
  const checkWidth = async () => {
    assert.equal(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth), true);
    if (await dialog.isVisible()) assert.equal(await dialog.evaluate(d => d.scrollWidth <= d.clientWidth), true);
  };
  await click("記錄部署");
  await field("環境名稱").fill("QA");
  await dialog.getByRole("button", {name:"新增環境"}).click();
  await field("部署版本").waitFor();
  assert.equal(await field("部署版本").inputValue(),version);
  assert.equal(await field("部署版本").isEditable(),false);
  assert.equal(await field("範圍").last().isDisabled(),true);
  assert.equal(await field("延期原因").inputValue(),"等待確認簡訊格式");
  await saveAttempt("succeeded","測試站部署成功");
  await status.getByText("待核對實際版本",{exact:true}).waitFor();
  assert.equal(await reminder.count(), 0);
  await observe(version,"QA 核對完成");
  await status.getByText("已部署",{exact:true}).waitFor();
  await reminder.getByText("QA · " + version).waitFor();
  await reminder.getByText("New", {exact:true}).waitFor();
  assert.equal(await reminder.getByRole("link").count(), 1);
  assert.equal((await read("/backlog")).revision, 2);
  const bounds = await reminder.getByRole("heading").boundingBox();
  assert.ok(bounds.y >= 0 && bounds.y + bounds.height <= page.viewportSize().height);
  await reminder.getByRole("link", {name:"查看需求 · 預約成果"}).click();
  await page.getByRole("region", {name:"待辦詳情"}).waitFor();
  assert.equal(new URL(page.url()).searchParams.get("item"),card);
  assert.equal(new URL(page.url()).searchParams.get("kind"),"Epic");
  await page.locator(".lanes").getByText("尚未關閉",{exact:true}).waitFor();
  await page.goBack();
  await reminder.waitFor();
  await click("設定");
  await click("新增環境");
  await field("環境名稱").fill("正式環境");
  await submit("新增環境");
  await click("編輯交付設定");
  await field("主要環境").selectOption({label:"QA"});
  await submit("儲存交付設定");
  await click("編輯部署設定");
  await field("需求").selectOption(second);
  await field("是否需要部署").selectOption("no");
  await submit("儲存部署設定");
  await click("交付清單");
  await click("記錄部署");
  await field("目標環境").selectOption({label:"正式環境"});
  await saveAttempt("failed","正式站失敗");
  await observe("appointment:1.3","正式站仍為舊版");
  await status.getByText("尚無確認部署證據",{exact:true}).waitFor();
  assert.equal(await reminder.count(), 0);
  await click("記錄重試");
  await saveAttempt("succeeded","正式站重試成功");
  await status.getByText("待核對實際版本",{exact:true}).waitFor();
  await status.getByText(/最後確認.*appointment:1.3/).waitFor();
  assert.equal(await reminder.count(), 0);
  await observe(version,"正式站核對完成");
  await reminder.getByText("正式環境 · " + version).waitFor();
  await status.getByText("已部署",{exact:true}).waitFor();
  await click("記錄回復");
  await field("部署版本").fill("appointment:1.3");
  await saveAttempt("succeeded","回復舊版");
  await observe("appointment:1.3","已核對回復結果");
  await status.getByText("尚無確認部署證據",{exact:true}).waitFor();
  assert.equal(await reminder.count(), 0);
  const linked = await read("/delivery");
  const [qa,failed,retry,rollback] = linked.attempts;
  assert.equal(qa.handoff_id,handoff.handoffs[0].handoff_id);
  assert.notEqual(failed.environment_id,qa.environment_id);
  assert.equal(failed.handoff_id,qa.handoff_id);
  assert.equal(retry.previous_id,failed.attempt_id);
  assert.equal(retry.handoff_id,qa.handoff_id);
  assert.equal(rollback.previous_id,retry.attempt_id);
  assert.equal(rollback.handoff_id ?? null,null);
  assert.equal(rollback.effect,"restore");
  assert.equal(linked.applicability[second],false);
  assert.equal(linked.policy.primary_environment_id,qa.environment_id);
  await page.setViewportSize({width:375,height:812});
  await checkWidth();
  await click("交付清單");
  await reminder.getByText("QA · " + version).waitFor();
  await page.getByRole("button",{name:/正式環境.*1\.4.*重試成功.*後續回復至.*1\.3/}).waitFor();
  await page.getByRole("button",{name:/正式環境.*後續回復/}).click();
  await page.getByRole("article").filter({hasText:"回復舊版"}).locator("details[open]").waitFor();
  await click("交付清單");
  await checkWidth();
  await click("新增交付");
  await checkWidth();
  await field("交付對象").fill("診所乙");
  await field("交付版本").fill(version);
  await field("範圍").selectOption("partial");
  await field("包含的成果").fill("僅包含上午預約");
  await submit("儲存草案");
  await click("確認交付");
  await field("交付證據").fill("診所乙簽收");
  await submit("確認交付");
  await page.getByLabel("篩選交付對象").selectOption("診所乙");
  await status.getByText("部分成果已交付",{exact:true}).waitFor();
  assert.equal(await reminder.count(), 0);
  assert.equal(await page.getByRole("button",{name:/正式環境.*1\.4.*重試成功.*後續回復至.*1\.3/}).count(),0);
  assert.equal((await read("/backlog")).revision,2);
  assert.doesNotMatch(await page.locator("main").innerText(),/[a-f0-9]{8}-(?:[a-f0-9]{4}-){3}[a-f0-9]{12}/i);
  await page.setViewportSize({width:1280,height:720});

  await page.goto(board.url + "/?board=delivery&deliveryAction=attempt&deliveryItem=" + card +
    "&environment=" + failed.environment_id + "#" + product);
  await field("目標環境").waitFor();
  assert.equal(await field("目標環境").inputValue(),failed.environment_id);
  await click("關閉視窗");
  await page.reload();
  await page.getByText("已核對回復結果",{exact:true}).waitFor();
  await click("設定");
  for (const client of ["診所甲","診所乙"]) {
    await click("新增環境");
    await field("環境名稱").fill("UAT");
    await field("用途").fill(client);
    await submit("新增環境");
  }
  await click("環境部署");
  await click("記錄部署");
  const uat = field("目標環境").locator("option").filter({hasText:"UAT"});
  assert.deepEqual(await uat.allTextContents(),["UAT（1） · 診所甲","UAT（2） · 診所乙"]);
  await click("關閉視窗");
  await page.goto(board.url + "/?board=delivery&deliveryAction=attempt&deliveryItem=" + second + "#" + product);
  await dialog.getByRole("alert").filter({hasText:"已設定為不需要部署"}).waitFor();
  assert.equal(await field("部署結果").count(),0);
  // Closing and reopening are independent decisions. No delivery facts change.
  const beforeTransitions = await read("/delivery");
  const transition = (expectedRevision,toState) => put("/backlog/operations/" + crypto.randomUUID(), {
    expectedRevision, type:"transition", data:{itemId:card,toState}
  });
  await transition(2, "active");
  await transition(3, "done");
  await page.goto(board.url + deliveryPage);
  await status.getByText("Done",{exact:true}).waitFor();
  assert.equal(await reminder.count(), 0);
  await transition(4, "active");
  await click("重新讀取交付紀錄");
  await reminder.getByText("Active",{exact:true}).waitFor();
  assert.deepEqual(await read("/delivery"), beforeTransitions);
  await board.stop();
  process.env.Board__Access = "ReadOnly";
  board = await startBoard(options);
  await page.goto(board.url + deliveryPage);
  await page.getByText("整項已交付", { exact: true }).waitFor();
  assert.equal(await page.getByRole("button", { name: "新增交付" }).count(), 0);
  await reminder.getByRole("link", {name:"查看需求 · 預約成果"}).waitFor();
  assert.equal(await reminder.getByRole("button").count(),0);
  const denied = await put("/delivery/operations/" + crypto.randomUUID(), { expected_revision: (await read("/delivery")).revision,
    command: "delivery.environment", payload: { environment_id: "qa", name: "QA", purpose: "", retired: false } }, 403);
  assert.equal(denied.error, "plan_required");
  assert.deepEqual(faults, []);
  console.log("Delivery YARP and React acceptance passed");
} catch (error) {
  console.error("交付驗收畫面", await page?.locator("main").innerText().catch(() => ""), faults);
  throw error;
} finally {
  if (previousAccess === undefined) delete process.env.Board__Access;
  else process.env.Board__Access = previousAccess;
  await browser?.close();
  await board?.stop();
  await rm(fixture, { recursive: true, force: true });
}
