import assert from "node:assert/strict";
import { mkdir, mkdtemp } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { chromium } from "playwright-core";
import { startBoard } from "../../../Tooling/Local/run.mjs";

const scratch = process.env.BOARD_BROWSER_SCRATCH || tmpdir();
await mkdir(scratch, { recursive: true });
const fixture = await mkdtemp(join(scratch, "status-board-"));
const options = { port: 0, database: join(fixture, "board.sqlite") };
const originalAccess = process.env.Board__Access;
const product = crypto.randomUUID(), epic = crypto.randomUUID(), bug = crypto.randomUUID();
const productPath = "/api/local/products/" + product;
const boardPath = "/?board=scrum&layout=stages&kind=Epic#" + product;
const faults = [], writes = [];
let board, browser, page;

const lane = name => page.getByRole("region", { name, exact: true });
const button = (scope, name) => scope.getByRole("button", { name, exact: true });
const card = (stage, name = "預約服務") => button(lane(stage), name);
const dialog = () => page.getByRole("dialog");
const backlog = async () => (await page.request.get(board.url + productPath + "/backlog")).json();
async function change(expectedRevision, type, data) {
  const response = await page.request.put(board.url + productPath + "/backlog/operations/" + crypto.randomUUID(),
    { data: { expectedRevision, type, data } });
  assert.equal(response.status(), 200, await response.text());
}

