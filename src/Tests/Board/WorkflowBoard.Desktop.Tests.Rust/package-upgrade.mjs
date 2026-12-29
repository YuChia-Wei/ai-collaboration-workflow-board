// DT-10. Only invoke through the existing private X11 ZIP harness. The
// installation, user data, and offline backup all live under its temporary home.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { cpSync, existsSync, lstatSync, readFileSync, readdirSync, rmSync } from "node:fs";
import { join, dirname } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { setTimeout as wait } from "node:timers/promises";
import { xdo, until, visible, thenStandalone } from "./x11-linux.mjs";

function read(path) {
  const db = new DatabaseSync(path, { readOnly: true });
  try {
    db.exec("PRAGMA busy_timeout=3000");
    assert.equal(db.prepare("PRAGMA quick_check").get().quick_check, "ok");
    assert.equal(db.prepare("PRAGMA application_id").get().application_id, 0x57425244);
    const version = db.prepare("PRAGMA user_version").get().user_version;
    const tables = {};
    for (const { name } of db.prepare("SELECT name FROM sqlite_schema WHERE type='table' ORDER BY name").all()) {
      assert.match(name, /^[a-z0-9_]+$/i);
      tables[name] = db.prepare('SELECT * FROM "' + name + '"').all();
    }
    return { version, tables };
  } finally { db.close(); }
}

function inject(path, statement) {
  const db = new DatabaseSync(path);
  try { db.exec("PRAGMA busy_timeout=3000;" + statement); }
  finally { db.close(); }
}

function fingerprint(root) {
  const dir = lstatSync(root);
  assert(dir.isDirectory());
  assert.equal(dir.uid, process.getuid());
  assert.equal(dir.mode & 0o777, 0o700, "workspace must be private");
  return readdirSync(root).sort().map(name => {
    const path = join(root, name);
    const file = lstatSync(path);
    assert(file.isFile());
    assert.equal(file.nlink, 1);
    assert.equal(file.uid, dir.uid);
    return { name, permissions: file.mode & 0o777,
      sha256: createHash("sha256").update(readFileSync(path)).digest("hex") };
  });
}

function expectIntent(tables) {
  const { desktop_intents: intents, registry_operations: replies, products } = tables;
  assert.equal(intents.length, 1);
  assert.equal(replies.length, 1);
  assert.equal(products.length, 1);
  const { id, name, revision } = products[0];
  assert.equal(name, "Museum");
  assert.equal(revision, 1);
  assert.equal(intents[0].scope, "local-owner/registry/v1/" + id);
  assert.equal(intents[0].operation, replies[0].operation_id);
  assert.equal(intents[0].payload, replies[0].request);
  assert.deepEqual(JSON.parse(replies[0].receipt), {
    productId: id, operationId: replies[0].operation_id, accepted: true,
    revision, product: { id, name, revision }, error: null,
  });
}

async function confirm(app, path, original) {
  await until("recovery dialog", () => xdo("getwindowname", app.id).includes("核對操作"));
  assert.deepEqual(read(path).tables, original);
  xdo("key", "--clearmodifiers", "--delay", "120", "Tab", "Return");
  await until("confirmed original receipt", () => !read(path).tables.desktop_intents.length);
  assert.deepEqual(read(path).tables, { ...original, desktop_intents: [] });
}

export async function exerciseUpgrade({ home, data, path, offline, launch, close, install, previous, current }) {
  const workspace = dirname(path);
  const root = join(home, "package");
  const app = await launch();
  const version = read(path).version;
  const start = performance.now();
  // The product and receipt are durable, but the old process cannot acknowledge
  // the result. No production diagnostic switch or hand-written receipt.
  inject(path, "CREATE TRIGGER test_interrupt BEFORE DELETE ON desktop_intents BEGIN SELECT RAISE(ABORT, 'test interruption'); END;");
  xdo("key", "--clearmodifiers", "ctrl+n");
  await wait(220);
  xdo("type", "--delay", "40", "Museum");
  xdo("key", "--clearmodifiers", "ctrl+Return");
  await until("old pending result", () => read(path).tables.registry_operations.length === 1);
  await until("old recovery", () => xdo("getwindowname", app.id).includes("核對操作"));
  thenStandalone(app.pid, offline);
  assert(app.child.kill("SIGKILL"));
  assert.equal((await app.end)[1], "SIGKILL");
  await until("old exit", () => !visible(offline ? 1 : app.pid).includes(app.id));
  inject(path, "DROP TRIGGER test_interrupt");
  const original = read(path).tables;
  expectIntent(original);

  const backup = join(home, "offline-copy");
  cpSync(data, backup, { recursive: true, errorOnExist: true, force: false });
  const backupDir = join(backup, "WorkflowBoard", "RustDesktop");
  const saved = fingerprint(workspace);
  assert.deepEqual(saved.map(f => f.name), ["desktop-rust.sqlite", "workflow-rust.lock"]);
  assert.deepEqual(fingerprint(backupDir), saved);

  function uninstall() {
    const kept = fingerprint(workspace);
    rmSync(root, { recursive: true });
    assert(!existsSync(root));
    assert.deepEqual(fingerprint(workspace), kept);
    assert.deepEqual(fingerprint(backupDir), saved);
  }

  uninstall();
  install(current);
  const upgraded = await launch();
  const latest = read(path).version;
  assert(latest > version, "the older ZIP must use an earlier desktop schema");
  await confirm(upgraded, path, original);
  await close(upgraded, false);
  const complete = fingerprint(workspace);
  assert.deepEqual(complete.map(f => f.name), saved.map(f => f.name));
  assert.deepEqual(complete.map(f => f.permissions), [0o600, 0o600]);
  for (const [ix, file] of complete.entries()) {
    assert.equal(file.permissions & ~saved[ix].permissions, 0, "update widened access");
  }
  assert.equal(read(path).version, latest);
  assert.deepEqual(read(path).tables, { ...original, desktop_intents: [] });

  uninstall();
  install(previous);
  const rejected = await launch();
  await close(rejected, true);
  assert.deepEqual(fingerprint(workspace), complete, "downgrade changed user files");
  const restored = join(home, "restored");
  cpSync(backup, restored, { recursive: true, errorOnExist: true, force: false });
  const oldPath = join(restored, "WorkflowBoard", "RustDesktop", "desktop-rust.sqlite");
  const rollback = await launch(restored);
  assert.equal(read(oldPath).version, version);
  await confirm(rollback, oldPath, original);
  await close(rollback, false);
  assert.deepEqual(fingerprint(workspace), complete);

  uninstall();
  install(current);
  const reinstalled = await launch();
  await close(reinstalled, false);
  assert.deepEqual(read(path), { version: latest, tables: { ...original, desktop_intents: [] } });
  uninstall();
  console.log("PASS DT-10 ZIP update", version, "to", latest, Object.keys(original).length,
    "tables, confirmed same receipt, refused downgrade, restored old backup, kept data across uninstall and reinstall",
    "modes", saved.map(f => f.permissions.toString(8)).join("/"), "to", complete.map(f => f.permissions.toString(8)).join("/"), Math.ceil(performance.now() - start), "ms");
}
