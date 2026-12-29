import assert from "node:assert/strict";
import { mkdir, mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { chromium } from "playwright-core";
import { startBoard } from "../board.mjs";
import { checkRegistry, registryClient } from "../../Conformance/ProductRegistry/http.mjs";
import history from "../../Conformance/ProductRegistry/rename-recovery.json" with { type: "json" };

const scratch = process.env.BOARD_BROWSER_SCRATCH || tmpdir();
await mkdir(scratch, { recursive: true });
const fixture = await mkdtemp(join(scratch, "registry-"));
const options = { port: 0, database: join(fixture, "board.sqlite") };
let board, browser;

async function start() {
  await board?.stop();
  board = await startBoard(options);
  return board;
}

try {
  await checkRegistry(start);
  const request = registryClient(board);

  browser = await chromium.launch(process.env.BOARD_BROWSER_PATH
    ? { executablePath: process.env.BOARD_BROWSER_PATH }
    : { channel: process.platform === "win32" ? "msedge" : "chrome" });
  const page = await browser.newPage();
  page.setDefaultTimeout(10000);
  const errors = [];
  page.on("pageerror", error => errors.push(error.message));
  await page.goto(board.url);
  // FT-U06: the same backdrop gesture has different effects on a search,
  // an edited form and a rename awaiting confirmation.
  const prompts = [];
  async function keepEditing(dialog) {
    prompts.push(dialog.type());
    await dialog.dismiss();
  }
  page.on("dialog", keepEditing);
  const createProduct = page.getByRole("button", { name: "建立私人產品" });
  await createProduct.focus();
  await page.keyboard.press("Control+k");
  const search = page.getByRole("dialog", { name: "搜尋", exact: true });
  await search.waitFor();
  assert(await search.getByLabel("搜尋關鍵字").evaluate(input => input === document.activeElement),
    "Ctrl+K must focus the search field");
  await page.mouse.click(10, 10);
  await search.waitFor({ state: "hidden" });
  assert(await createProduct.evaluate(button => button === document.activeElement),
    "Closing search must return focus to the create-product button");
  assert.deepEqual(prompts, []);

  await createProduct.click();
  const productName = page.getByLabel("產品名稱", { exact: true });
  await productName.fill("可獨立建立的產品");
  await productName.hover();
  await page.mouse.down();
  await page.mouse.move(10, 10, { steps: 5 });
  await page.mouse.up();
  assert(await productName.evaluate(input => input.selectionStart < input.selectionEnd),
    "The drag must select text before crossing the dialog edge");
  assert.deepEqual(prompts, [], "Selecting text across the dialog edge must not request a discard");
  assert.equal(await productName.inputValue(), "可獨立建立的產品");
  await page.mouse.click(10, 10);
  assert.deepEqual(prompts, ["confirm"]);
  assert.equal(await productName.inputValue(), "可獨立建立的產品");
  await page.getByRole("button", { name: "建立產品" }).click();
  await page.getByRole("link", { name: /規劃需求/ }).click();
  await page.getByRole("heading", { name: "可獨立建立的產品", exact: true }).waitFor();
  const bookmark = page.url();
  const productId = new URL(bookmark).hash.slice(1);
  const resource = "/api/local/products/" + productId;
  const recovery = [];
  function recordRename(req) {
    const path = new URL(req.url()).pathname;
    if (path === resource + "/name" || path.startsWith(resource + "/operations/")) {
      recovery.push(req.method() + " " + path);
    }
  }
  page.on("request", recordRename);
  let operationId;
  await page.route("**/api/local/products/*/name", async route => {
    operationId = route.request().postDataJSON().operationId;
    const result = await route.fetch();
    assert.equal(result.status(), 200);
    // A reply for a different operation cannot settle this rename.
    await route.fulfill({ status: 409, json: {
      productId: history.target, operationId: crypto.randomUUID(),
      accepted: false, revision: 1, error: "revision_conflict",
    } });
  }, { times: 1 });
  await page.getByText("管理與資料", {exact:true}).click();
  await page.getByRole("button", { name:"變更產品名稱" }).click();
  await page.getByLabel("新產品名稱").fill("找回原操作後的名稱");
  await page.getByRole("button", { name: "重新命名" }).click();
  const retryRename = page.getByRole("button", { name: "確認並重送相同請求" });
  await retryRename.waitFor();
  assert(await page.getByLabel("新產品名稱").isDisabled());
  assert.equal(await page.getByLabel("新產品名稱").inputValue(), "找回原操作後的名稱");
  await page.mouse.click(10, 10);
  assert(await retryRename.isVisible(), "A backdrop click must keep the pending rename open");
  await page.keyboard.press("Escape");
  assert(await retryRename.isVisible(), "Escape must keep the pending rename open");
  assert.deepEqual(prompts, ["confirm"], "A pending rename cannot be discarded");
  page.off("dialog", keepEditing);
  await retryRename.click();
  await page.getByRole("heading", { name: "找回原操作後的名稱", exact: true }).waitFor();
  page.off("request", recordRename);
  assert.deepEqual(recovery, ["PUT " + resource + "/name", "GET " + resource + "/operations/" + operationId],
    "Finding the original receipt must settle the rename without a second write");
  await page.goto(bookmark);
  await page.getByRole("heading", { name: "找回原操作後的名稱", exact: true }).waitFor();
  assert.equal((await request("/" + productId)).body.revision, 2);
  await page.getByRole("button", {name:/切換產品/}).click();
  await page.getByLabel("搜尋關鍵字").fill("登錄產品");
  await page.getByRole("dialog").getByText(history.peers[0], {exact:true}).waitFor();
  assert.equal(await page.getByRole("dialog").getByRole("link",{name:/登錄產品/}).count(), 2);
  await page.getByRole("dialog").getByRole("link", {name:"登錄產品 " + history.peers[1],exact:true}).click();
  await page.getByRole("heading", {name:"登錄產品",exact:true}).waitFor();
  assert.equal(new URL(page.url()).hash, "#" + history.peers[1]);
  await page.setViewportSize({width:390,height:844});
  await page.getByRole("button", {name:"開啟導覽"}).click();
  await page.getByRole("dialog").getByRole("link", {name:"工作首頁"}).click();
  await page.getByRole("heading",{name:"工作首頁"}).waitFor();
  await page.getByRole("button",{name:"建立私人產品"}).click();
  await page.getByLabel("產品名稱", {exact:true}).fill("不需先建立需求");
  await page.getByRole("button",{name:"建立產品",exact:true}).click();
  await page.getByRole("link",{name:/直接建立工作流/}).click();
  await page.getByRole("heading",{name:"不需先建立需求"}).waitFor();
  assert.equal(new URL(page.url()).searchParams.get("create"),"1");
  await page.getByLabel("工作流名稱").fill("調查週日開診規則");
  await page.getByLabel("工作流目標").fill("向診所確認例外時段");
  await page.getByRole("button",{name:"建立工作流草稿"}).click();
  await page.getByRole("heading",{name:"調查週日開診規則"}).waitFor();
  await page.getByRole("button",{name:"編寫計畫"}).waitFor();
  const planning = (await request("/" + new URL(page.url()).hash.slice(1) + "/planning")).body;
  assert.equal(planning.workflows.length, 1);
  assert.equal(planning.workflows[0].status,"draft");
  assert.deepEqual(planning.workflows[0].pbis,[]);
  await page.getByRole("button",{name:"開啟導覽"}).click();
  await page.getByRole("dialog").getByRole("link",{name:"工作首頁"}).click();
  await page.getByRole("heading",{name:"工作首頁"}).waitFor();
  await page.getByRole("button",{name:"開啟導覽"}).click();
  await page.getByRole("dialog").getByRole("button",{name:/切換產品 · 不需先建立需求/}).waitFor();
  await page.getByRole("dialog").getByRole("link",{name:"調查週日開診規則"}).click();
  await page.getByRole("heading",{name:"調查週日開診規則"}).waitFor();
  assert.deepEqual(errors, []);
  console.log("PASS product registration, bounded catalog, revision conflict, receipts across restart, browser rename recovery and bookmark");
} finally {
  try { await browser?.close(); }
  finally {
    await board?.stop();
    await rm(fixture, { recursive: true, force: true });
  }
}
