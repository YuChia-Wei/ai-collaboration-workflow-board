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

function allocationRun(round, key, bytes) {
  const rust = key === "desktop";
  const sample = n => Array(50).fill(n);
  const operation = () => ({
    bytesPerOperation: bytes, samplesBytes: sample(bytes),
    ...rust ? {
      allocations: sample(5), reallocations: sample(2), deallocations: sample(4), freedBytes: sample(80),
      sqlitePeakBytes: sample(100 * round), sqliteEndBytes: sample(90),
      sqlitePeakBlocks: sample(10), sqliteEndBlocks: sample(5),
    } : { gen0: 1, gen1: 0, gen2: 0, pauseMs: 0.2 },
  });
  const retention = Array.from({ length: 11 }, (_, i) => ({
    workingSetBytes: 2048, processPeakBytes: 4096,
    ...rust ? {
      reads: i * 200, liveRustBytes: 1000 + i, liveRustBlocks: 8,
      sqliteBytes: 0, sqliteBlocks: 0, fileDescriptors: 5,
    } : { liveManagedBytes: 500 + i, handles: null },
  }));
  const allocations = { directory: operation(), read: operation(), edit: operation(), replay: operation(), renamePair: operation() };
  const result = { allocations, retention };
  if (rust) {
    result.controls = { emptyRounds: 10000, emptyIntervalNs: 120, emptyBytes: 0,
      allocationBytes: 8192, grownBytes: 16384, releasedBytes: 16384, sqlitePeakBytes: 10000 };
    allocations.recoveredReceipts = 110;
  }
  return { round, key, report: { version: "board-desktop-v1", mode: rust ? "allocations" : "workspace",
    configuration: "Release", platform: "linux", warmup: 5, samples: 50,
    dataset: { products: 12, itemsPerProduct: 8 }, result } };
}

test("keeps per-runtime allocation means, native peaks and unobserved counters distinct", () => {
  const runs = [allocationRun(1, "reference", 700), allocationRun(1, "desktop", 500),
    allocationRun(2, "desktop", 100), allocationRun(2, "reference", 400)];
  const { desktop, reference } = summarizePairs({ mode: "allocations", runs });
  assert.equal(desktop.measurements.edit.bytesPerOperation, 300);
  assert.equal(reference.measurements.read.bytesPerOperation, 550);
  assert.equal(desktop.measurements.renamePair.sqlitePeakBytes, 200);
  assert.equal(desktop.measurements.replay.gen1, undefined);
  assert.equal(reference.measurements.replay.sqlitePeakBlocks, undefined);
  assert.equal(reference.checkpoints.at(-1).handles, null);
  assert.deepEqual(desktop.checkpoints.at(-1), { reads: 2000, liveRustBytes: 1010, liveRustBlocks: 8,
    sqliteBytes: 0, sqliteBlocks: 0, fileDescriptors: 5, handles: null, workingSetBytes: 2048, processPeakBytes: 4096 });
});

test("refuses partial, inconsistent or uncalibrated allocation reports", () => {
  for (const mutate of [
    (a, b) => b.controls.grownBytes--,
    (a, b) => b.controls.emptyBytes++,
    (a, b) => b.allocations.recoveredReceipts--,
    (a, b) => b.allocations.read.allocations.pop(),
    (a, b) => b.allocations.edit.reallocations[1] = -1,
    (a, b) => b.allocations.replay.samplesBytes[2]++,
    (a, b) => b.allocations.directory.sqliteEndBytes[3] = 101,
    (a, b) => b.retention[1].reads = 800,
    (a, b) => b.retention[5].fileDescriptors = 0,
    a => a.allocations.read.gen2 = null,
    a => a.allocations.renamePair.pauseMs = -1,
    a => a.retention[0].handles = 0,
    a => a.retention.pop(),
  ]) {
    const runs = [allocationRun(1, "reference", 100), allocationRun(1, "desktop", 300)];
    mutate(...runs.map(r => r.report.result));
    assert.throws(() => summarizePairs({ mode: "allocations", runs }), String(mutate));
  }
});

test("a platform that reports no peak never contributes an invented zero", () => {
  const a = run(1, "reference", 7);
  const b = run(1, "desktop", 4);
  const summarize = () => summarizePairs({ mode: "window", runs: [a, b] });
  a.report.result.interaction.after.processPeakBytes = null;
  assert.equal(summarize().reference.peakMiB, null);
  assert.equal(summarize().desktop.peakMiB, 2);
  a.report.result.interaction.after.processPeakBytes = 0;
  assert.throws(summarize);
  delete a.report.result.interaction.after.processPeakBytes;
  assert.throws(summarize);
  a.report.result.interaction.after.processPeakBytes = null;
  b.report.result.interaction.initial.workingSetBytes = 0;
  assert.throws(summarize);
});

test("preserves Windows handles and Darwin process memory with no Linux file descriptors", () => {
  for (const platform of ["windows", "macos"]) {
    const a = allocationRun(1, "reference", 700);
    const b = allocationRun(1, "desktop", 400);
    b.report.platform = platform;
    for (const point of b.report.result.retention) {
      point.fileDescriptors = null;
      point.handles = platform === "windows" ? 71 : null;
    }
    const summarize = () => summarizePairs({ mode: "allocations", runs: [a, b] });
    const { desktop } = summarize();
    assert.equal(desktop.checkpoints[0].handles, platform === "windows" ? 71 : null);
    assert.equal(desktop.checkpoints[0].fileDescriptors, null);
    assert.equal(desktop.checkpoints[0].workingSetBytes, 2048);
    b.report.result.retention[9].handles = 0;
    assert.throws(summarize);
  }
});
