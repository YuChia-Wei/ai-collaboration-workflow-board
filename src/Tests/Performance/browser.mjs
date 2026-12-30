// Observations in the page's monotonic clock. Setup, Playwright actionability,
// external readbacks and cleanup stay outside individual interaction durations.
import assert from "node:assert/strict";
import { chromium } from "playwright-core";
import { seed, products } from "./fixture.mjs";
import { profile } from "./http.mjs";
import { latency } from "./measurements.mjs";

// Serialized by Playwright into this test's private browser context. Install
// before React, without intercepting, fulfilling or changing any requests.
function observePage({ count, matches, timeoutMs }) {
  function observe(action, start, complete) {
    const done = new Promise(resolve => {
      const observer = new MutationObserver(() => {
        if (!complete()) return;
        observer.disconnect();
        // One opportunity for a paint after React has shown the complete result.
        requestAnimationFrame(() => requestAnimationFrame(() => {
          clearTimeout(timeout);
          resolve(complete() ? performance.now() - start : "result disappeared");
        }));
      });
      observer.observe(document, { subtree: true, childList: true, characterData: true, attributes: true });
      const timeout = setTimeout(() => {
        observer.disconnect();
        resolve("render timed out");
      }, timeoutMs);
    });
    window.boardSample = { action, done };
  }
  if (location.pathname === "/" && !location.hash) {
    const expected = "已讀取 " + count + " 個產品 · 共 " + count + " 個工作流 · " + count + " 個執行中";
    observe("home", 0, () => document.querySelector(".overview-summary")?.textContent === expected
      && document.querySelectorAll(".active-work").length === count
      && document.querySelectorAll(".product-directory article").length === count);
  }
  window.addEventListener("keydown", event => {
    if (event.ctrlKey && event.key.toLowerCase() === "k") {
      observe("search", performance.now(), () =>
        document.querySelector("dialog[open] .search-results [role=status]")?.textContent === "已找到 " + matches + " 筆");
    }
  }, true);
  window.addEventListener("submit", event => {
    const input = event.target.querySelector("input");
    if (!input) return;
    const name = input.value;
    observe("rename", performance.now(), () => !document.querySelector("dialog[open]")
      && document.querySelector(".topbar h2")?.textContent === name);
  }, true);
}

async function duration(page, action) {
  const result = await page.evaluate(async () => {
    const sample = window.boardSample;
    delete window.boardSample;
    return { action: sample?.action, ms: await sample?.done };
  });
  assert.equal(result.action, action);
  assert.ok(Number.isFinite(result.ms) && result.ms > 0, JSON.stringify(result));
  assert.equal(await page.getByRole("alert").count(), 0);
  return result.ms;
}

async function series(requests, run) {
  const samplesMs = [];
  for (let i = 0; i < profile.warmups + profile.samples; i++) {
    const ms = await run(i);
    if (i >= profile.warmups) samplesMs.push(ms);
  }
  return { samplesMs, ...latency(samplesMs), apiRequests: samplesMs.length * requests };
}

export async function measureBrowser({ url, send, sample }) {
  const directory = await seed(send);
  const browser = await chromium.launch(process.env.BOARD_BROWSER_PATH
    ? { executablePath: process.env.BOARD_BROWSER_PATH }
    : { channel: process.platform === "win32" ? "msedge" : "chrome" });
  try {
    const page = await browser.newPage({ viewport: { width: 1440, height: 960 }, locale: "zh-TW" });
    page.setDefaultTimeout(profile.timeoutMs);
    const errors = [], replies = [];
    page.on("pageerror", error => errors.push(error.message));
    page.on("requestfailed", request => errors.push(request.method() + " " + new URL(request.url()).pathname));
    page.on("response", response => {
      const { pathname } = new URL(response.url());
      if (!pathname.startsWith("/api/")) return;
      if (response.status() !== 200) errors.push(pathname + " " + response.status());
      replies.push(response.request().method() + " " + pathname);
    });
    function verify(expected) {
      assert.deepEqual(errors, []);
      assert.deepEqual(replies.splice(0).sort(), expected.toSorted());
    }
    const count = directory.length;
    const matches = count * (2 + profile.cards + profile.observations);
    await page.addInitScript(observePage, { count, matches, timeoutMs: profile.timeoutMs });
    const reads = section => ["GET " + products, ...directory.map(p => "GET " + p.path + "/" + section)];
    const overview = ["GET /api/local/access", ...reads("overview")];
    const plans = reads("planning");
    const before = sample();
    async function load(first) {
      const response = first ? await page.goto(url) : await page.reload();
      assert.equal(response.status(), 200);
      const ms = await duration(page, "home");
      verify(overview);
      const names = await page.locator(".product-directory article h2").allTextContents();
      assert.deepEqual(names, directory.map(p => "診所 " + p.number));
      return ms;
    }
    const firstHomeMs = await load(true);
    const home = await series(overview.length, () => load(false));
    const dialog = page.getByRole("dialog", { name: "搜尋", exact: true });
    const search = await series(plans.length, async () => {
      await page.keyboard.press("Control+k");
      const ms = await duration(page, "search");
      verify(plans);
      await dialog.getByRole("searchbox").fill("時段 8");
      await dialog.getByText("已找到 " + count + " 筆", { exact: true }).waitFor();
      assert.equal(await dialog.getByRole("link").count(), count);
      await page.keyboard.press("Escape");
      await dialog.waitFor({ state: "hidden" });
      return ms;
    });
    const product = directory[0];
    await page.getByRole("article").filter({ has: page.getByRole("heading", { name: "診所 1", exact: true }) })
      .getByRole("link", { name: "需求看板" }).click();
    await page.getByRole("heading", { name: "需求看板", exact: true }).waitFor();
    assert.equal(new URL(page.url()).hash, "#" + product.id);
    await page.getByText("管理與資料", { exact: true }).click();
    await page.waitForLoadState("networkidle");
    assert.deepEqual(errors, []);
    replies.length = 0;
    const saving = "PUT " + product.path + "/name";
    const readback = "GET " + product.path;
    const rename = await series(2, async i => {
      const name = "門診改名 " + (i + 1);
      await page.getByRole("button", { name: "變更產品名稱" }).click();
      await page.getByLabel("新產品名稱").fill(name);
      const [read, update] = await Promise.all([
        page.waitForResponse(r => r.url() === url + product.path && r.request().method() === "GET"),
        page.waitForResponse(r => r.url() === url + product.path + "/name" && r.request().method() === "PUT"),
        page.getByRole("button", { name: "重新命名" }).click(),
      ]);
      const ms = await duration(page, "rename");
      verify([saving, readback]);
      const receipt = await update.json();
      const submitted = update.request().postDataJSON();
      assert.equal(submitted.expectedRevision, i + 1);
      assert.equal(receipt.operationId, submitted.operationId);
      assert.equal(receipt.accepted, true);
      assert.deepEqual(receipt.product, { id: product.id, name, revision: i + 2 });
      assert.deepEqual(await read.json(), receipt.product);
      assert.deepEqual(await send(product.path + "/operations/" + receipt.operationId), receipt);
      return ms;
    });
    const after = sample();
    const finalRevision = (await send(product.path)).revision;
    assert.equal(finalRevision, 1 + profile.samples + profile.warmups);
    verify([]);
    return { version: browser.version(), firstHomeMs, home, search, rename, finalRevision, before, after };
  } finally {
    await browser.close();
  }
}
