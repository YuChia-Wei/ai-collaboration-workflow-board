import assert from "node:assert/strict";
import { mkdir, mkdtemp } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { chromium } from "playwright-core";
import { startBoard } from "../../../Tooling/Local/run.mjs";

const scratch = process.env.BOARD_BROWSER_SCRATCH || tmpdir();
await mkdir(scratch, { recursive: true });
const fixture = await mkdtemp(join(scratch, "calendar-series-"));
const product = crypto.randomUUID();
const originalAccess = process.env.Board__Access;
const button = (scope, name) => scope.getByRole("button", { name, exact: true });
const label = (scope, name) => ["類型", "Sprint", "週數"].includes(name)
  ? scope.getByRole("combobox", { name, exact: true }) : scope.getByLabel(name, { exact: true });
const faults = [], writes = [];
let board, browser, page;

try {
  process.env.Board__Access = "Planner";
  board = await startBoard({ port: 0, database: join(fixture, "board.sqlite") });
  browser = await chromium.launch(process.env.BOARD_BROWSER_PATH
    ? { executablePath: process.env.BOARD_BROWSER_PATH }
    : { channel: process.platform === "win32" ? "msedge" : "chrome" });
  page = await browser.newPage({ viewport: { width: 1366, height: 850 } });
  page.setDefaultTimeout(10000);
  page.on("pageerror", error => faults.push(error.message));
  page.on("request", r => {
    if (r.method() === "PUT" && r.url().includes("/backlog/operations/")) writes.push(r.postDataJSON());
  });
  const api = board.url + "/api/local/products/" + product;
  const read = async () => (await page.request.get(api + "/backlog")).json();
  const registered = await page.request.put(api, {
    data: { operationId: crypto.randomUUID(), expectedRevision: 0, name: "年度排程" }
  });
  assert.equal(registered.status(), 200);
  await page.goto(board.url + "/?board=scrum#" + product);
  const empty = page.getByRole("region", { name: "建立第一張需求" });
  const modal = page.getByRole("dialog");
  await button(empty, "新增 Epic").waitFor();
  await button(empty, "新增 Bug").waitFor();
  assert.equal(await empty.getByRole("link").count(), 0);
  const widths = await empty.getByRole("button").evaluateAll(nodes => nodes.map(n => n.clientWidth));
  assert.ok(widths.length === 3 && Math.max(...widths) - Math.min(...widths) <= 1);
  assert.equal(await button(page, "Sprint 排程").count(), 0);
  assert.equal(await button(page, "狀態流程設定").count(), 0);
  await button(empty, "新增 User Story").click();
  assert.equal(await label(modal, "類型").inputValue(), "User Story");
  await label(modal, "Epic 名稱").fill("線上預約");
  await label(modal, "Feature 名稱").fill("可用時段");
  await label(modal, "標題").fill("我要查詢空檔");
  await button(modal, "建立需求").click();
  await page.getByRole("heading", {name: "我要查詢空檔", exact: true}).waitFor();
  const initial = await read();
  assert.equal(initial.revision, 1);
  assert.deepEqual(initial.items.map(i => i.parentId), [null, initial.items[0].id, initial.items[1].id]);
  assert.deepEqual(writes.map(w => w.type), ["createStoryWithParents"]);

  await button(page, "設定").click();
  const form = page.getByRole("form", { name: "建立 Sprint" });
  await form.waitFor();
  await button(page, "狀態流程設定").click();
  await page.goBack();
  await form.waitFor();
  await page.setViewportSize({ width: 375, height: 820 });
  await label(form, "Sprint 名稱").fill("年度 08");
  await label(form, "開始日期").fill("2026-12-14");
  await label(form, "建立期數").fill("53");
  assert.ok(await button(form, "建立 Sprint").isDisabled());
  await label(form, "建立期數").fill("3");
  await form.getByText("年度 10", {exact:true}).waitFor();
  await form.getByText("2027-01-11 — 2027-01-24", {exact:true}).waitFor();
  assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
  assert.equal(writes.length, 1);
  await button(form, "建立 3 期 Sprint").click();
  await page.getByText("已建立 3 期 Sprint，產品預設維持不變。").waitFor();
  const series = await read();
  assert.deepEqual(series.sprints.map(s => [s.name, s.startDate, s.endDate]), [
    ["年度 08", "2026-12-14", "2026-12-27"], ["年度 09", "2026-12-28", "2027-01-10"],
    ["年度 10", "2027-01-11", "2027-01-24"],
  ]);
  assert.equal(series.calendarRevision, 1);
  assert.equal(writes[1].data.following.length, 2);
  await button(page, "調整排期 · 我要查詢空檔").click();
  await label(modal, "Sprint").selectOption({ label: "年度 10" });
  await button(modal, "確認排期").click();
  await button(page.getByRole("region", { name: "年度 10", exact: true }), "我要查詢空檔").waitFor();
  const assigned = await read();
  await label(form, "Sprint 名稱").fill("還沒送出的排程");
  await button(page, "調整週期 · 年度 09").click();
  await label(modal, "週數").selectOption("3");
  assert.ok(await button(modal, "儲存本期").isDisabled());
  await label(modal, "週數").selectOption("1");
  assert.ok(await modal.evaluate(d => d.scrollWidth <= d.clientWidth));
  await button(modal, "儲存本期").click();
  await modal.waitFor({ state: "hidden" });
  const single = await read();
  assert.deepEqual(single.sprintSettings, series.sprintSettings);
  assert.equal(single.sprints[1].endDate, "2027-01-03");
  assert.deepEqual(single.sprints[2], series.sprints[2]);
  await page.setViewportSize({ width: 1366, height: 850 });
  await button(page, "調整週期 · 年度 09").click();
  await label(modal, "開始日期").fill("2026-12-29");
  await label(modal, "週數").selectOption("3");
  await label(modal, "本期及之後").check();
  await modal.getByText("2027-01-19 — 2027-02-08", {exact: true}).waitFor();
  assert.equal((await read()).calendarRevision, 2);
  await page.route("**/backlog/operations/*", async route => {
    assert.equal((await route.fetch()).status(), 200);
    await route.abort("failed");
  }, { times: 1 });
  await button(modal, "更新 2 期及預設").click();
  await button(modal, "確認並重送原請求").click();
  await modal.waitFor({state:"hidden"});
  assert.equal(await label(form, "Sprint 名稱").inputValue(), "還沒送出的排程");
  assert.equal(await label(form, "週數").inputValue(), "3");
  await page.reload();
  await page.getByText("2027-01-19 — 2027-02-08", {exact:true}).waitFor();
  const moved = await read();
  assert.deepEqual(moved.sprints.map(s => s.id), series.sprints.map(s => s.id));
  assert.deepEqual(moved.sprints[0], series.sprints[0]);
  assert.deepEqual(moved.items, assigned.items);
  assert.equal(moved.items[2].sprintId, series.sprints[2].id);
  assert.deepEqual(moved.sprintSettings, {durationWeeks:3, startWeekday:2});
  assert.equal(moved.calendarRevision, 3);
  assert.equal(moved.revision, 2);

  await button(form, "接續上一期").click();
  assert.equal(await label(form, "Sprint 名稱").inputValue(), "年度 11");
  assert.equal(await label(form, "開始日期").inputValue(), "2027-02-09");
  await label(form, "建立期數").fill("2");
  await button(form, "建立 2 期 Sprint").click();
  await page.getByRole("region", { name:"年度 12", exact:true }).waitFor();
  const last = await read();
  assert.equal(last.sprints.at(-1).endDate, "2027-03-22");
  assert.equal(last.calendarRevision, 4);
  assert.equal(last.revision, 2);
  assert.deepEqual(writes.map(w => w.type), ["createStoryWithParents", "createSprint", "edit", "rescheduleSprint", "rescheduleSprint", "createSprint"]);
  assert.deepEqual(faults, []);
  console.log("PASS first Story, settings navigation, batch and subsequent Sprint creation, single/cascade reschedule, receipt recovery and stable assignments");
} catch (error) {
  console.error(faults, await page?.locator("body").innerText().catch(() => ""));
  throw error;
} finally {
  if (originalAccess === undefined) delete process.env.Board__Access;
  else process.env.Board__Access = originalAccess;
  try { await browser?.close(); }
  finally { await board?.stop(); }
}
