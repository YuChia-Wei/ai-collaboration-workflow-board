import assert from "node:assert/strict";
import test from "node:test";
import { latency } from "./measurements.mjs";
import { columns } from "./allocation-report.mjs";
import { profile } from "./http.mjs";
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

function httpAllocationRun(round, key, gateway) {
  function service(rust) {
    if (rust) return {
      initial: { configuration: "Release", instrument: "stats_alloc::System", liveBytes: 4567, liveBlocks: 12,
        sqliteBytes: 0, sqliteBlocks: 0, workingSetBytes: 10000,
        controls: allocationRun(1, "desktop", 150).report.result.controls },
      empty: { allocatedBytes: 80, allocations: 3, reallocations: 1, deallocations: 2, freedBytes: 50,
        sqlitePeakBytes: 0, sqlitePeakBlocks: 0, sqliteEndBytes: 0, sqliteEndBlocks: 0 },
    };
    return { initial: { runtime: "10", serverGC: true, liveBytes: 12345, workingSetBytes: 30000 },
      empty: { allocatedBytes: 100, gen0: 0, gen1: 0, gen2: 0, pauseTicks: 0 } };
  }
  const services = { api: service(key === "api") };
  if (gateway) services.gateway = service(false);
  const operations = {};
  const reads = { home: 13, search: 13, delivery: 1, record: 1, link: 1, replay: 1, renameRace: 2 };
  for (const [name, count] of Object.entries(reads)) {
    const edge = Object.fromEntries(Object.entries(services).map(([n, s]) => [n, s.initial]));
    const memory = Object.fromEntries(Object.entries(services).map(([n, s]) =>
      [n, s.initial.instrument ? { ...s.empty, allocatedBytes: 270, sqlitePeakBytes: 500, sqlitePeakBlocks: 3 }
        : { ...s.empty, allocatedBytes: 890, pauseTicks: 20 }]));
    const samples = Array.from({ length: 50 }, () => ({ memory, requests: count }));
    operations[name] = columns({ before: edge, samples, after: structuredClone(edge) }, services);
  }
  return { key, round, operations, services };
}

test("HTTP allocation windows keep the gateway managed and the Rust host native", () => {
  for (const gateway of [true, false]) {
    const mode = gateway ? "gateway-allocations" : "direct-allocations";
    const runs = ["reference", "api"].map(key => httpAllocationRun(1, key, gateway));
    const report = summarizePairs({ mode, runs, profile });
    assert.throws(() => summarizePairs({ mode, runs, profile: { ...profile, warmups: 0 } }));
    assert.equal(report.reference.api.measurements.search.pauseMs, 0.1);
    assert.equal(report.api.api.measurements.home.sqlitePeakBytes, 500);
    assert.equal(report.api.api.measurements.link.bytesPerOperation, 270);
    assert.equal(report.api.api.emptyBytes, 80);
    assert.equal(report.api.api.measurements.home.collections, undefined);
    if (gateway) assert.equal(report.api.gateway.measurements.home.bytesPerOperation, 890);
    else assert.equal(report.api.gateway, undefined);
  }
});

test("rejects missing services, invalid collection windows, changed heap sampler or batch counts", () => {
  const original = ["reference", "api"].map(key => httpAllocationRun(1, key, true));
  for (const mutate of [
    (a, b) => delete b.services.gateway,
    (a, b) => b.operations.replay.api.allocations.pop(),
    (a, b) => b.services.api.empty.allocatedBytes = -1,
    (a, b) => b.operations.home.api.sqlitePeakBytes[19] = 0,
    (a, b) => b.operations.record.api.after.configuration = "Debug",
    (a, b) => b.operations.link.api.after.controls.releasedBytes--,
    (a, b) => b.operations.renameRace.requests[48] = 1,
    (a, b) => b.operations.delivery.gateway.allocatedBytes[3] = null,
    a => delete a.operations.search,
    a => a.operations.home.requests.pop(),
    a => a.operations.replay.api.after.serverGC = false,
    a => a.operations.record.gateway.gen1[12] = -1,
  ]) {
    const runs = structuredClone(original);
    mutate(...runs);
    assert.throws(() => summarizePairs({ mode: "gateway-allocations", runs, profile }), String(mutate));
  }
});

