import assert from "node:assert/strict";

export function latency(milliseconds) {
  assert.ok(milliseconds.length && milliseconds.every(ms => Number.isFinite(ms) && ms >= 0), "Invalid sample duration");
  const times = milliseconds.toSorted((a, b) => a - b);
  const percentile = rank => times[Math.ceil(times.length * rank / 100) - 1];
  return { p50Ms: percentile(50), p95Ms: percentile(95), p99Ms: percentile(99), maxMs: times.at(-1) };
}

export function summarize(samples, { budget, duration, maxBytes }) {
  assert.ok(Number.isFinite(budget) && budget > 0, "Invalid latency budget");
  assert.ok(Number.isFinite(duration) && duration > 0, "Invalid run duration");
  if (maxBytes !== undefined) assert.ok(Number.isSafeInteger(maxBytes) && maxBytes > 0, "Invalid response budget");
  assert.ok(samples.length, "No completed samples");
  for (const { requests, bytes } of samples) {
    assert.ok(Number.isSafeInteger(requests) && requests > 0, "Invalid sample request count");
    assert.ok(Number.isSafeInteger(bytes) && bytes >= 0, "Invalid sample response size");
  }

  const times = latency(samples.map(sample => sample.ms));
  const requests = samples.reduce((total, sample) => total + sample.requests, 0);
  const maxResponseBytes = Math.max(...samples.map(sample => sample.bytes));
  return {
    samples: samples.length,
    requests,
    ...times,
    maxResponseBytes,
    operationsPerSecond: 1000 * samples.length / duration,
    requestsPerSecond: 1000 * requests / duration,
    budgetMs: budget,
    budgetBytes: maxBytes ?? null,
    withinBudget: times.p95Ms <= budget && (maxBytes === undefined || maxResponseBytes <= maxBytes),
  };
}

export function outcome(results, enforce) {
  const exceeded = Object.keys(results).filter(name => !results[name].withinBudget);
  return { exceeded, exitCode: enforce && exceeded.length > 0 ? 1 : 0 };
}

function counter(value, name) {
  assert.ok(Number.isSafeInteger(value) && value >= 0, "Invalid memory counter: " + name);
  return value;
}

function serviceMemory({ samples, before, after }, service) {
  const total = key => counter(samples.reduce((sum, sample) =>
    sum + counter(sample[service]?.[key], service + "." + key), 0), key);
  const heap = (snapshot, key) => counter(snapshot?.[service]?.[key], service + "." + key);
  const liveBeforeBytes = heap(before, "liveBytes");
  const liveAfterBytes = heap(after, "liveBytes");
  const allocatedBytes = total("allocatedBytes");
  return {
    allocatedBytes, bytesPerOperation: allocatedBytes / samples.length,
    collections: ["gen0", "gen1", "gen2"].map(total),
    pauseMs: total("pauseTicks") / 10000,
    liveBeforeBytes, liveAfterBytes, liveGrowthBytes: liveAfterBytes - liveBeforeBytes,
    workingSetBeforeBytes: heap(before, "workingSetBytes"),
    workingSetAfterBytes: heap(after, "workingSetBytes"),
  };
}

export function summarizeMemory(visits, budgetBytesPerOperation) {
  assert.ok(visits.samples.length, "No memory samples");
  assert.ok(Number.isSafeInteger(budgetBytesPerOperation) && budgetBytesPerOperation > 0, "Invalid memory budget");
  const api = serviceMemory(visits, "api");
  const gateway = serviceMemory(visits, "gateway");
  const bytesPerOperation = counter(api.allocatedBytes + gateway.allocatedBytes, "combined") / visits.samples.length;
  return {
    samples: visits.samples.length, api, gateway, bytesPerOperation, budgetBytesPerOperation,
    withinBudget: bytesPerOperation <= budgetBytesPerOperation,
  };
}

export function assessAllocations({ control, pages }) {
  assert.ok(control.boxAndUnbox > 0 && control.unbox === 0, "Invalid boxing controls");
  const full = pages.find(page => page.size === 100);
  assert.ok(full, "Missing full directory");
  const observed = { validateName: control.validateName, registry: full.registry, collaboration: full.collaboration };
  const budgetBytesPerOperation = { validateName: 0, registry: 28 * 1024, collaboration: 176 * 1024 };
  const exceeded = Object.keys(observed).filter(key => {
    assert.ok(Number.isFinite(observed[key]) && observed[key] >= 0, "Invalid allocation measurement");
    return observed[key] > budgetBytesPerOperation[key];
  });
  return { budgetBytesPerOperation, exceeded, withinBudget: exceeded.length === 0 };
}
