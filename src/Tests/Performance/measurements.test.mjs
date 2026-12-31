import assert from "node:assert/strict";
import { test } from "node:test";
import { assessAllocations, summarize, summarizeMemory, outcome } from "./measurements.mjs";

function givenTwentyCompletedBatches(slowest = 1000) {
  const elapsed = [slowest, ...Array.from({ length: 19 }, (_, index) => 19 - index)];
  return elapsed.map((ms, index) => ({ ms, requests: 7, bytes: index === 10 ? 120 : 100 }));
}

function whenReporting(samples, maxBytes = 120) {
  return summarize(samples, { budget: 19, duration: 2000, maxBytes });
}

function thenReportIncludesTheWholeBatch(report) {
  assert.equal(report.samples, 20);
  assert.equal(report.requests, 140);
  assert.equal(report.p50Ms, 10);
  assert.equal(report.p95Ms, 19);
  assert.equal(report.p99Ms, 1000);
  assert.equal(report.maxMs, 1000);
  assert.equal(report.maxResponseBytes, 120);
  assert.equal(report.operationsPerSecond, 10);
  assert.equal(report.requestsPerSecond, 70);
  assert.equal(report.withinBudget, true);
}

test("A batch is one sample and the nearest rank includes equality at the p95 budget", () => {
  const batches = givenTwentyCompletedBatches();

  const report = whenReporting(batches);

  thenReportIncludesTheWholeBatch(report);
});

function givenSlightlySlowBatch() {
  const samples = givenTwentyCompletedBatches();
  samples[1].ms = 19.0001;
  return samples;
}

function thenBreachIsReportedBeforeRounding(report) {
  assert.equal(report.withinBudget, false);
  assert.ok(report.p95Ms > report.budgetMs);
}

test("Rounding the printed value cannot hide a missed latency target", () => {
  const batches = givenSlightlySlowBatch();

  const report = whenReporting(batches);

  thenBreachIsReportedBeforeRounding(report);
});

function thenResponseLimitIsExceeded(report) {
  assert.equal(report.withinBudget, false);
  assert.equal(report.maxResponseBytes, 120);
  assert.equal(report.budgetBytes, 119);
  assert.equal(report.p95Ms, report.budgetMs);
}

test("One oversized response batch exceeds its volume limit even when the latency target holds", () => {
  const batches = givenTwentyCompletedBatches();

  const report = whenReporting(batches, 119);

  thenResponseLimitIsExceeded(report);
});

function givenIncompleteResults() {
  return [
    [],
    [{ ms: NaN, requests: 1, bytes: 4 }],
    [{ ms: -1, requests: 1, bytes: 4 }],
    [{ ms: 1, requests: 0, bytes: 4 }],
    [{ ms: 1, requests: 1, bytes: -1 }],
  ];
}

function whenTryingToReport(samples) {
  try {
    return { report: whenReporting(samples) };
  } catch (error) {
    return { error };
  }
}

function thenNoScoreIsProduced(attempt) {
  assert.equal(attempt.report, undefined);
  assert.match(attempt.error.message, /sample/);
}

test("Missing or invalid measurements cannot receive a passing score", () => {
  const incomplete = givenIncompleteResults();

  for (const samples of incomplete) {
    const attempt = whenTryingToReport(samples);
    thenNoScoreIsProduced(attempt);
  }
});

function givenOneExceededBudget() {
  return { home: { withinBudget: true }, search: { withinBudget: false } };
}

function whenFinishing(results, enforce) {
  return outcome(results, enforce);
}

function thenOnlyEnforcementFailsTheRun(observed, enforced) {
  assert.deepEqual(observed, { exceeded: ["search"], exitCode: 0 });
  assert.deepEqual(enforced, { exceeded: ["search"], exitCode: 1 });
}

test("A proposed budget is visible in both modes and blocks only an enforced run", () => {
  const results = givenOneExceededBudget();

  const observed = whenFinishing(results, false);
  const enforced = whenFinishing(results, true);

  thenOnlyEnforcementFailsTheRun(observed, enforced);
});

function givenTwoDirectoryVisits() {
  const api = { allocatedBytes: 400, gen0: 2, gen1: 1, gen2: 0, pauseTicks: 10000 };
  const gateway = { allocatedBytes: 100, gen0: 0, gen1: 0, gen2: 0, pauseTicks: 0 };
  const heap = liveBytes => ({ liveBytes, workingSetBytes: 20480 });
  return {
    samples: [{ api, gateway }, { api: { ...api, allocatedBytes: 200 }, gateway }],
    before: { api: heap(8000), gateway: heap(2000) },
    after: { api: heap(8100), gateway: heap(1900) },
  };
}

function whenReportingServiceMemory(visits, budget = 400) {
  return summarizeMemory(visits, budget);
}

