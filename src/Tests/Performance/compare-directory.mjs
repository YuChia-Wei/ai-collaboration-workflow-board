// Synchronous directory conversions in disposable, single-process databases.
// Both executables validate all identities and the projected directory internally.
import assert from "node:assert/strict";
import { execFile } from "node:child_process";
import { mkdir, mkdtemp, rm } from "node:fs/promises";
import { distinctExecutables } from "../Conformance/api-target.mjs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { parseArgs, promisify } from "node:util";
import { verifyDirectory } from "./allocation-report.mjs";
import { allocationChecks } from "./managed.mjs";

const { values } = parseArgs({ options: {
  core: { type: "string", multiple: true }, dotnet: { type: "boolean" },
  rounds: { type: "string", default: "1" }, scratch: { type: "string", default: tmpdir() },
} });
assert.ok(values.core?.length === 1 && values.core[0].trim(), "Supply --core with the Rust directory-allocations example");
const [executable] = distinctExecutables(values.core[0]);
const rounds = Number(values.rounds);
assert.ok(Number.isSafeInteger(rounds) && rounds > 0);
for (const key of Object.keys(process.env)) {
  if (/^Board__|^DOTNET_STARTUP_HOOKS$/i.test(key)) delete process.env[key];
}

function inspect(file) {
  const db = new DatabaseSync(file, { readOnly: true });
  try {
    assert.equal(db.prepare("PRAGMA quick_check").get().quick_check, "ok");
    const products = db.prepare("SELECT id,name,revision FROM products ORDER BY id").all();
    for (const [i, product] of products.entries()) {
      const n = String(i + 1);
      assert.equal(product.id, "00000000-0000-0000-0000-" + n.padStart(12, "0"));
      assert.equal(product.name, "產品🧪 " + n.padStart(3, "0"));
      assert.equal(product.revision, 1);
    }
    const rows = db.prepare("SELECT product_id FROM registry_operations ORDER BY product_id").all();
    assert.deepEqual(rows.map(r => r.product_id), products.map(p => p.id));
    return { products: products.length, receipts: rows.length };
  } finally {
    db.close();
  }
}

async function measure(round, key, folder) {
  const file = join(folder, "allocations.sqlite");
  const report = key === "reference" ? await allocationChecks(folder)
    : JSON.parse((await promisify(execFile)(executable, [file], { windowsHide: true, timeout: 60000 })).stdout);
  const run = { round, key, report, ...inspect(file) };
  verifyDirectory(run);
  return run;
}

const scratch = resolve(values.scratch);
await mkdir(scratch, { recursive: true });
const root = await mkdtemp(join(scratch, "board-directory-"));
const runs = [];
const keys = values.dotnet ? ["reference", "core"] : ["core"];
try {
  for (let round = 1; round <= rounds; round++) {
    for (const key of round % 2 ? keys : keys.toReversed()) {
      console.error("Directory", round, key);
      const folder = join(root, round + "-" + key);
      await mkdir(folder);
      runs.push(await measure(round, key, folder));
    }
  }
} finally {
  await rm(root, { recursive: true, force: true, maxRetries: 3 });
}
console.log(JSON.stringify({ mode: "directory", runtime: {
  node: process.version, platform: process.platform, arch: process.arch,
}, runs }));
