// Only use new, isolated fixtures. Opening a foreign file in SQLite can otherwise
// roll back its interrupted writer before the application even checks ownership.
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash, randomBytes, randomUUID } from "node:crypto";
import { copyFile, mkdtemp, readFile, readdir, realpath, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { parseArgs } from "node:util";
import { launchApi } from "../../../Tooling/Local/run.mjs";
import { registryClient } from "../../Conformance/ProductRegistry/http.mjs";

const { values } = parseArgs({ options: {
  api: { type: "string", multiple: true }, reference: { type: "string", multiple: true },
} });
assert.equal(process.env.npm_config_api, undefined, "Use node directly");
async function selected(key) {
  assert.ok(values[key]?.length === 1 && values[key][0].trim(), "Supply one --" + key + " executable");
  return realpath(values[key][0]);
}
const target = await selected("api");
const reference = await selected("reference");
assert.notEqual(reference, target);
for (const name of Object.keys(process.env)) if (/^Board__/i.test(name)) delete process.env[name];
const folder = await mkdtemp(join(tmpdir(), "board-isolation-"));
const key = randomBytes(32).toString("hex");
const env = {
  Board__GatewayKey: key, Board__Access: "Planner", Board__ContainerNetwork: "false",
  Logging__LogLevel__Default: "Warning", "Logging__LogLevel__Microsoft.Hosting.Lifetime": "Information",
};
const id = randomUUID();
const body = { name: "只在合成資料裡建立", expectedRevision: 0, operationId: randomUUID() };
const product = { id, name: body.name, revision: 1 };

async function fixture(apiExecutable, database, create = false) {
  const shutdown = new AbortController();
  const api = launchApi({ apiExecutable, database, signal: shutdown.signal, env });
  try {
    const url = await api.address;
    const send = registryClient({ url, headers: { "X-Board-Gateway-Key": key } });
    const receipt = { status: 200, body: { productId: id, operationId: body.operationId,
      accepted: true, revision: 1, product, error: null } };
    if (create) assert.deepEqual(await send("/" + id, body), receipt);
    assert.deepEqual(await send("/" + id), { status: 200, body: product });
    assert.deepEqual(await send("/" + id + "/operations/" + body.operationId), receipt);
  } finally {
    shutdown.abort();
    await api.exited;
  }
}

async function fingerprint() {
  const hashes = {};
  for (const file of (await readdir(folder)).sort()) {
    hashes[file] = createHash("sha256").update(await readFile(join(folder, file))).digest("hex");
  }
  return hashes;
}

async function refuse(database) {
  const before = await fingerprint();
  const result = spawnSync(target, ["--urls", "http://127.0.0.1:0"], {
    env: { ...process.env, ...env, Board__Database: database },
    timeout: 10000, encoding: "utf8", windowsHide: true,
  });
  assert.ifError(result.error);
  assert.doesNotMatch(result.stdout, /BOARD_TEST_URL/);
  assert.ok(result.status > 0, result.stderr);
  assert.deepEqual(await fingerprint(), before, "refusing a file must preserve the database and its sidecars");
}

async function interrupted(database) {
  const before = await fingerprint();
  // Force SQLite to spill dirty pages before the transaction commits, then kill
  // this separate fixture writer. Normal process termination would roll back.
  const child = spawnSync(process.execPath, ["--input-type=module", "-e", `
    import { DatabaseSync } from "node:sqlite";
    const db = new DatabaseSync(process.argv[1]);
    db.exec("PRAGMA journal_mode=DELETE; PRAGMA synchronous=FULL; PRAGMA cache_size=5; " +
      "BEGIN IMMEDIATE; CREATE TABLE uncommitted(data BLOB); " +
      "INSERT INTO uncommitted VALUES(zeroblob(262144));");
    process.kill(process.pid, "SIGKILL");
  `, database], { timeout: 10000, encoding: "utf8" });
  assert.ifError(child.error);
  assert.ok(child.signal === "SIGKILL" || (process.platform === "win32" && child.status > 0), child.stderr);
  const journal = await readFile(database + "-journal");
  assert.equal(journal.subarray(0, 8).toString("hex"), "d9d505f920a163d7");
  assert.notDeepEqual(await fingerprint(), before);
}

async function recovered(api, file) {
  await fixture(api, file);
  const db = new DatabaseSync(file, { readOnly: true });
  try {
    assert.equal(db.prepare("PRAGMA quick_check").get().quick_check, "ok");
    assert.equal(db.prepare("SELECT 1 FROM sqlite_schema WHERE name='uncommitted'").get(), undefined);
  } finally { db.close(); }
}

try {
  const managed = join(folder, "reference.sqlite");
  const rust = join(folder, "rust.sqlite");
  await fixture(reference, managed, true);
  await fixture(target, rust, true);
  await refuse(managed);
  console.log("PASS Rust rejected the closed .NET file without changes");
  const future = join(folder, "future.sqlite");
  await copyFile(rust, future);
  const db = new DatabaseSync(future);
  try { db.exec("PRAGMA user_version=2147483647"); } finally { db.close(); }
  await refuse(future);
  console.log("PASS Rust rejected a newer schema without changes");
  await interrupted(rust);
  await recovered(target, rust);
  console.log("PASS Rust recovered its interrupted transaction and kept the original receipt");
  await interrupted(managed);
  await refuse(managed);
  await recovered(reference, managed);
  console.log("PASS only .NET recovered the interrupted .NET database");
} finally {
  await rm(folder, { recursive: true, force: true, maxRetries: 3 });
}
