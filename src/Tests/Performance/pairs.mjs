// Summarize per-round quantiles; merging 50-sample distributions would answer another question.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { latency } from "./measurements.mjs";
import { directoryMemory, httpMemory, verifyDirectory, verifyHttpMemory, verifyReadCounts } from "./allocation-report.mjs";

function median(values) {
  assert.ok(values.length && values.every(Number.isFinite), "Missing or non-numeric observation");
  const sorted = values.toSorted((a, b) => a - b);
  const middle = Math.floor(sorted.length / 2);
  return sorted.length % 2 ? sorted[middle] : (sorted[middle - 1] + sorted[middle]) / 2;
}

function mib(bytes) {
  assert.ok(positive(bytes), "Missing or invalid process memory reading");
  return bytes / (1024 * 1024);
}

// Some systems have no peak counter. Do not feed null to arithmetic
// or compute a median using only the rounds that happened to have it.
function peakMiB(runs, select) {
  const peaks = runs.map(select);
  assert.ok(peaks.every(n => n === null || positive(n)), "Invalid process peak");
  return peaks.includes(null) ? null : summarize(peaks, mib);
}
const summarize = (runs, select) => Number(median(runs.map(select)).toFixed(2));

function times(runs, select) {
  const measured = runs.map(select);
  const observed = measured.map(point => {
    assert.equal(point.samplesMs.length, 50);
    const computed = latency(point.samplesMs);
    for (const [key, value] of Object.entries(computed)) {
      if (key !== "p99Ms" || key in point) assert.equal(point[key], value, key);
    }
    return computed;
  });
  return Object.fromEntries(Object.keys(observed[0]).map(key => [key, summarize(observed, item => item[key])]));
}

function http(runs) {
  const summary = {
    readyMs: summarize(runs, r => r.timed.readyMs),
    firstListMs: summarize(runs, r => r.timed.firstListMs),
    reopenedMs: summarize(runs, r => r.recovered.readyMs),
    recoveredMs: summarize(runs, r => r.recovered.firstReplayMs),
    services: {}, operations: {},
  };
  for (const name of Object.keys(runs[0].timed.after ?? {})) {
    summary.services[name] = {
      idleMiB: summarize(runs, r => mib(r.timed.idle[name].rssBytes)),
      peakMiB: summarize(runs, r => mib(r.timed.after[name].peakBytes)),
      cpuMs: summarize(runs, r => r.timed.after[name].cpuMs - r.timed.before[name].cpuMs),
    };
    if (runs[0].retention) {
      summary.services[name].readStartMiB = summarize(runs, r => mib(r.retention.baseline[name].rssBytes));
      summary.services[name].readEndMiB = summarize(runs, r => mib(r.retention.checkpoints.at(-1).services[name].rssBytes));
    }
  }
  for (const name of ["home", "search", "delivery", "record", "link", "replay", "renameRace"]) {
    const result = r => r.timed.results[name];
    summary.operations[name] = {
      ...times(runs, result),
      requestsPerSecond: summarize(runs, r => result(r).requestsPerSecond),
      largestBytes: Math.max(...runs.map(r => result(r).maxResponseBytes)),
      overBudget: runs.filter(r => !result(r).withinBudget).map(r => r.round),
    };
  }
  if (runs[0].large) {
    assert.ok(runs.every(r => r.large.count === 1000));
    summary.large = {
      first100P95: summarize(runs, r => r.large.first100.p95Ms),
      last100P95: summarize(runs, r => r.large.last100.p95Ms),
      writeP95: summarize(runs, r => r.large.writeMs.p95Ms),
      read: times(runs, r => ({ ...r.large.readMs, samplesMs: r.large.readSamplesMs })),
      meanBytes: summarize(runs, r => r.large.meanBytes),
    };
  }
  return summary;
}

const desktopOperations = ["directory", "read", "edit", "replay", "renamePair"];
const mean = samples => samples.reduce((sum, n) => sum + n, 0) / samples.length;
const natural = n => Number.isSafeInteger(n) && n >= 0;
const positive = n => natural(n) && n > 0;

