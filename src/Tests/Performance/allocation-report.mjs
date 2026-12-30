// Keep the raw readings for every HTTP operation. A batch and a rename
// race are each one allocation window, even with multiple HTTP responses.
import assert from "node:assert/strict";
import { assessAllocations } from "./measurements.mjs";

const rustFields = ["allocatedBytes", "allocations", "reallocations", "deallocations", "freedBytes",
  "sqlitePeakBytes", "sqlitePeakBlocks", "sqliteEndBytes", "sqliteEndBlocks"];
const managedFields = ["allocatedBytes", "gen0", "gen1", "gen2", "pauseTicks"];
const counts = { home: 13, search: 13, delivery: 1, record: 1, link: 1, replay: 1, renameRace: 2 };
const isRust = (key, service) => service === "api" && key === "api";
const natural = n => Number.isSafeInteger(n) && n >= 0;
const positive = n => natural(n) && n > 0;
const sum = array => array.reduce((total, value) => total + value, 0);

function heap(point, rust) {
  assert.ok(positive(point.liveBytes), "Missing live memory");
  if (rust) {
    assert.equal(point.instrument, "stats_alloc::System");
    assert.equal(point.configuration, "Release");
    assert.ok(positive(point.liveBlocks));
    assert.ok(natural(point.sqliteBytes) && natural(point.sqliteBlocks));
    assert.ok(point.workingSetBytes === null || positive(point.workingSetBytes));
    assert.equal(point.serverGC, undefined);
    const c = point.controls;
    assert.equal(c.emptyRounds, 10000);
    assert.equal(c.emptyBytes, 0);
    assert.ok(positive(c.emptyIntervalNs) && positive(c.sqlitePeakBytes));
    assert.deepEqual([c.allocationBytes, c.grownBytes, c.releasedBytes], [8192, 16384, 16384]);
  } else {
    assert.ok(positive(point.workingSetBytes) && point.runtime && typeof point.serverGC === "boolean");
    assert.equal(point.instrument, undefined);
  }
}

function windowReading(values, rust, empty) {
  for (const name of rust ? rustFields : managedFields) assert.ok(natural(values[name]), name);
  if (!rust) {
    assert.equal(values.sqlitePeakBytes, undefined);
    return;
  }
  assert.equal(values.gen0, undefined);
  for (const key of ["Bytes", "Blocks"]) {
    const peak = values["sqlitePeak" + key];
    assert.ok((empty || peak > 0) && peak >= values["sqliteEnd" + key], key);
  }
}

// Columnar samples preserve the association by index without repeating
// every counter name for every response in the original file.
export function columns({ before, samples, after }, services) {
  const result = { requests: samples.map(row => row.requests) };
  for (const [name, { initial }] of Object.entries(services)) {
    const rust = initial.instrument === "stats_alloc::System";
    const fields = rust ? rustFields : managedFields;
    for (const row of samples) windowReading(row.memory[name], rust, false);
    result[name] = {
      before: before[name], after: after[name],
      ...Object.fromEntries(fields.map(key => [key, samples.map(row => row.memory[name][key])])),
    };
  }
  return result;
}

function sameMeter(point, initial, rust) {
  heap(point, rust);
  if (rust) assert.deepEqual(point.controls, initial.controls);
  else {
    assert.equal(point.runtime, initial.runtime);
    assert.equal(point.serverGC, initial.serverGC);
  }
}

export function verifyReadCounts({ checkpoints }) {
  assert.equal(checkpoints.length, 10);
  let bytes = 0;
  for (const [i, point] of checkpoints.entries()) {
    assert.equal(point.operations, 200 * (i + 1));
    assert.equal(point.requests, 1400 * (i + 1));
    assert.ok(positive(point.bytes) && point.bytes > bytes);
    bytes = point.bytes;
  }
}

function readPoints({ baseline, checkpoints }) {
  return [baseline, ...checkpoints.map(c => c.services)];
}

