// Keep the raw readings for every HTTP operation. A batch and a rename
// race are each one allocation window, even with multiple HTTP responses.
import assert from "node:assert/strict";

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
        heap(point, rust);
        if (rust) assert.deepEqual(point.controls, initial.controls);
        else {
          assert.equal(point.runtime, initial.runtime);
          assert.equal(point.serverGC, initial.serverGC);
        }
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
  }
  return result;
}
