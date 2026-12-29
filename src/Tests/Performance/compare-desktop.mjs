// Run a single mode in alternating order. The .NET and Rust processes create their own
// isolated subdirectories. Only the verifier opens their databases and always read-only.
import assert from "node:assert/strict";
import { execFile } from "node:child_process";
import { mkdir, mkdtemp, readdir, realpath, rm, stat } from "node:fs/promises";
import { availableParallelism, cpus, release, tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { parseArgs, promisify } from "node:util";
import { latency } from "./measurements.mjs";

const { values } = parseArgs({ options: {
  desktop: { type: "string" }, reference: { type: "string" },
  rounds: { type: "string", default: "1" }, scratch: { type: "string", default: tmpdir() },
  window: { type: "boolean" },
} });
const mode = values.window ? "window" : "workspace";
const rounds = Number(values.rounds);
assert.ok(Number.isSafeInteger(rounds) && rounds > 0);
assert.ok(values.desktop?.trim() && values.reference?.trim(), "Supply --desktop and --reference performance executables");
const runners = [
  ["reference", await realpath(values.reference)],
  ["desktop", await realpath(values.desktop)],
];
assert.notEqual(runners[0][1], runners[1][1]);

function verify(report) {
  assert.equal(report.version, "board-desktop-v1");
  assert.equal(report.configuration, "Release");
  assert.equal(report.mode, mode);
  assert.deepEqual(report.dataset, { products: 12, itemsPerProduct: 8 });
  assert.equal(report.warmup, 5);
  assert.equal(report.samples, 50);
  const result = report.result;
  const section = values.window ? result.interaction : result.latency;
  const operations = values.window ? ["selectProduct", "filterItems"] : ["directory", "read", "edit", "replay", "renamePair"];
  if (!values.window) assert.equal(result.retention.length, 11);
  const startup = values.window ? result.startupMs : section.openMs;
  assert.ok(Number.isFinite(startup) && startup > 0);
  for (const operation of operations) {
    const sample = section[operation];
    assert.equal(sample.samplesMs.length, 50);
    const computed = latency(sample.samplesMs);
    for (const key of ["p50Ms", "p95Ms", "maxMs"]) assert.equal(sample[key], computed[key]);
    assert.ok(sample.maxMs <= 5000);
  }
}

async function inspect(directory, rust, written) {
  const path = join(directory, rust ? "desktop-rust.sqlite" : "workflow-board.sqlite");
  const db = new DatabaseSync(path, { readOnly: true });
  try {
    assert.equal(db.prepare("PRAGMA quick_check").get().quick_check, "ok");
    const count = table => db.prepare("SELECT count(*) AS n FROM " + table).get().n;
    const observed = { products: count("products"), backlog: count(rust ? "planning_operations" : "backlog_operations"),
      registry: count("registry_operations"), pending: rust ? count("desktop_intents") : (await readdir(join(directory, "pending"))).length };
    assert.deepEqual(observed, { products: 12, backlog: written ? 151 : 96, registry: written ? 122 : 12, pending: 0 });
    return { ...observed, bytes: (await stat(path)).size };
  } finally {
    db.close();
  }
}

async function run(folder, [key, executable], round) {
  console.error(`Round ${round}/${rounds} ${mode} ${key}`);
  const path = join(folder, round + "-" + key);
  await mkdir(path);
  const args = ["--data-root", path];
  if (values.window) args.push("--window");
  const { stdout } = await promisify(execFile)(executable, args, { timeout: 210000, windowsHide: !values.window });
  const report = JSON.parse(stdout);
  verify(report);
  const roots = await readdir(path);
  assert.equal(roots.length, 1);
  const data = join(path, roots[0]);
  const rust = key === "desktop";
  const databases = {};
  if (values.window) {
    databases.window = await inspect(data, rust, false);
  } else {
    for (const name of ["latency", rust ? "repeat" : "allocations", "retention"]) {
      databases[name] = await inspect(join(data, name), rust, name !== "retention");
    }
  }
  return { round, key, report, databases };
}

const scratch = resolve(values.scratch);
await mkdir(scratch, { recursive: true });
const folder = await mkdtemp(join(scratch, "desktop-compare-"));
const runs = [];
try {
  for (let round = 1; round <= rounds; round++) {
    for (const runner of round % 2 ? runners : runners.toReversed()) {
      runs.push(await run(folder, runner, round));
    }
  }
} finally {
  await rm(folder, { force: true, recursive: true, maxRetries: 3 });
}
console.log(JSON.stringify({ mode, runtime: { node: process.version, platform: process.platform,
  os: release(), arch: process.arch, cpu: cpus()[0]?.model, parallelism: availableParallelism() }, runs }));