function verifyRetention({ key, retention, services }, names) {
  verifyReadCounts(retention);
  assert.deepEqual(Object.keys(retention.services).sort(), names);
  for (const point of readPoints(retention)) assert.deepEqual(Object.keys(point).sort(), names);
  for (const name of names) {
    const rust = isRust(key, name);
    // This process calibrates itself. The elapsed control time can change
    // between runs, but the calibration cannot change within one run.
    const { initial, empty } = retention.services[name];
    heap(initial, rust);
    windowReading(empty, rust, true);
    if (!rust) sameMeter(initial, services[name].initial, false);
    const samples = readPoints(retention).map(point => point[name]);
    for (const reading of [initial, ...samples]) {
      sameMeter(reading, initial, rust);
      if (!rust) continue;
      const { platform, fileDescriptors, handles, processPeakBytes, workingSetBytes } = reading;
      assert.equal(platform, initial.platform);
      assert.ok(typeof platform === "string" && platform.length);
      if (["linux", "macos", "windows"].includes(platform)) assert.ok(positive(workingSetBytes));
      assert.ok(positive(processPeakBytes) || (platform !== "linux" && processPeakBytes === null));
      assert.ok(platform === "linux" ? positive(fileDescriptors) : fileDescriptors === null);
      assert.ok(handles === null || (platform === "windows" && positive(handles)));
    }
  }
}

function retainedMemory(runs, service, rust, summarize) {
  const samples = runs.map(run => readPoints(run.retention).map(point => point[service]));
  const fields = ["liveBytes", "workingSetBytes"];
  if (rust) fields.push("sqliteBytes", "sqliteBlocks", "liveBlocks", "fileDescriptors", "processPeakBytes", "handles");
  return samples[0].map((_, i) => {
    const current = samples.map(steps => steps[i]);
    const point = { operations: i * 200, requests: i * 1400 };
    for (const name of fields) {
      point[name] = current.every(row => natural(row[name])) ? summarize(current, row => row[name]) : null;
    }
    return point;
  });
}

export function verifyHttpMemory(run, gateway) {
  const services = gateway ? ["api", "gateway"] : ["api"];
  assert.deepEqual(Object.keys(run.services).sort(), services);
  assert.deepEqual(Object.keys(run.operations).sort(), Object.keys(counts).sort());
  let responses = 0;
  for (const [name, requests] of Object.entries(counts)) {
    const op = run.operations[name];
    assert.deepEqual(Object.keys(op).sort(), [...services, "requests"]);
    assert.equal(op.requests.length, 50);
    assert.ok(op.requests.every(n => n === requests), name);
    responses += sum(op.requests);
    for (const service of services) {
      const rust = isRust(run.key, service);
      const { initial, empty } = run.services[service];
      heap(initial, rust);
      windowReading(empty, rust, true);
      const result = op[service];
      for (const point of [result.before, result.after]) {
        sameMeter(point, initial, rust);
      }
      const fields = rust ? rustFields : managedFields;
      assert.deepEqual(Object.keys(result).sort(), ["before", "after", ...fields].sort());
      for (const field of fields) assert.equal(result[field].length, 50);
      for (let i = 0; i < 50; i++) {
        const row = Object.fromEntries(fields.map(field => [field, result[field][i]]));
        windowReading(row, rust, false);
      }
      assert.ok(positive(sum(result.allocatedBytes)), name);
    }
  }
  assert.equal(responses, 1600);
  if (run.retention) verifyRetention(run, services);
}

