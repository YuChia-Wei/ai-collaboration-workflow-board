// Run a single mode in alternating order. The .NET and Rust processes create their own
// isolated subdirectories. Only the verifier opens their databases and always read-only.
import assert from "node:assert/strict";
import { execFile } from "node:child_process";
import { mkdir, mkdtemp, readdir, rm, stat } from "node:fs/promises";
import { availableParallelism, cpus, release, tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { parseArgs, promisify } from "node:util";
import { verifyAllocations } from "./pairs.mjs";
import { distinctExecutables } from "../Conformance/api-target.mjs";
import { latency } from "./measurements.mjs";

const { values } = parseArgs({ options: {
  desktop: { type: "string" }, reference: { type: "string" },
  rounds: { type: "string", default: "1" }, scratch: { type: "string", default: tmpdir() },
  allocations: { type: "boolean" }, window: { type: "boolean" }, "large-window": { type: "boolean" },
} });
const large = values["large-window"];
assert.ok([large, values.window, values.allocations].filter(Boolean).length <= 1, "Select only one workload");
const mode = large ? "large-window" : values.window ? "window" : values.allocations ? "allocations" : "workspace";
const window = large || values.window;
const dataset = large ? { products: 2, itemsPerProduct: 1000 } : { products: 12, itemsPerProduct: 8 };
const rounds = Number(values.rounds);
assert.ok(Number.isSafeInteger(rounds) && rounds > 0);
assert.ok(values.desktop?.trim() && values.reference?.trim(), "Supply --desktop and --reference performance executables");
const [reference, desktop] = distinctExecutables(values.reference, values.desktop);
const runners = [["reference", reference], ["desktop", desktop]];

function verify(report, rust) {
  assert.equal(report.version, "board-desktop-v1");
  assert.equal(report.configuration, "Release");
  if (values.allocations) verifyAllocations(report, rust);
  else assert.equal(report.mode, mode);
  assert.deepEqual(report.dataset, dataset);
  assert.equal(report.warmup, 5);
  assert.equal(report.samples, 50);
  // The separate instrumented binary never supplies latency results.
  if (values.allocations && rust) return;
  const result = report.result;
  const section = window ? result.interaction : result.latency;
  const operations = window ? ["selectProduct", "filterItems"] : ["directory", "read", "edit", "replay", "renamePair"];
  if (!window) assert.equal(result.retention.length, 11);
  const startup = window ? result.startupMs : section.openMs;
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
    const backlog = rust ? "planning_operations" : "backlog_operations";
    const observed = { products: count("products"), backlog: count(backlog),
      registry: count("registry_operations"), pending: rust ? count("desktop_intents") : (await readdir(join(directory, "pending"))).length };
    const { products, itemsPerProduct } = dataset;
    assert.deepEqual(observed, { products, backlog: written ? 151 : products * itemsPerProduct,
      registry: written ? 122 : products, pending: 0 });
    if (!written) {
      const perProduct = db.prepare(`SELECT count(*) AS n FROM ${backlog} GROUP BY product_id`).all();
      assert.deepEqual(perProduct.map(group => group.n), Array(products).fill(itemsPerProduct));
    }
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
  if (window) args.push("--" + mode);
  const { stdout } = await promisify(execFile)(executable, args, { timeout: 210000, windowsHide: !window });
  const report = JSON.parse(stdout);
  verify(report, key === "desktop");
  const roots = await readdir(path);
  assert.equal(roots.length, 1);
  const data = join(path, roots[0]);
  const rust = key === "desktop";
  const databases = {};
  if (window) {
    databases.window = await inspect(data, rust, false);
  } else {
    for (const name of ["latency", rust && !values.allocations ? "repeat" : "allocations", "retention"]) {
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