function thenEachVisitIncludesBothServices(report) {
  assert.equal(report.api.bytesPerOperation, 300);
  assert.equal(report.gateway.bytesPerOperation, 100);
  assert.equal(report.bytesPerOperation, 400);
  assert.deepEqual(report.api.collections, [4, 2, 0]);
  assert.equal(report.api.pauseMs, 2);
  assert.equal(report.gateway.pauseMs, 0);
  assert.equal(report.api.liveGrowthBytes, 100);
  assert.equal(report.gateway.liveGrowthBytes, -100);
  assert.equal(report.withinBudget, true);
}

test("Allocation counts one visit across both services and keeps their GC and live heaps separate", () => {
  const visits = givenTwoDirectoryVisits();

  const report = whenReportingServiceMemory(visits);

  thenEachVisitIncludesBothServices(report);
});

function givenOneExtraByte() {
  const visits = givenTwoDirectoryVisits();
  visits.samples[1].api.allocatedBytes++;
  return visits;
}

function thenOneExtraByteFailsTheAverage(report) {
  assert.equal(report.bytesPerOperation, 400.5);
  assert.equal(report.withinBudget, false);
}

test("A fractional excess per visit cannot disappear through rounding", () => {
  const visits = givenOneExtraByte();

  const report = whenReportingServiceMemory(visits);

  thenOneExtraByteFailsTheAverage(report);
});

function givenUnusableServiceCounters() {
  const missing = givenTwoDirectoryVisits();
  delete missing.samples[1].gateway;
  const negative = givenTwoDirectoryVisits();
  negative.samples[0].api.gen1 = -1;
  const incomplete = givenTwoDirectoryVisits();
  delete incomplete.after.api.liveBytes;
  const empty = givenTwoDirectoryVisits();
  empty.samples = [];
  return [missing, negative, incomplete, empty];
}

function whenReadingInvalidCounters(visits) {
  try {
    return { report: whenReportingServiceMemory(visits) };
  } catch (error) {
    return { error };
  }
}

function thenInvalidCountersHaveNoBudgetResult(attempt) {
  assert.equal(attempt.report, undefined);
  assert.match(attempt.error.message, /memory/i);
}

test("Missing services, invalid counters and missing heap readings invalidate the measurement", () => {
  const cases = givenUnusableServiceCounters();

  for (const visits of cases) {
    const attempt = whenReadingInvalidCounters(visits);
    thenInvalidCountersHaveNoBudgetResult(attempt);
  }
});

function givenDirectoryAtBothLimits() {
  return {
    control: { boxAndUnbox: 24, unbox: 0, validateName: 0 },
    pages: [{ size: 100, registry: 28672, collaboration: 180224 }],
  };
}

function whenAssessingAllocations(readings) {
  return assessAllocations(readings);
}

function thenOnlyTheNamedPathsExceeded(report, expected) {
  assert.deepEqual(report.exceeded, expected);
  assert.equal(report.withinBudget, expected.length === 0);
}

test("Directory and normalization limits identify independent regressions", () => {
  const exact = givenDirectoryAtBothLimits();
  const over = givenDirectoryAtBothLimits();
  over.control.validateName = 64;
  over.pages[0].collaboration++;

  const atLimit = whenAssessingAllocations(exact);
  const aboveLimit = whenAssessingAllocations(over);

  thenOnlyTheNamedPathsExceeded(atLimit, []);
  thenOnlyTheNamedPathsExceeded(aboveLimit, ["validateName", "collaboration"]);
});

function givenInvisibleBoxing() {
  const readings = givenDirectoryAtBothLimits();
  readings.control.boxAndUnbox = 0;
  return readings;
}

function whenCheckingAnUnreliableControl(readings) {
  try {
    return { report: assessAllocations(readings) };
  } catch (error) {
    return { error };
  }
}

function thenTheProbeCannotCertifyTheResult(attempt) {
  assert.equal(attempt.report, undefined);
  assert.match(attempt.error.message, /boxing controls/);
}

test("An undetected known allocation invalidates the probe even when measured paths appear cheap", () => {
  const readings = givenInvisibleBoxing();

  const check = whenCheckingAnUnreliableControl(readings);

  thenTheProbeCannotCertifyTheResult(check);
});

test("P99 uses nearest rank, not the maximum of a hundred requests", () => {
  const batch = Array.from({ length: 100 }, (_, index) => ({ ms: 100 - index, requests: 1, bytes: 12 }));
  const result = whenReporting(batch);
  assert.equal(result.p99Ms, 99);
  assert.equal(result.maxMs, 100);
});

test("Process samples count user and system ticks, never child time", async () => {
  const { linuxSnapshot } = await import("./process.mjs");
  const status = "Name:\tExample\nVmHWM:\t 30 kB\nVmRSS:\t 20 kB\n";
  const stat = "3361 (api (beta) 2) S 4 5 6 7 8 9 10 11 12 13 14 15 16 17";
  assert.deepEqual(linuxSnapshot(status, stat, 100), {
    rssBytes: 20 * 1024, peakBytes: 30 * 1024, cpuMs: 290,
  });
  assert.throws(() => linuxSnapshot(status, stat, 0));
  assert.throws(() => linuxSnapshot("", stat, 100));
  assert.throws(() => linuxSnapshot(status, "truncated", 100));
});
