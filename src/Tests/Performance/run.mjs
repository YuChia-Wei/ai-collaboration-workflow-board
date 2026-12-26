import assert from "node:assert/strict";
import { mkdir, mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { parseArgs } from "node:util";
import { startBoard } from "../../Tooling/Local/run.mjs";
import { population, seed } from "./fixture.mjs";
import { outcome, summarize, summarizeMemory } from "./measurements.mjs";
import { allocationChecks, probe, readServices } from "./managed.mjs";
import { workloads } from "./workloads.mjs";

const { values: { enforce, retention } } = parseArgs({ options: {
  enforce: { type: "boolean", default: false },
  retention: { type: "boolean", default: false },
} });
const profile = { id: "board-local-v2", ...population, warmups: 5, samples: 50, timeoutMs: 5000 };

function client(url, counters) {
  return async (path, method = "GET", input, { allowConflict = false } = {}) => {
    const response = await fetch(url + path, {
      method, redirect: "error", signal: AbortSignal.timeout(profile.timeoutMs),
      headers: input && { "Content-Type": "application/json" },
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

async function measure(url, scenario, monitors) {
  const { run, check, after, budget, maxBytes, allocationKiB, requests = 1 } = scenario;
  const samples = [];
  let start, before;
  for (let index = 0; index < profile.warmups + profile.samples; index++) {
    const sample = { requests: 0, bytes: 0 };
    const send = client(url, sample);
    const measured = index >= profile.warmups;
    if (monitors && index === profile.warmups) before = await readServices(monitors, "H");
    if (monitors && measured) await readServices(monitors, "B");
    const sentAt = performance.now();
    if (index === profile.warmups) start = sentAt;
    const result = await run(send, index);
    sample.ms = performance.now() - sentAt;
    // In particular, the three reads that check a rename race must stay outside both windows.
    const memory = monitors && measured ? await readServices(monitors, "E") : null;
    assert.equal(sample.requests, requests, "Unexpected HTTP request count");
    await check(result, index);
    if (measured) samples.push(memory ?? sample);
  }
  const duration = performance.now() - start;
  const heap = monitors && await readServices(monitors, "H");
  await after?.();
  if (monitors) return summarizeMemory({ samples, before, after: heap }, allocationKiB * 1024);
  return summarize(samples, { budget, duration, maxBytes });
}

async function observeRetention(board, scenarios) {
  // Use a separate, fixed data set. Writes really do add receipts and workflows.
  const reads = ["home", "search", "delivery", "record"];
  async function visit() {
    for (const name of reads) {
      const { run, check, requests = 1 } = scenarios[name];
      const counters = { requests: 0, bytes: 0 };
      const result = await run(client(board.url, counters));
      assert.equal(counters.requests, requests);
      await check(result);
    }
  }

  for (let i = 0; i < profile.warmups; i++) await visit();
  const baseline = await readServices(board.monitors, "H");
  const checkpoints = [];
  const start = performance.now();
  for (let batch = 1; batch <= 10; batch++) {
    for (let i = 0; i < profile.samples; i++) await visit();
    const { api, gateway } = await readServices(board.monitors, "H");
    checkpoints.push({ operations: batch * profile.samples * reads.length, elapsedMs: performance.now() - start, api, gateway });
  }
  return { reads, baseline, checkpoints };
}

async function pass(folder, kind) {
  const instrument = kind !== "timing";
  const shutdown = new AbortController();
  const stop = () => shutdown.abort();
  process.once("SIGINT", stop);
  process.once("SIGTERM", stop);
  const startup = setTimeout(stop, 30000);
  let board;
  let stage = "startup";
  try {
    board = await startBoard({
      port: 0, database: join(folder, kind + ".sqlite"), shutdown, configuration: "Release",
      probe: instrument ? probe : undefined,
    });
    clearTimeout(startup);
    stage = "seed";
    const send = client(board.url);
    const directory = await seed(send);
    const results = {};
    const monitors = instrument ? board.monitors : null;
    let services;
    if (monitors) {
      // Warm the control channel outside any workload. Keep the empty window as a noise indicator.
      const info = await readServices(monitors, "H");
      await readServices(monitors, "B");
      const empty = await readServices(monitors, "E");
      services = Object.fromEntries(["api", "gateway"].map(key => [key, {
        runtime: info[key].runtime, serverGC: info[key].serverGC, idleBytes: empty[key].allocatedBytes,
      }]));
    }
    const scenarios = workloads(directory, send);
    if (kind === "retention") {
      stage = "repeated reads";
      return await observeRetention(board, scenarios);
    }
    for (const [name, scenario] of Object.entries(scenarios)) {
      stage = name;
      results[name] = await measure(board.url, scenario, monitors);
    }
    return { results, services };
  } catch (error) {
    throw new Error("Benchmark did not complete during " + kind + "/" + stage, { cause: error });
  } finally {
    clearTimeout(startup);
    await board?.stop();
    process.off("SIGINT", stop);
    process.off("SIGTERM", stop);
  }
}

async function benchmark() {
  for (const key of Object.keys(process.env)) {
    if (/^Board__/i.test(key)) delete process.env[key];
  }
  const scratch = process.env.BOARD_TEST_SCRATCH || process.env.BOARD_BROWSER_SCRATCH || tmpdir();
  await mkdir(scratch, { recursive: true });
  const folder = await mkdtemp(join(scratch, "board-performance-"));
  try {
    const { results } = await pass(folder, "timing");
    const { results: memory, services } = await pass(folder, "memory");
    const allocations = await allocationChecks(folder);
    const retained = retention ? await pass(folder, "retention") : undefined;
    for (const [name, result] of Object.entries(results)) {
      result.memory = memory[name];
      assert.equal(result.samples, result.memory.samples);
      result.withinBudget = result.withinBudget && result.memory.withinBudget;
    }
    const { exceeded, exitCode } = outcome({ ...results, allocations }, enforce);
    return {
      profile, runtime: { node: process.version, platform: process.platform, arch: process.arch, build: "Release", services },
      mode: enforce ? "enforce" : "report", results, allocations, retention: retained, exceeded, exitCode,
    };
  } finally {
    await rm(folder, { recursive: true, force: true, maxRetries: 3 });
  }
}

const report = await benchmark();
console.log(JSON.stringify(report, null, 2));
process.exitCode = report.exitCode;
