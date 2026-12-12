import assert from "node:assert/strict";
import { mkdir, mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { chromium } from "playwright-core";
import { startBoard } from "../../Tooling/Local/run.mjs";

const scratch = process.env.BOARD_BROWSER_SCRATCH || tmpdir();
await mkdir(scratch, { recursive: true });
const fixture = await mkdtemp(join(scratch, "delivery-ui-"));
const options = { port: 0, database: join(fixture, "board.sqlite") };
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
  browser = await chromium.launch(process.env.BOARD_BROWSER_PATH
    ? { executablePath: process.env.BOARD_BROWSER_PATH } : { channel: process.platform === "win32" ? "msedge" : "chrome" });
  page = await browser.newPage();
  page.setDefaultTimeout(15000);
  page.on("pageerror", e => faults.push(e.message));
  const deliveryPage = "/?board=delivery&deliveryItem=" + card + "#" + product;
  await page.goto(board.url + deliveryPage);
  const choose = v => page.getByLabel("操作", { exact: true }).selectOption(v);
  const click = name => page.getByRole("button", { name, exact: true }).click();
  await choose("draft");
  await page.getByLabel("草案識別").fill("qa-handoff");
  await page.getByLabel("受領對象", { exact: true }).filter({ visible: true }).last().fill("診所甲");
  await page.getByLabel("範圍", { exact: true }).selectOption("full");
  await page.getByLabel("包含的成果").fill("全部預約成果");
  // Drop the response after the real API commits, so a client retry must find the original receipt.
  await page.route("**/delivery/operations/*", async route => {
    const accepted = await route.fetch();
    assert.equal(accepted.status(), 200);
    await route.abort();
  }, { times: 1 });
  await click("建立交付草案");
  await page.getByText("尚未確認交付操作結果", { exact: false }).waitFor();
  await page.reload();
  await click("查回並重送原交付操作");
  await page.getByText("交付修訂 1", { exact: false }).waitFor();
  await choose("record");
  await page.getByLabel("交付草案", { exact: true }).selectOption("qa-handoff");
  await page.getByLabel("確切產物", { exact: true }).fill("appointment:1.4");
  await page.getByLabel("證據", { exact: true }).fill("簽收文件 A");
  await click("確認交付");
  await page.getByText("整項已交付", { exact: true }).waitFor();
  const read = async path => {
    const response = await fetch(board.url + apiPath + path);
    assert.equal(response.status, 200);
    return response.json();
  };
  const handoff = await read("/delivery");
  assert.equal(handoff.handoffs.length, 1);
  assert.equal(handoff.policy.evidence_kind, "交付紀錄");
  assert.equal(handoff.policy.primary_environment_id, null);
  assert.deepEqual((await read("/planning")).delivery, handoff);
  await page.goto(board.url + "/?board=scrum&layout=stages&kind=Epic&recipient=" + encodeURIComponent("診所甲") + "#" + product);
  const delivered = page.locator(".lanes section").filter({ has: page.getByRole("heading", { name: "已交付", exact: true }) });
  await delivered.getByRole("link", { name: "預約成果" }).click();
  assert.equal(new URL(page.url()).searchParams.get("deliveryItem"), card);
  await page.getByText("整項已交付", { exact: true }).waitFor();

  await board.stop();
  process.env.Board__Access = "ReadOnly";
  board = await startBoard(options);
  await page.goto(board.url + deliveryPage);
  await page.getByText("整項已交付", { exact: true }).waitFor();
  assert.equal(await page.getByRole("heading", { name: "登錄交付與部署" }).count(), 0);
  const denied = await put("/delivery/operations/" + crypto.randomUUID(), { expected_revision: 2,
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