function repeatedlyRead(key, round = 1, gateway = true, platform = "linux") {
  const run = httpAllocationRun(round, key, gateway);
  const services = structuredClone(run.services);
  const rust = key === "api";
  if (rust) {
    services.api.initial.controls.emptyIntervalNs++;
    Object.assign(services.api.initial, {
      platform, fileDescriptors: platform === "linux" ? 14 : null,
      processPeakBytes: platform === "linux" ? 15000 : null, handles: null,
    });
  }
  const baseline = Object.fromEntries(Object.entries(services).map(([name, s]) => [name, structuredClone(s.initial)]));
  const checkpoints = Array.from({ length: 10 }, (_, index) => {
    const current = structuredClone(baseline);
    const n = index + 1;
    current.api.liveBytes += n * round;
    return { operations: 200 * n, requests: 1400 * n, bytes: 10000 * n, services: current };
  });
  run.retention = { services, baseline, checkpoints };
  return run;
}

test("keeps paired live heaps, SQLite, gateway and unavailable OS readings separate across 14,000 reads", () => {
  for (const gateway of [false, true]) {
    const mode = gateway ? "gateway-allocations" : "direct-allocations";
    const runs = [repeatedlyRead("reference", 1, gateway), repeatedlyRead("api", 1, gateway),
      repeatedlyRead("api", 2, gateway), repeatedlyRead("reference", 2, gateway)];
    const result = summarizePairs({ mode, runs, profile });
    const observations = result.api.api.retention;
    assert.equal(observations.length, 11);
    assert.deepEqual(observations[0], {
      operations: 0, requests: 0, liveBytes: 4567, liveBlocks: 12, workingSetBytes: 10000,
      processPeakBytes: 15000, fileDescriptors: 14, handles: null, sqliteBytes: 0, sqliteBlocks: 0,
    });
    assert.equal(observations[10].liveBytes, 4582);
    assert.deepEqual(result.reference.api.retention.at(-1), {
      operations: 2000, requests: 14000, liveBytes: 12360, workingSetBytes: 30000,
    });
    if (gateway) assert.equal(result.api.gateway.retention[7].liveBytes, 12345);
    else assert.equal(result.api.gateway, undefined);
    const windows = ["reference", "api"].map(key => repeatedlyRead(key, 1, gateway, "windows"));
    const last = summarizePairs({ mode, runs: windows, profile }).api.api.retention.at(-1);
    for (const name of ["handles", "fileDescriptors", "processPeakBytes"]) assert.equal(last[name], null);
  }
});

test("rejects incomplete repeated reads, changing samplers, unmatched pairs and missing OS counters", () => {
  for (const mutate of [
    a => delete a.retention,
    a => a.retention.checkpoints.pop(),
    a => a.retention.checkpoints[8].operations--,
    a => a.retention.checkpoints[1].requests++,
    a => a.retention.checkpoints[2].bytes = 0,
    a => delete a.retention.baseline.gateway,
    a => a.retention.services.api.initial.runtime = "11",
    a => a.retention.checkpoints[6].services.api.serverGC = false,
    (a, b) => b.retention.services.api.empty.allocatedBytes = -1,
    (a, b) => b.retention.checkpoints[4].services.api.controls.emptyIntervalNs++,
    (a, b) => b.retention.baseline.api.fileDescriptors = null,
    (a, b) => b.retention.checkpoints[0].services.api.workingSetBytes = null,
    (a, b) => b.retention.checkpoints[0].services.api.processPeakBytes = 0,
    (a, b) => b.retention.checkpoints[3].services.api.platform = "darwin",
    (a, b) => b.retention.checkpoints[7].services.api.sqliteBlocks = null,
    (a, b) => b.retention.checkpoints[7].services.api.instrument = "other",
    (a, b) => b.retention.checkpoints[9].services.gateway.liveBytes = 0,
  ]) {
    const runs = ["reference", "api"].map(key => repeatedlyRead(key));
    mutate(...runs);
    assert.throws(() => summarizePairs({ mode: "gateway-allocations", runs, profile }), String(mutate));
  }
});

