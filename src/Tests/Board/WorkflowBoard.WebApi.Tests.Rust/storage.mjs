// Only use new, isolated fixtures. Opening a foreign file in SQLite can otherwise
// roll back its interrupted writer before the application even checks ownership.
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash, randomBytes, randomUUID } from "node:crypto";
import { copyFile, mkdtemp, readFile, readdir, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { parseArgs } from "node:util";
import { launchApi } from "../../../Tooling/Local/run.mjs";
import { distinctExecutables } from "../../Conformance/api-target.mjs";
import history from "../../Conformance/ProductRegistry/rename-recovery.json" with { type: "json" };
import { registryClient } from "../../Conformance/ProductRegistry/http.mjs";

const { values } = parseArgs({ options: {
  api: { type: "string", multiple: true }, reference: { type: "string", multiple: true },
} });
assert.equal(process.env.npm_config_api, undefined, "Use node directly");
function selected(key) {
  assert.ok(values[key]?.length === 1 && values[key][0].trim(), "Supply one --" + key + " executable");
  return values[key][0];
}
const [target, reference] = distinctExecutables(selected("api"), selected("reference"));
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

// The resolved path might be reused by a restore while a service is idle.
// This file belongs to this test only. Ensure the first new connection refuses it.
async function replaceWhileRunning(rust, managed) {
  const database = join(folder, "replaced.sqlite");
  await copyFile(rust, database);
  const shutdown = new AbortController();
  const api = launchApi({ apiExecutable: target, database, signal: shutdown.signal, env });
  try {
    const send = registryClient({ url: await api.address, headers: { "X-Board-Gateway-Key": key } });
    assert.deepEqual(await send("/" + id), { status: 200, body: product });
    await copyFile(managed, database);
    await copyFile(managed + "-journal", database + "-journal");
    const before = await fingerprint();
    assert.equal((await send("/" + id)).status, 503);
    assert.equal((await send("/" + id, body)).status, 503);
    assert.deepEqual(await fingerprint(), before, "a running API must leave a foreign file and journal intact");
  } finally {
    shutdown.abort();
    await api.exited;
  }
  await recovered(reference, database);
}

async function upgradeInstance(file) {
  const legacy = join(folder, "version-seven.sqlite");
  await copyFile(file, legacy);
  // Web schema 7 predates the persistent database identity and both event indexes.
  const old = new DatabaseSync(legacy);
  try { old.exec("DROP INDEX collaboration_event_by_operation; DROP INDEX record_event_by_operation; DROP TABLE board_instance; PRAGMA user_version=7"); } finally { old.close(); }
  await fixture(target, legacy);
  function readMarker() {
    const db = new DatabaseSync(legacy, { readOnly: true });
    try {
      assert.equal(db.prepare("PRAGMA user_version").get().user_version, 10);
      assert.equal(db.prepare("SELECT [unique] AS flag FROM pragma_index_list('collaboration_events') " +
        "WHERE name='collaboration_event_by_operation'").get().flag, 1);
      assert.equal(db.prepare("SELECT [unique] AS flag FROM pragma_index_list('record_events') " +
        "WHERE name='record_event_by_operation'").get().flag, 1);
      const row = db.prepare("SELECT hex(identifier) AS id FROM board_instance").get();
      assert.match(row.id, /^[0-9A-F]{32}$/);
      return row.id;
    } finally { db.close(); }
  }
  const identity = readMarker();
  await fixture(target, legacy);
  assert.equal(readMarker(), identity);
  const damaged = new DatabaseSync(legacy);
  try { damaged.exec("DELETE FROM board_instance"); } finally { damaged.close(); }
  await refuse(legacy);
}

async function overwriteSameFormat() {
  const current = join(folder, "live.sqlite");
  const restored = join(folder, "other-rust.sqlite");
  await fixture(target, current, true);
  await fixture(target, restored, true);
  const snapshot = await readFile(restored);
  const shutdown = new AbortController();
  const api = launchApi({ apiExecutable: target, database: current, signal: shutdown.signal, env });
  try {
    const send = registryClient({ url: await api.address, headers: { "X-Board-Gateway-Key": key } });
    assert.deepEqual(await send("/" + id), { status: 200, body: product });
    // Simulate an accidental in-place restore between requests. The pathname,
    // file identity, format, product, revision and even its original receipt match.
    await writeFile(current, snapshot);
    const before = await fingerprint();
    const read = await send("/" + id);
    const write = await send("/" + id + "/name", {
      name: "過期的視窗", expectedRevision: 1, operationId: randomUUID()
    });
    assert.deepEqual([read.status, write.status], [503, 503]);
    assert.deepEqual(await fingerprint(), before, "never write to the replacement database");
  } finally {
    shutdown.abort();
    await api.exited;
  }
  await fixture(target, current);
}

async function concurrentHosts() {
  const database = join(folder, "shared-rust.sqlite");
  const shutdown = new AbortController();
  const hosts = [];
  try {
    const clients = [];
    for (let index = 0; index < 2; index++) {
      const api = launchApi({ apiExecutable: target, database, signal: shutdown.signal, env });
      hosts.push(api);
      clients.push(registryClient({ url: await api.address, headers: { "X-Board-Gateway-Key": key } }));
    }
    const path = "/" + history.target;
    const [first, replay] = await Promise.all(clients.map(send => send(path, history.create)));
    assert.deepEqual(first, replay);
    assert.deepEqual(first.body.product, { id: history.target, ...history.expected.created });

    // Another process holds the writer slot. No business refusal is persisted.
    const lock = new DatabaseSync(database);
    try {
      lock.exec("BEGIN IMMEDIATE");
      assert.deepEqual(await clients[0](path + "/name", history.race[0]),
        { status: 503, body: { error: "storage_busy" } });
      assert.deepEqual(await clients[1](path + "/operations/" + history.race[0].operationId),
        { status: 404, body: { error: "operation_unknown" } });
      assert.deepEqual((await clients[1](path)).body, first.body.product);
      lock.exec("ROLLBACK");
    } finally { lock.close(); }

    let revision = history.expected.created.revision;
    for (let n = 0; n < 32; n++) {
      const pair = n === 0 ? history.race : history.race.map(command => ({
        ...command, name: command.name + " " + n, operationId: randomUUID(), expectedRevision: revision,
      }));
      const results = await Promise.all(clients.map((send, i) => send(path + "/name", pair[i])));
      assert.deepEqual(results.map(r => r.status).sort(), [200, 409]);
      const winner = results.findIndex(r => r.status === 200);
      revision++;
      if (n === 0) assert.equal(revision, history.expected.race.revision);
      const product = { id: history.target, name: pair[winner].name, revision };
      for (const [i, original] of results.entries()) {
        const send = clients[1 - i], operationId = pair[i].operationId;
        assert.deepEqual(original.body, { productId: history.target, operationId, accepted: i === winner, revision,
          product: i === winner ? product : null, error: i === winner ? null : history.expected.race.conflict });
        assert.deepEqual(await send(path + "/operations/" + operationId), { status: 200, body: original.body });
        assert.deepEqual(await send(path + "/name", pair[i]), original);
        assert.deepEqual(await send(path + "/name", { ...pair[i], name: history.changedName }),
          { status: 409, body: { error: history.expected.payloadConflict } });
        assert.deepEqual(await send(path), { status: 200, body: product });
      }
    }
  } finally {
    shutdown.abort();
    await Promise.all(hosts.map(api => api.exited));
  }
}

// Simulate damage in a *copy* of the Rust store. The original request is
// also needed on GET, where the client knows only the two identifiers.
async function inconsistentDecisions(source) {
  const file = join(folder, "damaged.sqlite");
  await copyFile(source, file);
  const shutdown = new AbortController();
  const api = launchApi({ apiExecutable: target, database: file, signal: shutdown.signal, env });
  const location = "/" + id;
  const db = new DatabaseSync(file);
  try {
    const send = registryClient({ url: await api.address, headers: { "X-Board-Gateway-Key": key } });
    const operations = [
      ["registry_operations", body, body.operationId, location],
      ["planning_operations", { type: "create", expectedRevision: 0,
        data: { itemId: randomUUID(), title: "排班", kind: "Epic" } }, randomUUID(), location + "/backlog"],
      ["observation_operations", { expected_revision: 0, catalog: { coverage: "partial",
        observed_at: "2026-01-01T00:00:00.000Z", pbis: [] } }, randomUUID(), location + "/catalog"],
      ["delivery_operations", { expected_revision: 0, command: "delivery.environment",
        payload: { environment_id: "qa", name: "驗收", purpose: "核對成果", retired: false } },
        randomUUID(), location + "/delivery"],
    ];
    for (const [table, input, operation, area] of operations) {
      const lookup = area + "/operations/" + operation;
      const command = area === location ? area : lookup;
      const first = await send(command, input);
      assert.equal(first.status, 200);
      assert.equal(first.body.accepted, true);
      assert.equal(first.body.revision, 1);
      assert.deepEqual(await send(lookup), first);
      const current = await send(area);
      assert.equal(current.status, 200);
      const write = db.prepare("UPDATE " + table + " SET receipt=? WHERE product_id=? AND operation_id=?");
      const original = db.prepare("SELECT receipt FROM " + table + " WHERE product_id=? AND operation_id=?")
        .get(id, operation).receipt;
      const issue = { error: "storage_unavailable" };
      const failure = { status: 503, body: ["observation_operations", "delivery_operations"].includes(table)
        ? { ...issue, category: "unavailable", details: {} } : issue };
      for (const change of [{ revision: 20 }, { accepted: false }]) {
        assert.equal(write.run(JSON.stringify({ ...JSON.parse(original), ...change }), id, operation).changes, 1);
        const before = await readFile(file);
        assert.deepEqual(await send(lookup), failure);
        assert.deepEqual(await send(command, input), failure);
        assert.deepEqual(await send(area), current);
        assert.ok((await readFile(file)).equals(before));
      }
      assert.equal(write.run(original, id, operation).changes, 1);
      assert.deepEqual(await send(lookup), first);
      assert.deepEqual(await send(command, input), first);
    }
  } finally {
    db.close();
    shutdown.abort();
    await api.exited;
  }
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
  await replaceWhileRunning(rust, managed);
  console.log("PASS a live Rust host preserved a replacement .NET database and its journal");
  await recovered(reference, managed);
  console.log("PASS only .NET recovered the interrupted .NET database");
  await inconsistentDecisions(rust);
  console.log("PASS damaged registry, planning, observation and delivery decisions cannot produce a receipt or a replay");
  await upgradeInstance(rust);
  console.log("PASS schema 7 upgraded once without losing the receipt and a missing identity was not regenerated");
  await overwriteSameFormat();
  console.log("PASS an in-place restore from another Rust board rejected the stale reader and writer");
  await concurrentHosts();
  console.log("PASS two Rust processes, one busy timeout, 32 races and cross-process receipt recovery");
} finally {
  await rm(folder, { recursive: true, force: true, maxRetries: 3 });
}