// Keep the managed heap, the Rust allocator, SQLite high water marks and RSS
// separate. Neither runtime should appear to have zero unobserved allocations.
export function verifyAllocations(report, rust) {
  assert.equal(report.version, "board-desktop-v1");
  assert.equal(report.mode, rust ? "allocations" : "workspace");
  assert.equal(report.warmup, 5);
  assert.equal(report.samples, 50);
  const { controls, allocations, retention } = report.result;
  if (rust) {
    assert.equal(controls.emptyRounds, 10000);
    assert.equal(controls.emptyBytes, 0);
    assert.ok(positive(controls.emptyIntervalNs) && positive(controls.sqlitePeakBytes));
    assert.deepEqual([controls.allocationBytes, controls.grownBytes, controls.releasedBytes], [8192, 16384, 16384]);
    assert.equal(allocations.recoveredReceipts, 110);
  }
  for (const name of desktopOperations) {
    const op = allocations[name];
    assert.equal(op.samplesBytes.length, report.samples);
    assert.ok(op.samplesBytes.every(natural) && op.bytesPerOperation > 0, name);
    assert.equal(mean(op.samplesBytes), op.bytesPerOperation);
    if (!rust) {
      for (const key of ["gen0", "gen1", "gen2"]) assert.ok(natural(op[key]), key);
      assert.ok(Number.isFinite(op.pauseMs) && op.pauseMs >= 0);
      continue;
    }
    for (const key of ["allocations", "reallocations", "deallocations", "freedBytes",
      "sqlitePeakBytes", "sqliteEndBytes", "sqlitePeakBlocks", "sqliteEndBlocks"]) {
      assert.equal(op[key].length, report.samples, key);
      assert.ok(op[key].every(natural), key);
    }
    for (const key of ["Bytes", "Blocks"]) {
      const end = op["sqliteEnd" + key];
      assert.ok(op["sqlitePeak" + key].every((peak, i) => peak > 0 && peak >= end[i]), key);
    }
  }
  assert.equal(retention.length, 11);
  for (const [index, point] of retention.entries()) {
    if (rust) {
      assert.equal(point.reads, 200 * index);
      assert.ok(positive(point.liveRustBytes) && positive(point.liveRustBlocks));
      assert.ok(natural(point.sqliteBytes) && natural(point.sqliteBlocks));
      if (report.platform === "linux") assert.ok(positive(point.fileDescriptors));
      else assert.equal(point.fileDescriptors, null);
      if (report.platform === "windows") assert.ok(point.handles === null || positive(point.handles));
      else assert.ok(point.handles === undefined || point.handles === null);
    } else {
      assert.ok(positive(point.liveManagedBytes));
      assert.ok(point.handles === null || positive(point.handles));
    }
    if (!rust || ["linux", "windows", "macos"].includes(report.platform)) {
      assert.ok(positive(point.workingSetBytes));
      if (rust && report.platform === "linux") assert.ok(positive(point.processPeakBytes));
      else assert.ok(point.processPeakBytes === null || positive(point.processPeakBytes));
    } else {
      assert.equal(point.workingSetBytes, null);
      assert.equal(point.processPeakBytes, null);
    }
  }
}

function allocationReport(runs) {
  const rust = runs[0].key === "desktop";
  const reports = runs.map(run => run.report.result);
  const output = {
    instrument: rust ? "stats_alloc::System" : "GC.GetTotalAllocatedBytes(true)",
    measurements: {},
    checkpoints: [],
  };
  if (rust) output.emptyIntervalNs = summarize(reports, r => r.controls.emptyIntervalNs);
  for (const name of desktopOperations) {
    const samples = reports.map(r => r.allocations[name]);
    const details = { bytesPerOperation: summarize(samples, s => s.bytesPerOperation) };
    if (rust) {
      for (const key of ["allocations", "reallocations", "deallocations", "freedBytes"]) {
        details[key + "PerOperation"] = summarize(samples, s => mean(s[key]));
      }
      for (const key of ["sqlitePeakBytes", "sqlitePeakBlocks", "sqliteEndBytes", "sqliteEndBlocks"]) {
        details[key] = Math.max(...samples.map(s => Math.max(...s[key])));
      }
    } else {
      for (const key of ["gen0", "gen1", "gen2", "pauseMs"]) {
        details[key] = summarize(samples, s => s[key]);
      }
    }
    output.measurements[name] = details;
  }
  for (let i = 0; i <= 10; i++) {
    const all = reports.map(r => r.retention[i]);
    const point = { reads: i * 200 };
    const fields = rust
      ? ["liveRustBytes", "liveRustBlocks", "sqliteBytes", "sqliteBlocks", "fileDescriptors", "handles"]
      : ["liveManagedBytes", "handles"];
    for (const key of [...fields, "workingSetBytes", "processPeakBytes"]) {
      point[key] = all.every(row => natural(row[key])) ? summarize(all, row => row[key]) : null;
    }
    output.checkpoints.push(point);
  }
  return output;
}

