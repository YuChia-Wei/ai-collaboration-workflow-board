// DT-10. Use a fresh 8 MiB tmpfs, never an existing board or the host data volume.
import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import { randomBytes } from "node:crypto";
import { appendFileSync, readFileSync, readdirSync, statfsSync, unlinkSync, writeFileSync } from "node:fs";
import { join, relative, resolve } from "node:path";
import { parseArgs } from "node:util";
import { common, mount, systemLibraries } from "../../../Tooling/Architecture/isolation-linux.mjs";
import { launchApi } from "../../../Tooling/Local/run.mjs";
import history from "../../Conformance/ProductRegistry/rename-recovery.json" with { type: "json" };
import { registryClient } from "../../Conformance/ProductRegistry/http.mjs";

const size = 8 * 1024 ** 2;
const root = "/quota";
const fill = join(root, "reservation");
const marker = join(root, "work/workflow-rust.lock");
const db = join(root, "work/desktop-rust.sqlite");

function isolated() {
  const { values } = parseArgs({ options: { api: { type: "string" }, desktop: { type: "string" } } });
  assert.ok(process.platform === "linux" && process.arch === "x64" && values.api && values.desktop,
    "Debian x64: node quota-linux.mjs --api <board-api> --desktop <quota>");
  const src = resolve(import.meta.dirname, "../../..");
  const script = relative(src, import.meta.filename);
  const paths = [script, "Tooling/Architecture/isolation-linux.mjs", "Tooling/Local/run.mjs",
    "Tests/Conformance/ProductRegistry/http.mjs", "Tests/Conformance/ProductRegistry/rename-recovery.json"];
  execFileSync("bwrap", [...common, "--unshare-net", ...systemLibraries(), "--size", String(size), "--tmpfs", root,
    ...mount(resolve(values.api), "/bin/board-api"), ...mount(resolve(values.desktop), "/bin/quota"),
    ...mount(process.execPath, "/bin/node"), ...paths.flatMap(path => mount(join(src, path), join("/src", path))),
    "--setenv", "BOARD_QUOTA_TEST", "tmpfs", "--chdir", "/src", "/bin/node", script, "--isolated"],
  { stdio: "inherit", timeout: 90000 });
}

function available() {
  const { type, blocks, bsize, bavail } = statfsSync(root);
  assert.equal(type, 0x01021994, "requires tmpfs");
  assert.equal(blocks * bsize, size);
  return bavail * bsize;
}

async function restrict(bytes, test) {
  // The small gap permits the rollback journal, but not the new tables.
  const hold = available() - bytes;
  assert.ok(hold > 0 && hold <= size);
  writeFileSync(fill, Buffer.alloc(hold), { flag: "wx" });
  try {
    assert.equal(available(), bytes);
    if (!bytes) assert.throws(() => appendFileSync(fill, "x"), { code: "ENOSPC" });
    await test();
  } finally { unlinkSync(fill); }
}

async function desktop() {
  const run = phase => execFileSync("/bin/quota", [phase], { stdio: "inherit", timeout: 15000 });
  await restrict(32768, () => run("init-full"));
  run("init");
  run("prepare");
  const before = readFileSync(db);
  await restrict(0, () => run("preflight"));
  assert.ok(readFileSync(db).equals(before));
  assert.deepEqual(readdirSync(join(root, "work")).sort(), ["desktop-rust.sqlite", "workflow-rust.lock"]);
  await restrict(32768, () => run("upgrade-full"));
  assert.ok(readFileSync(db).equals(before));
  assert.deepEqual([...readFileSync(marker)], [0]);
  run("upgrade");
  const upgraded = readFileSync(db);
  await restrict(0, () => run("ack-full"));
  assert.ok(readFileSync(db).equals(upgraded));
  run("recover");
}

async function web() {
  const { target, create, race: [rename], expected } = history;
  const key = randomBytes(32).toString("hex");
  const database = join(root, "web.sqlite");
  await restrict(32768, () => {
    const result = spawnSync("/bin/board-api", ["--urls", "http://127.0.0.1:0"], {
      env: { Board__Database: database, Board__Access: "Planner", Board__GatewayKey: key },
      timeout: 10000, encoding: "utf8"
    });
    assert.ifError(result.error);
    assert.ok(result.status > 0, result.stdout);
    assert.doesNotMatch(result.stdout, /BOARD_TEST_URL/);
    assert.match(result.stderr, /DiskFull/);
    assert.equal(result.stderr.includes(key), false);
  });
  console.log("PASS API full storage refuses startup before listening");
  const product = "/" + target;
  const receiptPath = product + "/operations/" + rename.operationId;
  const initial = { status: 200, body: { id: target, ...expected.created } };
  const current = { status: 200, body: { id: target, name: rename.name, revision: expected.race.revision } };
  const accepted = { status: 200, body: { accepted: true, productId: target, operationId: rename.operationId,
    revision: expected.race.revision, product: current.body, error: null } };
  const absent = { status: 404, body: { error: "operation_unknown" } };
  async function start(test) {
    const shutdown = new AbortController();
    const api = launchApi({ apiExecutable: "/bin/board-api", database, signal: shutdown.signal,
      env: { Board__Access: "Planner", Board__GatewayKey: key } });
    try {
      await test(registryClient({ url: await api.address, headers: { "X-Board-Gateway-Key": key } }));
    } finally {
      shutdown.abort();
      await api.exited;
    }
  }
  await start(async send => {
    const first = await send(product, create);
    assert.deepEqual(first, { status: 200, body: { accepted: true, productId: target, operationId: create.operationId,
      revision: expected.created.revision, product: initial.body, error: null } });
    const before = readFileSync(database);
    await restrict(0, async () => {
      assert.deepEqual(await send(product + "/name", rename), { status: 503, body: { error: "storage_unavailable" } });
      assert.deepEqual(await send(product), initial);
      assert.deepEqual(await send(receiptPath), absent);
      assert.deepEqual(await send(product + "/operations/" + create.operationId), first);
    });
    assert.ok(readFileSync(database).equals(before));
  });
  await start(async send => {
    assert.deepEqual(await send(product), initial);
    assert.deepEqual(await send(receiptPath), absent);
    assert.deepEqual(await send(product + "/name", rename), accepted);
  });
  await start(async send => {
    assert.deepEqual(await send(receiptPath), accepted);
    assert.deepEqual(await send(product + "/name", rename), accepted);
    assert.deepEqual(await send(product), current);
  });
  console.log("PASS HTTP 503, no partial decision, retry and replay after restart");
}

if (process.argv[2] === "--isolated") {
  assert.equal(process.env.BOARD_QUOTA_TEST, "tmpfs");
  assert.equal(process.cwd(), "/src");
  assert.equal(available(), size);
  assert.deepEqual(readdirSync(root), []);
  await desktop();
  await web();
} else isolated();