export function httpMemory(runs, summarize) {
  const result = {};
  for (const service of Object.keys(runs[0].services)) {
    const rust = isRust(runs[0].key, service);
    const initial = runs[0].services[service].initial;
    const info = rust ? { instrument: initial.instrument } :
      { instrument: "GC.GetTotalAllocatedBytes(true)", runtime: initial.runtime, serverGC: initial.serverGC };
    for (const r of runs) {
      const settings = r.services[service].initial;
      assert.equal(initial.runtime, settings.runtime);
      assert.equal(initial.serverGC, settings.serverGC);
    }
    const measurements = {};
    for (const name of Object.keys(counts)) {
      const samples = runs.map(run => run.operations[name][service]);
      const op = {
        bytesPerOperation: summarize(samples, s => sum(s.allocatedBytes) / 50),
        liveBeforeBytes: summarize(samples, s => s.before.liveBytes),
        liveAfterBytes: summarize(samples, s => s.after.liveBytes),
      };
      if (rust) {
        for (const key of ["allocations", "reallocations", "deallocations", "freedBytes"]) {
          op[key + "PerOperation"] = summarize(samples, s => sum(s[key]) / 50);
        }
        for (const key of ["sqlitePeakBytes", "sqlitePeakBlocks"]) {
          op[key] = Math.max(...samples.map(s => Math.max(...s[key])));
        }
      } else {
        op.collections = [0, 1, 2].map(n => summarize(samples, s => sum(s["gen" + n])));
        op.pauseMs = summarize(samples, s => sum(s.pauseTicks) / 10000);
      }
      measurements[name] = op;
    }
    result[service] = { ...info, emptyBytes: summarize(runs, r => r.services[service].empty.allocatedBytes), measurements };
    if (runs[0].retention) result[service].retention = retainedMemory(runs, service, rust, summarize);
  }
  return result;
}

function verifySample(sample, median, operations, reads) {
  assert.equal(sample.iterations, operations);
  for (const name of ["bytes", "allocations", "sqlitePeakBytes"]) {
    assert.equal(sample[name].length, 7);
    assert.ok(sample[name].every(natural));
  }
  assert.equal(sample.bytes.toSorted((a, b) => a - b)[3] / operations, median);
  if (reads) {
    assert.ok(sample.sqlitePeakBytes.every(positive));
    assert.ok(sample.bytes.every(positive) && sample.allocations.every(positive));
  }
}

export function verifyDirectory({ key, report, products, receipts }) {
  assert.equal(products, 100);
  assert.equal(receipts, products);
  const { rounds, pages, control, samples } = report;
  assert.equal(rounds, 7);
  assert.deepEqual(pages.map(p => p.size), [1, 12, 100]);
  for (const page of pages) {
    for (const name of ["registry", "collaboration"]) assert.ok(Number.isFinite(page[name]) && page[name] > 0);
  }
  const assessment = assessAllocations(report);
  if (key === "reference") {
    assert.equal(report.tieredCompilation, false);
    assert.ok(report.il.length && report.il.every(entry => entry.assembly && positive(entry.methods)));
    assert.equal(samples, undefined);
  } else {
    assert.equal(key, "core");
    assert.equal(report.configuration, "Release");
    assert.equal(report.instrument, "stats_alloc::System");
    assert.deepEqual(samples.pages.map(p => p.size), [1, 12, 100]);
    for (const name of ["boxAndUnbox", "unbox", "validateName"]) {
      verifySample(samples[name], control[name], 10000, false);
    }
    assert.ok(samples.boxAndUnbox.bytes.every(n => n === 40000));
    assert.ok(samples.boxAndUnbox.allocations.every(n => n === 10000));
    assert.ok(samples.unbox.bytes.every(n => n === 0) && samples.unbox.allocations.every(n => n === 0));
    for (const [i, page] of pages.entries()) {
      for (const name of ["registry", "collaboration"]) verifySample(samples.pages[i][name], page[name], 200, true);
    }
  }
  return assessment;
}

export function directoryMemory(runs, summarize) {
  const control = {};
  for (const name of ["boxAndUnbox", "unbox", "validateName"]) {
    control[name] = summarize(runs, r => r.report.control[name]);
  }
  const pages = [1, 12, 100].map((size, i) => ({
    size, registry: summarize(runs, r => r.report.pages[i].registry),
    collaboration: summarize(runs, r => r.report.pages[i].collaboration),
  }));
  const overBudget = runs.flatMap(run => {
    const { exceeded } = assessAllocations(run.report);
    return exceeded.length ? [{ round: run.round, exceeded }] : [];
  });
  const instrument = runs[0].key === "core" ? "stats_alloc::System" : "GC.GetAllocatedBytesForCurrentThread";
  return { instrument, control, pages, overBudget };
}