try {
  process.env.Board__Access = "Planner";
  board = await startBoard(options);
  browser = await chromium.launch(process.env.BOARD_BROWSER_PATH
    ? { executablePath: process.env.BOARD_BROWSER_PATH }
    : { channel: process.platform === "win32" ? "msedge" : "chrome" });
  page = await browser.newPage({ viewport: { width: 1640, height: 1060 } });
  page.setDefaultTimeout(10000);
  page.on("pageerror", err => faults.push(err.message));
  page.on("request", request => {
    if (request.method() === "PUT" && request.url().includes("/backlog/operations/"))
      writes.push(request.postDataJSON());
  });
  const registered = await page.request.put(board.url + productPath, {
    data: { expectedRevision: 0, operationId: crypto.randomUUID(), name: "狀態看板驗收" }
  });
  assert.equal(registered.status(), 200);
  await page.goto(board.url + boardPath);
  await button(lane("New"), "新增 Epic").click();
  await dialog().getByLabel("標題").waitFor();
  await button(dialog(), "關閉視窗").click();
  await page.getByLabel("工作類型").selectOption("Task");
  await lane("New").getByText("請先建立 User Story，再新增 Task。").waitFor();
  await button(lane("New"), "新增 User Story").click();
  await dialog().getByLabel("標題", { exact: true }).waitFor();
  await button(dialog(), "關閉視窗").click();
  await page.getByLabel("工作類型").selectOption("Epic");

  // Use the configured labels and edges, including a legal direct reopen and an illegal shortcut.
  await change(0, "configureFlow", { kind: "Epic", flow: {
    initial: "queue",
    states: [
      { id: "queue", label: "待規劃", category: "open" },
      { id: "doing", label: "開發中", category: "open" },
      { id: "ready", label: "完工", category: "closed" }
    ],
    transitions: [
      { from: "queue", to: "doing", mode: "normal" },
      { from: "doing", to: "ready", mode: "normal" },
      { from: "ready", to: "doing", mode: "normal" }
    ]
  } });
  await change(1, "create", { itemId: epic, kind: "Epic", title: "預約服務", description: "接受診所與顧客預約" });
  await change(2, "create", { itemId: bug, kind: "Bug", title: "週日誤開放", expectedBehavior: "休診", actualBehavior: "可預約" });
  await page.reload();
  const before = await backlog();
  const first = await lane("待規劃").boundingBox(), next = await lane("開發中").boundingBox();
  assert.equal(first.y, next.y);
  assert.ok(first.x + first.width < next.x, "Desktop stages must appear side by side");
  await card("待規劃").dragTo(lane("完工"));
  await card("待規劃").dragTo(lane("待規劃"));
  assert.deepEqual(writes, []);
  assert.deepEqual(await backlog(), before);
  await card("待規劃").dragTo(lane("開發中"));
  await card("開發中").waitFor();
  assert.equal(await lane("待辦詳情").count(), 0);
  assert.equal(await dialog().count(), 0);
  assert.equal(writes.length, 1);
  assert.equal(writes[0].type, "transition");
  assert.equal(writes[0].data.itemId, epic);
  assert.equal(writes[0].data.toState, "doing");
  assert.equal(writes[0].expectedRevision, before.revision);
  await page.reload();
  await card("開發中").click();
  await lane("待辦詳情").getByText("待規劃 → 開發中", { exact: true }).waitFor();
  await lane("待辦詳情").getByRole("paragraph").filter({ hasText: "接受診所與顧客預約" }).waitFor();
  await button(lane("待辦詳情"), "關閉詳情").click();
  // Closing details restores card focus on the next frame, which can steal Enter.
  await page.waitForFunction(id => document.activeElement?.dataset.cardId === id, epic);

  // Keyboard and narrow screens do not require drag gestures.
  await page.setViewportSize({ width: 375, height: 760 });
  await button(lane("開發中"), "移動 · 預約服務").press("Enter");
  await dialog().getByLabel("目標階段").selectOption("ready");
  await button(dialog(), "確認轉換").click();
  await card("完工").waitFor();
  await page.getByText("已將「預約服務」移至 完工").waitFor();
  const moved = await card("完工").boundingBox();
  assert.ok(moved.x >= 0 && moved.x + moved.width <= 375, "The destination card should scroll into view");
  assert.equal(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth), true);
  await page.setViewportSize({ width: 1640, height: 1060 });
  await card("完工").dragTo(lane("開發中"));
  await card("開發中").waitFor();
  const reopened = await backlog();
  assert.equal(reopened.items.find(item => item.id === epic).stateId, "doing");
  assert.equal(reopened.revision, before.revision + 3);

  // A delivery target opens an editor; dropping there is not proof of a delivery.
  await card("開發中").dragTo(lane("已交付"));
  await dialog().getByLabel("交付對象", { exact: true }).waitFor();
  assert.equal(new URL(page.url()).searchParams.get("deliveryItem"), epic);
  assert.equal((await (await page.request.get(board.url + productPath + "/delivery")).json()).handoffs.length, 0);
  await button(dialog(), "關閉視窗").click();
  await page.goto(board.url + boardPath);
  assert.deepEqual(await backlog(), reopened);

  await page.getByLabel("工作類型").selectOption("Bug");
  await card("New", "週日誤開放").dragTo(lane("Triaged"));
  await card("Triaged", "週日誤開放").waitFor();
  const triaged = await backlog();
  const writeCount = writes.length;
  await card("Triaged", "週日誤開放").dragTo(lane("Done"));
  await button(dialog(), "關閉視窗").click();
  assert.deepEqual(await backlog(), triaged);
  await card("Triaged", "週日誤開放").dragTo(lane("Done"));
  await dialog().getByLabel("轉換原因").fill("已回報");
  await button(dialog(), "確認轉換").click();
  assert.equal(writes.length, writeCount, "A duplicate requires the original Bug");
  await dialog().getByLabel("轉換原因").fill("");
  await dialog().getByLabel(/^處置/).selectOption("wont_fix");
  await button(dialog(), "確認轉換").click();
  assert.equal(writes.length, writeCount);
  assert.deepEqual(await backlog(), triaged);
  await dialog().getByLabel("轉換原因").fill("週日起開放線上預約");
  await button(dialog(), "確認轉換").click();
  await card("Done", "週日誤開放").waitFor();
  assert.equal(writes.length, writeCount + 1);
  const resolved = await backlog();
  const record = resolved.items.find(item => item.id === bug).history.at(-1);
  assert.equal(record.to.id, "done");
  assert.equal(record.resolution, "wont_fix");
  assert.equal(record.reason, "週日起開放線上預約");
  assert.deepEqual(resolved.items.find(item => item.id === epic), reopened.items.find(item => item.id === epic));

  const phone = await browser.newPage({ viewport: { width: 375, height: 760 }, isMobile: true, hasTouch: true });
  phone.setDefaultTimeout(10000);
  phone.on("pageerror", err => faults.push(err.message));
  await phone.goto(board.url + boardPath);
  await button(phone, "移動 · 預約服務").tap();
  await phone.getByRole("dialog").getByLabel("目標階段").waitFor();
  await phone.touchscreen.tap(4, 4);
  await phone.getByRole("dialog").waitFor({ state: "hidden" });
  await phone.close();
  assert.deepEqual(await backlog(), resolved);

  await board.stop();
  process.env.Board__Access = "ReadOnly";
  board = await startBoard(options);
  await page.goto(board.url + boardPath);
  assert.equal(await card("開發中").evaluate(el => el.draggable), false);
  assert.equal(await button(lane("開發中"), "移動 · 預約服務").count(), 0);
  await card("開發中").dragTo(lane("完工"));
  assert.deepEqual(await backlog(), resolved);
  assert.deepEqual(faults, []);
  console.log("PASS Scrum cards, custom workflow drops, keyboard and touch controls, Bug resolution, delivery handoff and read-only access");
} finally {
  if (originalAccess === undefined) delete process.env.Board__Access;
  else process.env.Board__Access = originalAccess;
  try { await browser?.close(); }
  finally { await board?.stop(); }
}
