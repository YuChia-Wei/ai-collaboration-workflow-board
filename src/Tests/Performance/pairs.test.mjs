import assert from "node:assert/strict";
import test from "node:test";
import { latency } from "./measurements.mjs";
import { summarizePairs } from "./pairs.mjs";

function run(round, key, delay) {
  const samplesMs = Array(50).fill(delay);
  const operation = { samplesMs, ...latency(samplesMs) };
  const memory = { workingSetBytes: 1048576, processPeakBytes: 2097152 };
  const interaction = { initial: memory, after: memory, selectProduct: operation, filterItems: operation };
  return { key, round, report: { mode: "window", configuration: "Release",
    dataset: { products: 12, itemsPerProduct: 8 }, result: { startupMs: delay, interaction } } };
}

test("uses medians of round statistics, preserving both implementations and units", () => {
  const runs = [run(1, "reference", 8), run(1, "desktop", 11), run(2, "desktop", 3), run(2, "reference", 2)];
  const report = summarizePairs({ mode: "window", runs });
  assert.equal(report.rounds, 2);
  assert.equal(report.reference.selectProduct.p95Ms, 5);
  assert.equal(report.desktop.filterItems.p99Ms, 7);
  assert.equal(report.desktop.initialMiB, 1);
  assert.equal(report.reference.peakMiB, 2);
});

test("rejects absent samples, missing pairs, repeated order, Debug and mismatched quantiles", () => {
  const a = run(1, "reference", 8);
  const b = run(1, "desktop", 4);
  const report = (...runs) => summarizePairs({ mode: "window", runs });
  assert.throws(() => report());
  assert.throws(() => report(a));
  assert.throws(() => report(a, a));
  assert.throws(() => report(a, b, run(2, "reference", 8), run(2, "desktop", 4)));
  b.report.configuration = "Debug";
  assert.throws(() => report(a, b));
  b.report.configuration = "Release";
  b.report.result.interaction.filterItems.samplesMs.pop();
  assert.throws(() => report(a, b));
  b.report.result.interaction.filterItems.samplesMs.push(55);
  assert.throws(() => report(a, b));
});

test("keeps budget misses and reports the largest payload even if the median is good", () => {
  function api(round, key, overBudget) {
    const samplesMs = Array(50).fill(overBudget ? 201 : 1);
    const results = {};
    for (const name of ["home", "search", "delivery", "record", "link", "replay", "renameRace"]) {
      results[name] = { samplesMs, ...latency(samplesMs), maxResponseBytes: overBudget ? 65000 : 100,
        requestsPerSecond: 1, withinBudget: !overBudget };
    }
    return { round, key, timed: { readyMs: 1, firstListMs: 2, results }, recovered: { readyMs: 1, firstReplayMs: 2 } };
  }
  const report = summarizePairs({ mode: "direct-http", runs: [
    api(1, "reference", false), api(1, "api", false), api(2, "api", true), api(2, "reference", false),
  ] });
  assert.deepEqual(report.api.operations.home.overBudget, [2]);
  assert.deepEqual(report.reference.operations.replay.overBudget, []);
  assert.equal(report.api.operations.search.largestBytes, 65000);
});

test("keeps the large virtual list and the small complete list in separate pairs", () => {
  const runs = [run(1, "reference", 3), run(1, "desktop", 5)];
  for (const { report } of runs) {
    report.mode = "large-window";
    report.dataset = { products: 2, itemsPerProduct: 1000 };
  }
  const summarize = () => summarizePairs({ mode: "large-window", runs });
  assert.equal(summarize().desktop.filterItems.p95Ms, 5);
  runs[0].report.dataset = { products: 12, itemsPerProduct: 8 };
  assert.throws(summarize);
  runs[0].report.mode = "window";
  assert.throws(summarize);
});

test("browser timing requires matching Chromium, complete interactions and checked request counts", () => {
  const result = (time, apiRequests) => {
    const samplesMs = Array(50).fill(time);
    return { ...latency(samplesMs), samplesMs, apiRequests };
  };
  const browser = { version: "Chromium/1", firstHomeMs: 100, home: result(10, 700),
    search: result(30, 650), rename: result(20, 100), finalRevision: 56 };
  const runs = ["reference", "api"].map(key => ({ key, round: 1, browser: structuredClone(browser) }));
  const summarize = () => summarizePairs({ mode: "browser", runs });
  assert.equal(summarize().api.search.p95Ms, 30);
  assert.equal(summarize().reference.firstHomeMs, 100);
  runs[0].browser.version = "Chromium/2";
  assert.throws(summarize);
  runs[0].browser.version = browser.version;
  runs[0].browser.home.apiRequests--;
  assert.throws(summarize);
  runs[0].browser.home.apiRequests++;
  runs[1].browser.finalRevision = 55;
  assert.throws(summarize);
  runs[1].browser.finalRevision = 56;
  runs[1].browser.rename.samplesMs.splice(2, 1);
  assert.throws(summarize);
});
