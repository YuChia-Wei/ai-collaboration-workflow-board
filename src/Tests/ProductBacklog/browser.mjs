import assert from "node:assert/strict";
import { mkdir, mkdtemp } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { chromium } from "playwright-core";
import { startBoard } from "../../Tooling/Local/run.mjs";

const scratch = process.env.BOARD_BROWSER_SCRATCH || tmpdir();
await mkdir(scratch, { recursive: true });
const fixture = await mkdtemp(join(scratch, "scrum-browser-"));
const options = { port: 0, database: join(fixture, "board.sqlite") };
const originalAccess = process.env.Board__Access;
const faults = [];
let board, browser;
const button = (scope, name) => scope.getByRole("button", { name, exact: true });
const heading = (scope, name) => scope.getByRole("heading", { name, exact: true });
const details = page => page.getByRole("region", { name: "待辦詳情" });

async function addCard(page, kind, title, parent) {
  const form = page.locator("form").filter({ has: button(page, "新增待辦") });
  await form.getByLabel("類型").selectOption(kind);
  if (parent) await form.getByLabel("父項目").selectOption({ label: parent });
  await form.getByLabel("標題").fill(title);
  if (kind === "Bug") {
    await form.getByLabel("預期行為").fill("週日停診");
    await form.getByLabel("實際行為").fill("週日仍可預約");
    await form.getByLabel("相關 User Story").selectOption({ label: "查詢可用時段" });
  }
  await button(form, "新增待辦").click();
  await button(page.locator(".tree"), title).waitFor();
}

async function openCard(page, title) {
  await button(page.locator(".tree"), title).click();
  await heading(details(page), title).waitFor();
}

async function verifyHistory(page) {
  const history = details(page).locator(".history");
  await history.getByText("New → Triaged", { exact: true }).waitFor();
  await history.getByText("分流完成 → Done", { exact: true }).waitFor();
  await history.getByText("停止提供週日服務", { exact: true }).waitFor();
  assert.match(await history.innerText(), /local-owner/);
}