function desktop(runs, mode) {
  if (mode === "allocations") return allocationReport(runs);
  const results = runs.map(r => r.report.result);
  if (mode === "window" || mode === "large-window") {
    return {
      startupMs: summarize(results, r => r.startupMs),
      initialMiB: summarize(results, r => mib(r.interaction.initial.workingSetBytes)),
      afterMiB: summarize(results, r => mib(r.interaction.after.workingSetBytes)),
      peakMiB: peakMiB(results, r => r.interaction.after.processPeakBytes),
      selectProduct: times(results, r => r.interaction.selectProduct),
      filterItems: times(results, r => r.interaction.filterItems),
    };
  }
  const operations = desktopOperations;
  return {
    openMs: summarize(results, r => r.latency.openMs),
    readStartMiB: summarize(results, r => mib(r.retention[0].workingSetBytes)),
    readEndMiB: summarize(results, r => mib(r.retention.at(-1).workingSetBytes)),
    peakMiB: peakMiB(results, r => r.retention.at(-1).processPeakBytes),
    databaseBytes: summarize(runs, r => r.databases.latency.bytes),
    ...Object.fromEntries(operations.map(name => [name, times(results, r => r.latency[name])])),
  };
}

function browser(runs) {
  return {
    version: runs[0].browser.version,
    firstHomeMs: summarize(runs, r => r.browser.firstHomeMs),
    home: times(runs, r => r.browser.home),
    search: times(runs, r => r.browser.search),
    rename: times(runs, r => r.browser.rename),
  };
}

export function summarizePairs({ mode, runs, profile }) {
  assert.ok(["direct-http", "gateway-http", "browser", "workspace", "window", "large-window", "allocations",
    "direct-allocations", "gateway-allocations", "directory"].includes(mode));
  assert.ok(runs.length && runs.length % 2 === 0, "Require complete paired rounds");
  const api = mode.endsWith("-http");
  const httpCounters = mode.endsWith("-allocations");
  if (httpCounters) {
    assert.deepEqual(profile, { id: "board-local-v2", products: 12, cards: 8, observations: 20, batch: 6,
      warmups: 5, samples: 50, timeoutMs: 5000 });
  }
  const web = api || httpCounters || mode === "browser";
  const keys = ["reference", web ? "api" : mode === "directory" ? "core" : "desktop"];
  for (const [i, run] of runs.entries()) {
    const round = Math.floor(i / 2) + 1;
    assert.equal(run.round, round, "Missing round");
    assert.equal(run.key, (round % 2 ? keys : keys.toReversed())[i % 2], "Unexpected run order");
    if (mode === "directory") verifyDirectory(run);
    else if (httpCounters) {
      assert.equal(!!run.retention, !!runs[0].retention);
      if (run.retention && run.key === "api") {
        const expected = runs.find(r => r.key === "api").retention.services.api.initial.platform;
        assert.equal(run.retention.services.api.initial.platform, expected);
      }
      verifyHttpMemory(run, mode === "gateway-allocations");
    } else if (api) {
      assert.equal(!!run.large, !!runs[0].large);
      if (run.retention) verifyReadCounts(run.retention);
      assert.equal(!!run.retention, !!runs[0].retention);
    } else {
      if (mode === "browser") {
        assert.ok(run.browser.version && run.browser.firstHomeMs > 0);
        assert.equal(run.browser.version, runs[0].browser.version);
        assert.equal(run.browser.finalRevision, 56);
        assert.equal(run.browser.home.apiRequests, 700);
        assert.equal(run.browser.search.apiRequests, 650);
        assert.equal(run.browser.rename.apiRequests, 100);
        continue;
      }
      if (mode === "allocations") verifyAllocations(run.report, run.key === "desktop");
      else assert.equal(run.report.mode, mode);
      assert.equal(run.report.configuration, "Release");
      assert.deepEqual(run.report.dataset, mode === "large-window"
        ? { products: 2, itemsPerProduct: 1000 } : { products: 12, itemsPerProduct: 8 });
    }
  }
  const report = { mode, rounds: runs.length / 2 };
  for (const key of keys) {
    const group = runs.filter(r => r.key === key);
    if (mode === "directory") report[key] = directoryMemory(group, summarize);
    else if (httpCounters) report[key] = httpMemory(group, summarize);
    else report[key] = api ? http(group) : mode === "browser" ? browser(group) : desktop(group, mode);
  }
  return report;
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  assert.ok(process.argv[2], "Supply a JSON file produced by the comparison tools");
  console.log(JSON.stringify(summarizePairs(JSON.parse(readFileSync(process.argv[2], "utf8"))), null, 2));
}
