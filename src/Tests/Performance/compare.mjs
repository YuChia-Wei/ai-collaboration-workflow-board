// Same HTTP fixtures, decisions and timing boundary for two standalone Release executables.
// Print one JSON document only after both sides finish all requested checks.
import assert from "node:assert/strict";
import { randomBytes, randomUUID } from "node:crypto";
import { mkdir, mkdtemp, realpath, rm, stat } from "node:fs/promises";
import { availableParallelism, cpus, release, tmpdir } from "node:os";
import { basename, join, resolve } from "node:path";
import { parseArgs } from "node:util";
import { launchApi, startBoard } from "../../Tooling/Local/run.mjs";
import { products, seed } from "./fixture.mjs";
import { client, measure, profile } from "./http.mjs";
import { latency, outcome } from "./measurements.mjs";
import { snapshot } from "./process.mjs";
import { workloads } from "./workloads.mjs";

const { values } = parseArgs({ options: {
  api: { type: "string", multiple: true }, reference: { type: "string", multiple: true },
  rounds: { type: "string", default: "1" }, scratch: { type: "string", default: tmpdir() },
  browser: { type: "boolean" }, gateway: { type: "boolean" }, retention: { type: "boolean" }, large: { type: "boolean" },
} });
assert.ok(!(values.browser && (values.large || values.retention)), "Browser interactions use a separate workload");
const rounds = Number(values.rounds);
assert.ok(Number.isSafeInteger(rounds) && rounds > 0, "Supply a positive number of rounds");
assert.equal(process.env.npm_config_api, undefined, "Run the Node entry point directly");
// Resolve the system tick rate outside the first application's startup window.
snapshot({});
const targets = [];
for (const key of values.reference ? ["reference", "api"] : ["api"]) {
  const paths = values[key];
  assert.ok(paths?.length === 1 && paths[0].trim(), "Supply exactly one --" + key + " executable");
  const executable = await realpath(paths[0]);
  assert.ok((await stat(executable)).isFile() && !targets.some(t => t.executable === executable),
    "Use distinct standalone executables");
  targets.push({ key, executable });
}
for (const key of Object.keys(process.env)) if (/^Board__/i.test(key)) delete process.env[key];
process.env.Board__Access = "Planner";
process.env.Board__ContainerNetwork = "false";
process.env.Logging__LogLevel__Default = "Warning";

async function usingServer(apiExecutable, database, action) {
  const shutdown = new AbortController();
  const abort = () => shutdown.abort();
  process.once("SIGINT", abort);
  process.once("SIGTERM", abort);
  const startup = setTimeout(abort, 30000);
  let stop;
  try {
    const key = randomBytes(32).toString("hex");
    let url, pids, headers;
    const start = performance.now();
    if (values.gateway || values.browser) {
      const board = await startBoard({ port: 0, apiExecutable, database, shutdown, configuration: "Release" });
      ({ url, pids, stop } = board);
    } else {
      const api = launchApi({ apiExecutable, database, signal: shutdown.signal,
        env: { Board__GatewayKey: key, "Logging__LogLevel__Microsoft.Hosting.Lifetime": "Information" } });
      stop = async () => { shutdown.abort(); await Promise.allSettled([api.exited]); };
      url = await api.address;
      pids = { api: api.pid };
      headers = { "X-Board-Gateway-Key": key };
    }
    const readyMs = performance.now() - start;
    clearTimeout(startup);
    return await action({ url, headers, readyMs, start, send: client(url, undefined, headers),
      sample: () => snapshot(pids) });
  } finally {
    clearTimeout(startup);
    await stop?.();
    process.off("SIGINT", abort);
    process.off("SIGTERM", abort);
  }
}

async function timing({ url, headers, send, sample, start, readyMs }) {
  const idle = sample();
  const empty = await send(products);
  const firstListMs = performance.now() - start;
  assert.deepEqual(empty, { items: [], nextCursor: null });
  const directory = await seed(send);
  const scenarios = workloads(directory, send);
  const results = {};
  const before = sample();
  const began = performance.now();
  for (const [name, scenario] of Object.entries(scenarios)) {
    results[name] = await measure(url, scenario, { headers, raw: true });
  }
  const durationMs = performance.now() - began;
  const after = sample();
  const total = field => Object.values(results).reduce((n, entry) => n + entry[field], 0);
  assert.equal(total("samples"), 350);
  assert.equal(total("requests"), 1600);
  const { exceeded } = outcome(results, false);
  async function reopen({ start, readyMs, send, sample }) {
    const index = profile.warmups + profile.samples - 1;
    const replay = await scenarios.replay.run(send, index);
    const firstReplayMs = performance.now() - start;
    scenarios.replay.check(replay, index);
    assert.equal((await send(directory[1].path)).revision, index + 2);
    return { readyMs, firstReplayMs, after: sample() };
  }
  return { readyMs, firstListMs, idle, before, after, durationMs, results, exceeded, reopen };
}

