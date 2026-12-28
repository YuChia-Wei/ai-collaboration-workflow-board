import assert from "node:assert/strict";
import { mkdir, mkdtemp } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { chromium } from "playwright-core";
import { startBoard } from "../../../Tooling/Local/run.mjs";
import { verifyHierarchy } from "./hierarchy.mjs";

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
  if (parent) {
    await heading(details(page), parent).waitFor();
    await button(details(page), "新增 " + kind).click();
  } else await button(page, "新增需求").click();
  const form = page.getByRole("dialog");
  if (parent) await form.getByText("上層 · " + parent).waitFor();
  else {
    const type = form.getByLabel("類型");
    assert.deepEqual(await type.locator("option").allTextContents(), kind === "Epic"
      ? ["Epic", "User Story", "Bug"] : ["Epic", "Feature", "User Story", "Task", "Bug"]);
    await type.selectOption(kind);
  }
  await form.getByLabel("標題").fill(title);
  if (kind === "Bug") {
    await form.getByLabel("預期行為").fill("週日停診");
    await form.getByLabel("實際行為").fill("週日仍可預約");
    await form.getByLabel("相關 User Story").selectOption({ label: "查詢可用時段" });
  }
  await button(form, "建立需求").click();
  await heading(details(page), title).waitFor();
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
  await button(page, "建立私人產品").click();
  await page.getByLabel("產品名稱", { exact: true }).fill("稻禾預約");
  await button(page, "建立產品").click();
  await page.getByRole("link", { name: /規劃需求/ }).click();
  await heading(page, "稻禾預約").waitFor();
  await addCard(page, "Epic", "線上預約");
  await addCard(page, "Feature", "挑選時段", "線上預約");
  await addCard(page, "User Story", "查詢可用時段", "挑選時段");
  await addCard(page, "Task", "週末邊界", "查詢可用時段");
  await button(page.locator(".tree li li li li"), "週末邊界").waitFor();
  await addCard(page, "Bug", "錯誤開放週日");

  await openCard(page, "挑選時段");
  await page.goBack();
  await heading(details(page), "錯誤開放週日").waitFor();
  await page.goForward();
  await heading(details(page), "挑選時段").waitFor();
  await page.setViewportSize({ width: 390, height: 844 });
  assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
  const panel = await details(page).boundingBox();
  const tree = await page.locator(".tree").first().boundingBox();
  assert.ok(panel.y < tree.y, "窄版應先顯示已選需求");
  await page.setViewportSize({ width: 1280, height: 720 });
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
  await button(page.locator(".tree").first().getByRole("listitem").first(), "錯誤開放週日").waitFor();
  await button(page, "設定").click();
  assert.equal(await button(page, "Sprint 排程").getAttribute("aria-pressed"), "true");
  const sprintForm = page.getByRole("form", { name: "建立 Sprint" });
  const period = sprintForm.getByRole("group", { name: "規劃週期", exact: true });
  const sprintName = sprintForm.getByLabel("Sprint 名稱");
  const startDate = period.getByLabel("開始日期");
  const startDay = period.getByRole("combobox", { name: "起始星期", exact: true });
  const weeks = period.getByRole("combobox", { name: "週數", exact: true });
  const saveDefault = period.getByRole("checkbox", { name: "將週數與起始星期設為產品預設" });
  const createSprint = button(sprintForm, "建立 Sprint");
  const sprintWrites = [];
  function recordSprintWrite(request) {
    if (request.method() === "PUT" && request.url().includes("/backlog/operations/")) {
      const { type, expectedRevision, data: { sprintId, ...fields } } = request.postDataJSON();
      sprintWrites.push({ type, expectedRevision, ...fields });
    }
  }
  page.on("request", recordSprintWrite);
  assert.equal(new Date(await startDate.inputValue()).getUTCDay(), 1);
  assert.equal(await weeks.inputValue(), "2");
  assert.equal(await saveDefault.count(), 0);
  await sprintName.fill("取消這一期");
  await startDate.fill("2026-12-28");
  await period.getByText("2026-12-28（星期一）至 2027-01-10（星期日）", { exact: true }).waitFor();
  assert.ok(await createSprint.isEnabled());
  await startDate.fill("2027-01-10");
  assert.equal(await startDay.inputValue(), "7");
  await period.getByText("2027-01-10（星期日）至 2027-01-23（星期六）", { exact: true }).waitFor();
  assert.ok(await createSprint.isEnabled());
  assert.equal(await saveDefault.isChecked(), false);
  await saveDefault.check();
  await startDay.selectOption("1");
  assert.equal(await startDate.inputValue(), "2027-01-11");
  assert.equal(await saveDefault.count(), 0);
  await weeks.selectOption("4");
  assert.equal(await saveDefault.isChecked(), false);
  await saveDefault.check();
  await button(page, "待辦階層").click();
  await button(page, "設定").click();
  assert.equal(await startDay.inputValue(), "1");
  assert.equal(await weeks.inputValue(), "2");
  assert.equal(await sprintName.inputValue(), "");
  assert.deepEqual(sprintWrites, []);

  await page.setViewportSize({ width: 320, height: 740 });
  await sprintName.fill("第一期");
  await startDate.fill("2027-01-10");
  await weeks.selectOption("1");
  await startDay.selectOption("3");
  assert.equal(await startDate.inputValue(), "2027-01-13");
  await period.getByText("2027-01-13（星期三）至 2027-01-19（星期二）", { exact: true }).waitFor();
  await period.getByText(/這次調整只套用於本期。下一期預設為 2 週，星期一開始。建議開始日為 2027-01-25。/).waitFor();
  assert.ok(await sprintForm.evaluate(form => form.scrollWidth <= form.clientWidth));
  assert.ok(await createSprint.isEnabled());
  assert.equal(await saveDefault.isChecked(), false);
  assert.deepEqual(sprintWrites, []);

  // A collaborator edits a card while this form is open. Both changes must survive.
  const concurrentUrl = board.url + "/api/local/products/" + new URL(page.url()).hash.slice(1) + "/backlog";
  const beforeSprint = await (await page.request.get(concurrentUrl)).json();
  const task = beforeSprint.items.find(i => i.title === "週末邊界");
  const edit = await page.request.put(concurrentUrl + "/operations/" + crypto.randomUUID(), {
    data: { expectedRevision: beforeSprint.revision, type: "edit", data: {
      itemId: task.id, title: task.title, description: "保留這段說明", relatedStoryId: task.relatedStoryId,
      expectedBehavior: task.expectedBehavior, actualBehavior: task.actualBehavior,
    } },
  });
  assert.equal(edit.status(), 200);
  await sprintName.press("Enter");
  await page.getByText("已建立「第一期」，產品預設維持不變。", { exact: true }).waitFor();
  await page.getByText("2027-01-13 — 2027-01-19", { exact: true }).waitFor();
  const firstWrite = {
    type: "createSprint", expectedRevision: 0, name: "第一期", startDate: "2027-01-13",
    durationWeeks: 1, startWeekday: 3, saveAsDefault: false,
  };
  assert.deepEqual(sprintWrites, [firstWrite]);
  const afterSprint = await (await page.request.get(concurrentUrl)).json();
  assert.equal(afterSprint.items.find(i => i.id === task.id).description, "保留這段說明");
  assert.equal(afterSprint.revision, beforeSprint.revision + 1);
  assert.equal(afterSprint.calendarRevision, 1);
  await page.setViewportSize({ width: 1280, height: 720 });
  assert.equal(await startDate.inputValue(), "2027-01-25");
  assert.equal(await startDay.inputValue(), "1");
  assert.equal(await weeks.inputValue(), "2");
  await sprintName.fill("第二期");
  await startDate.fill("2027-01-13");
  await weeks.selectOption("1");
  await saveDefault.check();
  await period.getByText("與「第一期」重疊，請改選其他日期。", { exact: true }).waitFor();
  assert.ok(await createSprint.isDisabled());
  await sprintName.press("Enter");
  assert.deepEqual(sprintWrites, [firstWrite]);
  await startDate.fill("2027-01-20");
  await period.getByText(/下一期預設為 1 週，星期三開始。建議開始日為 2027-01-27。/).waitFor();
  assert.ok(await createSprint.isEnabled());
  // Lose the reply after the server commits both changes. Recovery reads the same receipt.
  await page.route("**/backlog/operations/*", async route => {
    const response = await route.fetch();
    assert.equal(response.status(), 200);
    await route.abort("failed");
  }, { times: 1 });
  await createSprint.click();
  const recoverSprint = button(page, "確認並重送原請求");
  await recoverSprint.waitFor();
  assert.equal(await sprintName.inputValue(), "第二期");
  assert.ok(await createSprint.isDisabled());
  await page.route("**/backlog", route => route.abort("failed"), { times: 1 });
  await recoverSprint.click();
  await page.getByRole("status").filter({ hasText: "已建立「第二期」，尚未讀回最新排程" }).waitFor();
  assert.equal(await createSprint.count(), 0);
  await button(page, "重新讀取待辦").click();
  await page.getByText("已建立「第二期」，並更新產品預設。", { exact: true }).waitFor();
  assert.equal(await sprintName.inputValue(), "");
  await page.getByText("2027-01-20 — 2027-01-26", { exact: true }).waitFor();
  await page.getByText("2027-01-13 — 2027-01-19", { exact: true }).waitFor();
  page.off("request", recordSprintWrite);
  assert.deepEqual(sprintWrites, [firstWrite, {
    type: "createSprint", expectedRevision: 1, name: "第二期", startDate: "2027-01-20",
    durationWeeks: 1, startWeekday: 3, saveAsDefault: true,
  }]);
  assert.equal(await startDate.inputValue(), "2027-01-27");
  assert.equal(await startDay.inputValue(), "3");
  assert.equal(await weeks.inputValue(), "1");
  assert.equal(await saveDefault.count(), 0);

  // Another calendar write still invalidates the pending choice to replace defaults.
  await sprintName.fill("尚未建立");
  await weeks.selectOption("2");
  await saveDefault.check();
  const prior = await (await page.request.get(concurrentUrl)).json();
  const concurrent = await page.request.put(concurrentUrl + "/operations/" + crypto.randomUUID(), {
    data: { expectedRevision: prior.calendarRevision, type: "createSprint", data: {
      sprintId: crypto.randomUUID(), name: "補排", startDate: "2026-12-01",
      durationWeeks: 1, startWeekday: 2, saveAsDefault: false,
    } },
  });
  assert.equal(concurrent.status(), 200);
  await createSprint.click();
  await page.getByRole("alert").filter({ hasText: "Sprint 行事曆已更新" }).waitFor();
  await page.getByRole("region", { name: "補排" }).waitFor();
  assert.equal(await sprintName.inputValue(), "尚未建立");
  assert.equal(await weeks.inputValue(), "2");
  assert.equal(await saveDefault.isChecked(), false);
  assert.equal(await page.getByRole("region", { name: "尚未建立" }).count(), 0);

  // Assigning a card on this screen changes only the backlog. Keep the Sprint draft.
  await saveDefault.check();
  await button(page, "調整排期 · 週末邊界").click();
  await page.getByRole("dialog").getByLabel("Sprint").selectOption({ label: "第一期" });
  await button(page, "確認排期").click();
  await button(page.getByRole("region", { name: "第一期" }), "週末邊界").waitFor();
  await button(page.getByRole("region", { name: "未排期" }), "查詢可用時段").waitFor();
  assert.equal(await sprintName.inputValue(), "尚未建立");
  assert.equal(await saveDefault.isChecked(), true);

  // A new calendar entry must not block saving the card's selected Sprint.
  await button(page, "調整排期 · 週末邊界").click();
  await page.getByRole("dialog").getByLabel("Sprint").selectOption({ label: "未排期" });
  const assigned = await (await page.request.get(concurrentUrl)).json();
  const additional = await page.request.put(concurrentUrl + "/operations/" + crypto.randomUUID(), {
    data: { expectedRevision: assigned.calendarRevision, type: "createSprint", data: {
      sprintId: crypto.randomUUID(), name: "補排第二期", startDate: "2026-12-09",
    } },
  });
  assert.equal(additional.status(), 200);
  await button(page, "確認排期").click();
  await button(page.getByRole("region", { name: "未排期" }), "週末邊界").waitFor();
  await page.getByRole("region", { name: "補排第二期", exact: true }).waitFor();
  const unscheduled = await (await page.request.get(concurrentUrl)).json();
  assert.equal(unscheduled.revision, assigned.revision + 1);
  assert.equal(unscheduled.calendarRevision, assigned.calendarRevision + 1);
  assert.equal(unscheduled.items.find(i => i.id === task.id).description, "保留這段說明");
  assert.equal(await sprintName.inputValue(), "尚未建立");
  assert.equal(await saveDefault.isChecked(), false);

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
  await button(page, "設定").click();
  await button(page, "狀態流程設定").click();
  await page.getByLabel("工作類型").selectOption("Bug");
  const stage = page.locator(".flow-row").filter({ has: page.getByText("triaged", { exact: true }) });
  await stage.getByLabel("顯示名稱").fill("分流完成");
  await button(page, "儲存狀態流程").click();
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
  await verifyHierarchy(page, productPath);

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
  assert.equal(await button(viewer, "新增需求").count(), 0);
  await button(viewer.locator(".tree"), "線上預約").click();
  await details(viewer).getByText("已關閉 1 / 2", { exact: true }).waitFor();
  assert.equal(await button(details(viewer), "新增 Feature").count(), 0);
  assert.equal(await viewer.locator(".tree [draggable=true], .tree-add").count(), 0);
  const sameTitle = details(viewer).getByRole("button", { name: /^下層 · 挑選時段 · .*建立/ });
  assert.equal(await sameTitle.count(), 2);
  await sameTitle.first().click();
  await heading(details(viewer), "挑選時段").waitFor();
  await button(viewer, "設定").click();
  await viewer.getByText("1 項待辦", { exact: true }).waitFor();
  assert.equal(await button(viewer, "建立 Sprint").count(), 0);
  assert.equal(await viewer.getByRole("group", { name: "規劃週期" }).count(), 0);
  await viewer.getByText("每 1 週一個 Sprint，從星期三開始。", { exact: true }).waitFor();
  await button(viewer, "狀態流程設定").click();
  assert.equal(await viewer.getByLabel("初始階段").isDisabled(), true);
  assert.equal(await button(viewer, "儲存狀態流程").count(), 0);
  const backlogUrl = board.url + "/api/local/products/" + productId + "/backlog";
  const before = await (await viewer.request.get(backlogUrl)).json();
  const forbidden = await viewer.request.put(backlogUrl + "/operations/" + crypto.randomUUID(), {
    data: { expectedRevision: before.calendarRevision, type: "createSprint", data: {
      sprintId: crypto.randomUUID(), name: "無權建立", startDate: "2027-02-01",
      durationWeeks: 2, startWeekday: 1, saveAsDefault: true,
    } },
  });
  assert.equal(forbidden.status(), 403);
  const after = await (await viewer.request.get(backlogUrl)).json();
  assert.equal(after.revision, before.revision);
  assert.equal(after.calendarRevision, before.calendarRevision);
  assert.deepEqual(after.sprints, before.sprints);
  assert.deepEqual(after.sprintSettings, before.sprintSettings);
  assert.deepEqual(faults, []);
  console.log("PASS browser Scrum planning, Bug edit recovery, Sprint assignment, configuration, lifecycle history and read-only access");
} finally {
  if (originalAccess === undefined) delete process.env.Board__Access;
  else process.env.Board__Access = originalAccess;
  try { await browser?.close(); }
  finally { await board?.stop(); }
}