try {
  process.env.Board__Access = "Planner";
  board = await startBoard(options);
  browser = await chromium.launch(process.env.BOARD_BROWSER_PATH
    ? { executablePath: process.env.BOARD_BROWSER_PATH }
    : { channel: process.platform === "win32" ? "msedge" : "chrome" });
  const page = await browser.newPage();
  page.setDefaultTimeout(12000);
  page.on("pageerror", err => faults.push(err.message));
  await page.goto(board.url);
  await page.getByLabel("產品名稱", { exact: true }).fill("稻禾預約");
  await button(page, "建立產品").click();
  await heading(page, "稻禾預約").waitFor();
  await addCard(page, "Epic", "線上預約");
  await addCard(page, "Feature", "挑選時段", "線上預約");
  await addCard(page, "User Story", "查詢可用時段", "挑選時段");
  await addCard(page, "Task", "週末邊界", "查詢可用時段");
  await button(page.locator(".tree li li li li"), "週末邊界").waitFor();
  await addCard(page, "Bug", "錯誤開放週日");

  await openCard(page, "挑選時段");
  const featureId = new URL(page.url()).searchParams.get("item");
  const hierarchy = details(page).getByRole("navigation", {name:"待辦階層"});
  await button(hierarchy, "上層 · 線上預約").click();
  await heading(details(page), "線上預約").waitFor();
  await button(hierarchy, "下層 · 挑選時段").click();
  await heading(details(page), "挑選時段").waitFor();
  assert.equal(new URL(page.url()).searchParams.get("item"), featureId);
  await button(hierarchy, "下層 · 查詢可用時段").click();
  await heading(details(page), "查詢可用時段").waitFor();
  await page.reload();
  await heading(details(page), "查詢可用時段").waitFor();

  await openCard(page, "錯誤開放週日");
  await details(page).getByText("調整同層順序", { exact: true }).click();
  await details(page).getByLabel("移到哪一項之前").selectOption({ label: "線上預約" });
  await button(details(page), "儲存順序").click();
  await page.waitForFunction(() => document.querySelector(".tree > li .item-link")?.textContent === "錯誤開放週日");
  await button(page, "Sprint").click();
  await page.getByLabel("週數").selectOption("1");
  await page.getByLabel("起始星期").selectOption("3");
  await button(page, "儲存週期").click();
  await page.getByText("每 1 週一個 Sprint，從星期三開始。", { exact: true }).waitFor();
  await page.getByLabel("Sprint 名稱").fill("第一期");
  await page.getByLabel("開始日期").fill("2027-01-13");
  await button(page, "建立 Sprint").click();
  await page.getByText("2027-01-13 — 2027-01-19", { exact: true }).waitFor();

  await button(page, "待辦階層").click();
  await openCard(page, "錯誤開放週日");
  await details(page).getByText("編輯待辦", { exact: true }).click();
  await details(page).getByLabel("標題", { exact: true }).fill("週日預約邊界");
  await details(page).getByLabel(/^Sprint/).selectOption({ label: "第一期" });
  let operationUrl;
  await page.route("**/backlog/operations/*", async route => {
    assert.equal(route.request().method(), "PUT");
    operationUrl = route.request().url();
    const committed = await route.fetch();
    assert.equal(committed.status(), 200);
    await route.abort("failed");
  }, { times: 1 });
  await button(details(page), "儲存修改").click();
  await button(page, "確認並重送原請求").waitFor();
  await page.reload();
  const recovered = page.waitForResponse(response => response.url() === operationUrl && response.request().method() === "GET");
  await button(page, "確認並重送原請求").click();
  assert.equal((await recovered).status(), 200);
  await heading(details(page), "週日預約邊界").waitFor();
  await details(page).getByText("Sprint · 第一期", { exact: true }).waitFor();
  await button(details(page), "查詢可用時段").waitFor();

  await button(page, "狀態看板").click();
  await page.getByLabel("工作類型").selectOption("Bug");
  await button(page.locator(".lanes section").filter({ has: heading(page, "New") }), "週日預約邊界").click();
  await details(page).getByLabel("目標階段").selectOption("triaged");
  await button(details(page), "確認轉換").click();
  await details(page).getByText("New → Triaged", { exact: true }).waitFor();
  await button(page, "工作流程設定").click();
  await page.getByLabel("工作類型").selectOption("Bug");
  const stage = page.locator(".flow-row").filter({ has: page.getByText("triaged", { exact: true }) });
  await stage.getByLabel("顯示名稱").fill("分流完成");
  await button(page, "儲存工作流程").click();
  await button(page, "狀態看板").click();
  await page.getByLabel("工作類型").selectOption("Bug");
  const triage = page.locator(".lanes section").filter({ has: heading(page, "分流完成") });
  await button(triage, "週日預約邊界").click();
  await details(page).getByLabel("目標階段").selectOption("done");
  await details(page).getByLabel(/^處置/).selectOption("wont_fix");
  await details(page).getByLabel("轉換原因").fill("停止提供週日服務");
  await button(details(page), "確認轉換").click();
  await verifyHistory(page);
  const link = new URL(page.url());
  const productId = link.hash.slice(1);
  const productPath = link.pathname + link.search + link.hash;

  await board.stop();
  process.env.Board__Access = "ReadOnly";
  board = await startBoard(options);
  const viewer = await browser.newPage();
  viewer.setDefaultTimeout(12000);
  viewer.on("pageerror", err => faults.push(err.message));
  await viewer.goto(board.url + productPath);
  await verifyHistory(viewer);
  assert.equal(await button(viewer, "確認轉換").count(), 0);
  assert.equal(await viewer.getByText("編輯待辦", { exact: true }).count(), 0);
  await button(viewer, "待辦階層").click();
  await button(viewer.locator(".tree"), "週日預約邊界").waitFor();
  assert.equal(await button(viewer, "新增待辦").count(), 0);
  await button(viewer, "Sprint").click();
  await viewer.getByText("1 項待辦", { exact: true }).waitFor();
  assert.equal(await button(viewer, "建立 Sprint").count(), 0);
  await button(viewer, "工作流程設定").click();
  assert.equal(await viewer.getByLabel("初始階段").isDisabled(), true);
  assert.equal(await button(viewer, "儲存工作流程").count(), 0);
  const forbidden = await viewer.request.put(board.url + "/api/local/products/" + productId + "/backlog/operations/" + crypto.randomUUID(), {
    data: { expectedRevision: 0, type: "configureSprints", data: { durationWeeks: 2, startWeekday: 1 } },
  });
  assert.equal(forbidden.status(), 403);
  assert.deepEqual(faults, []);
  console.log("PASS browser Scrum planning, Bug edit recovery, Sprint assignment, configuration, lifecycle history and read-only access");
} finally {
  if (originalAccess === undefined) delete process.env.Board__Access;
  else process.env.Board__Access = originalAccess;
  try { await browser?.close(); }
  finally { await board?.stop(); }
}