// Fresh read-only population, with no growing workflow or receipt history between checkpoints.
async function retention({ url, headers, send, sample }) {
  const scenarios = workloads(await seed(send), send);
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
  const baseline = sample();
  const checkpoints = [];
  for (let batch = 1; batch <= 10; batch++) {
    for (let i = 0; i < profile.samples; i++) await visit();
    checkpoints.push({ operations: batch * profile.samples * reads.length, ...counters, services: sample() });
  }
  assert.equal(counters.requests, 14000);
  return { baseline, checkpoints };
}

async function largeBacklog({ url, headers, send, sample }) {
  const count = 1000;
  const path = products + "/" + randomUUID();
  const created = await send(path, "PUT", { expectedRevision: 0, name: "千張卡片", operationId: randomUUID() });
  assert.equal(created.revision, 1);
  const writes = [], reads = [], cards = new Map();
  for (let i = 0; i < count; i++) {
    const data = { itemId: randomUUID(), kind: "Epic", title: "預約 " + i };
    const request = { expectedRevision: i, type: "create", data };
    const route = path + "/backlog/operations/" + randomUUID();
    const start = performance.now();
    const receipt = await send(route, "PUT", request);
    writes.push(performance.now() - start);
    assert.ok(receipt.accepted && receipt.revision === i + 1);
    cards.set(data.itemId, data.title);
  }
  const counters = { requests: 0, bytes: 0 };
  const read = client(url, counters, headers);
  for (let i = 0; i < profile.warmups + profile.samples; i++) {
    const start = performance.now();
    const result = await read(path + "/backlog");
    if (i >= profile.warmups) reads.push(performance.now() - start);
    assert.equal(result.revision, count);
    assert.equal(result.items.length, count);
    assert.deepEqual(new Map(result.items.map(card => [card.id, card.title])), cards);
  }
  assert.equal(counters.requests, profile.warmups + profile.samples);
  return { count, writeMs: latency(writes), first100: latency(writes.slice(0, 100)),
    last100: latency(writes.slice(-100)), readMs: latency(reads), readSamplesMs: reads,
    meanBytes: counters.bytes / counters.requests, after: sample() };
}

async function run(folder, { key, executable }, round) {
  const base = join(folder, round + "-" + key);
  const database = base + ".sqlite";
  if (values.browser) {
    const { measureBrowser } = await import("./browser.mjs");
    const browser = await usingServer(executable, database, measureBrowser);
    return { round, key, executable: basename(executable), browser };
  }
  const { reopen, ...timed } = await usingServer(executable, database, timing);
  const recovered = await usingServer(executable, database, reopen);
  const report = { round, key, executable: basename(executable), timed, recovered };
  if (values.retention) report.retention = await usingServer(executable, base + "-reads.sqlite", retention);
  if (values.large) report.large = await usingServer(executable, base + "-large.sqlite", largeBacklog);
  return report;
}

const scratch = resolve(values.scratch);
await mkdir(scratch, { recursive: true });
const folder = await mkdtemp(join(scratch, "board-compare-"));
const report = { mode: values.browser ? "browser" : values.gateway ? "gateway-http" : "direct-http",
  profile: values.browser ? { ...profile, id: "board-browser-v1" } : profile,
  series: "board-paired-v1",
  runtime: { node: process.version, platform: process.platform, os: release(), arch: process.arch,
    cpu: cpus()[0]?.model, parallelism: availableParallelism() }, runs: [] };
try {
  for (let round = 1; round <= rounds; round++) {
    for (const target of round % 2 ? targets : targets.toReversed()) {
      console.error(`Round ${round}/${rounds} ${report.mode} ${target.key}`);
      report.runs.push(await run(folder, target, round));
    }
  }
} finally {
  await rm(folder, { recursive: true, force: true, maxRetries: 3 });
}
console.log(JSON.stringify(report));
