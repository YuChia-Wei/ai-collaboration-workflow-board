import assert from "node:assert/strict";
import { population } from "./fixture.mjs";
import { summarize, summarizeMemory } from "./measurements.mjs";
import { readServices } from "./managed.mjs";

export const profile = { id: "board-local-v2", ...population, warmups: 5, samples: 50, timeoutMs: 5000 };

export function client(url, counters, headers) {
  return async (path, method = "GET", input, { allowConflict = false } = {}) => {
    const response = await fetch(url + path, {
      method, redirect: "error", signal: AbortSignal.timeout(profile.timeoutMs),
      headers: input ? { ...headers, "Content-Type": "application/json" } : headers,
      body: input && JSON.stringify(input),
    });
    const bytes = await response.arrayBuffer();
    if (counters) {
      counters.requests++;
      counters.bytes += bytes.byteLength;
    }
    assert.ok(response.status === 200 || (allowConflict && response.status === 409),
      method + " " + path + " returned " + response.status);
    const result = JSON.parse(Buffer.from(bytes).toString("utf8"));
    if (allowConflict) assert.equal(result.accepted, response.status === 200);
    return result;
  };
}

export async function measure(url, scenario, { monitors, observe, headers, raw = false } = {}) {
  assert.ok(!(monitors && observe), "Select one memory observer");
  const inspect = monitors ? command => readServices(monitors, command) : observe;
  const { run, check, after, budget, maxBytes, allocationKiB, requests = 1 } = scenario;
  const samples = [];
  let start, before;
  for (let index = 0; index < profile.warmups + profile.samples; index++) {
    const sample = { requests: 0, bytes: 0 };
    const send = client(url, sample, headers);
    const measured = index >= profile.warmups;
    if (inspect && index === profile.warmups) before = await inspect("H");
    if (inspect && measured) await inspect("B");
    const sentAt = performance.now();
    if (index === profile.warmups) start = sentAt;
    const result = await run(send, index);
    sample.ms = performance.now() - sentAt;
    // In particular, the three reads that check a rename race must stay outside both windows.
    const memory = inspect && measured ? await inspect("E") : null;
    assert.equal(sample.requests, requests, "Unexpected HTTP request count");
    await check(result, index);
    if (measured) samples.push(observe ? { requests: sample.requests, memory } : memory ?? sample);
  }
  const duration = performance.now() - start;
  const heap = inspect && await inspect("H");
  await after?.();
  if (observe) return { samples, before, after: heap };
  if (monitors) return summarizeMemory({ samples, before, after: heap }, allocationKiB * 1024);
  const report = summarize(samples, { budget, duration, maxBytes });
  if (raw) report.samplesMs = samples.map(sample => sample.ms);
  return report;
}

// Fresh read-only population, with no growing workflow or receipt history between checkpoints.
export async function repeatReads(url, scenarios, sample, headers) {
  const reads = ["home", "search", "delivery", "record"];
  const counters = { requests: 0, bytes: 0 };
  const read = client(url, counters, headers);
  async function visit() {
    for (const name of reads) {
      const { run, check, requests = 1 } = scenarios[name];
      const before = counters.requests;
      const result = await run(read);
      assert.equal(counters.requests - before, requests);
      await check(result);
    }
  }
  for (let i = 0; i < profile.warmups; i++) await visit();
  counters.requests = counters.bytes = 0;
  const baseline = await sample();
  const checkpoints = [];
  for (let batch = 1; batch <= 10; batch++) {
    for (let i = 0; i < profile.samples; i++) await visit();
    checkpoints.push({ operations: batch * profile.samples * reads.length, ...counters, services: await sample() });
  }
  assert.equal(counters.requests, 14000);
  return { baseline, checkpoints };
}