function directoryRun(round, key, full = 32000) {
  const rust = key === "core";
  function sample(bytes, iterations) {
    return { iterations, bytes: Array(7).fill(bytes * iterations), allocations: Array(7).fill(bytes ? iterations : 0),
      sqlitePeakBytes: Array(7).fill(iterations === 200 ? 45000 : 0) };
  }
  const sizes = [1, 12, 100];
  const control = { boxAndUnbox: rust ? 4 : 24, unbox: 0, validateName: 0 };
  const pages = sizes.map(size => ({ size, registry: size === 100 ? full : 2048, collaboration: size * 1600 }));
  const report = { rounds: 7, control, pages };
  if (rust) {
    report.configuration = "Release";
    report.instrument = "stats_alloc::System";
    report.samples = {
      boxAndUnbox: sample(4, 10000), unbox: sample(0, 10000), validateName: sample(0, 10000),
      pages: pages.map(p => ({ size: p.size, registry: sample(p.registry, 200), collaboration: sample(p.collaboration, 200) })),
    };
  } else {
    report.tieredCompilation = false;
    report.il = [{ assembly: "WorkflowBoard.Composition", methods: 120, sites: [] }];
  }
  return { round, key, report, products: 100, receipts: 100 };
}

test("reports synchronous seven-round medians, every population and individual budget misses", () => {
  const runs = [directoryRun(1, "reference", 21000), directoryRun(1, "core"),
    directoryRun(2, "core", 27000), directoryRun(2, "reference", 19000)];
  const report = summarizePairs({ mode: "directory", runs });
  assert.equal(report.core.instrument, "stats_alloc::System");
  assert.equal(report.reference.control.boxAndUnbox, 24);
  assert.equal(report.reference.pages[2].registry, 20000);
  assert.equal(report.core.pages[2].registry, 29500);
  assert.equal(report.core.pages[2].collaboration, 160000);
  assert.deepEqual(report.core.overBudget, [{ round: 1, exceeded: ["registry"] }]);
  assert.deepEqual(report.reference.overBudget, []);
});

test("directory counters reject bad controls, mixed sizes, unverified writes and invented medians", () => {
  for (const mutate of [
    a => a.report.rounds--,
    a => a.report.il = [],
    a => a.report.tieredCompilation = true,
    a => a.report.pages[1].size = 1,
    a => a.report.control.unbox++,
    a => a.report.pages[0].registry = null,
    (a, b) => b.receipts--,
    (a, b) => b.report.samples.pages[0].registry.allocations.pop(),
    (a, b) => b.report.samples.pages[0].collaboration.bytes.fill(0),
    (a, b) => b.report.samples.pages[1].registry.sqlitePeakBytes[5] = 0,
    (a, b) => b.report.samples.pages[2].collaboration.iterations--,
    (a, b) => b.report.samples.pages[0].size = 100,
    (a, b) => b.report.samples.boxAndUnbox.bytes[1] = 0,
    (a, b) => b.report.samples.unbox.bytes[6] = 4,
    (a, b) => b.report.samples.validateName.iterations++,
    (a, b) => b.report.pages[1].registry++,
  ]) {
    const runs = [directoryRun(1, "reference"), directoryRun(1, "core")];
    mutate(...runs);
    assert.throws(() => summarizePairs({ mode: "directory", runs }), String(mutate));
  }
});
