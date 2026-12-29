// Summarize per-round quantiles; merging 50-sample distributions would answer another question.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { latency } from "./measurements.mjs";

function median(values) {
  assert.ok(values.length && values.every(Number.isFinite), "Missing or non-numeric observation");
  const sorted = values.toSorted((a, b) => a - b);
  const middle = Math.floor(sorted.length / 2);
  return sorted.length % 2 ? sorted[middle] : (sorted[middle - 1] + sorted[middle]) / 2;
}

const mib = bytes => bytes / (1024 * 1024);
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

function desktop(runs, mode) {
  const results = runs.map(r => r.report.result);
  if (mode === "window" || mode === "large-window") {
    return {
      startupMs: summarize(results, r => r.startupMs),
      initialMiB: summarize(results, r => mib(r.interaction.initial.workingSetBytes)),
      afterMiB: summarize(results, r => mib(r.interaction.after.workingSetBytes)),
      peakMiB: summarize(results, r => mib(r.interaction.after.processPeakBytes)),
      selectProduct: times(results, r => r.interaction.selectProduct),
      filterItems: times(results, r => r.interaction.filterItems),
    };
  }
  const operations = ["directory", "read", "edit", "replay", "renamePair"];
  return {
    openMs: summarize(results, r => r.latency.openMs),
    readStartMiB: summarize(results, r => mib(r.retention[0].workingSetBytes)),
    readEndMiB: summarize(results, r => mib(r.retention.at(-1).workingSetBytes)),
    peakMiB: summarize(results, r => mib(r.retention.at(-1).processPeakBytes)),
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

export function summarizePairs({ mode, runs }) {
  assert.ok(["direct-http", "gateway-http", "browser", "workspace", "window", "large-window"].includes(mode));
  assert.ok(runs.length && runs.length % 2 === 0, "Require complete paired rounds");
  const api = mode.endsWith("-http");
  const keys = ["reference", api || mode === "browser" ? "api" : "desktop"];
  for (const [i, run] of runs.entries()) {
    const round = Math.floor(i / 2) + 1;
    assert.equal(run.round, round, "Missing round");
    assert.equal(run.key, (round % 2 ? keys : keys.toReversed())[i % 2], "Unexpected run order");
    if (api) {
      assert.equal(!!run.large, !!runs[0].large);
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
      assert.equal(run.report.mode, mode);
      assert.equal(run.report.configuration, "Release");
      assert.deepEqual(run.report.dataset, mode === "large-window"
        ? { products: 2, itemsPerProduct: 1000 } : { products: 12, itemsPerProduct: 8 });
    }
  }
  const report = { mode, rounds: runs.length / 2 };
  for (const key of keys) {
    const group = runs.filter(r => r.key === key);
    report[key] = api ? http(group) : mode === "browser" ? browser(group) : desktop(group, mode);
  }
  return report;
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  assert.ok(process.argv[2], "Supply a JSON file produced by compare or compare-desktop");
  console.log(JSON.stringify(summarizePairs(JSON.parse(readFileSync(process.argv[2], "utf8"))), null, 2));
}
