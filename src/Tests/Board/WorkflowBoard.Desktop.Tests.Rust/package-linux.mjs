// Use XTEST on a private display. Only this harness has Node, xdotool and
// SQLite tooling on PATH. The unmodified binary is taken from the test ZIP.
import assert from "node:assert/strict";
import { spawn, execFileSync } from "node:child_process";
import { once } from "node:events";
import { mkdtempSync, mkdirSync, readFileSync, readlinkSync, readdirSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { setTimeout as wait } from "node:timers/promises";

const [zip, worker] = process.argv.slice(2);
if (process.platform !== "linux" || !zip) throw new Error("Usage: node package-linux.mjs <local Rust desktop ZIP>");
if (!worker) {
  execFileSync("xvfb-run", ["-a", "-s", "-screen 0 1440x960x24 -nolisten tcp",
    process.execPath, import.meta.filename, resolve(zip), "xvfb"], { stdio: "inherit", timeout: 75000 });
} else {
  assert.equal(worker, "xvfb");
  assert.match(process.env.XAUTHORITY, /xvfb-run\./, "keyboard driver requires an isolated Xvfb display");
  await journey();
}

function xdo(...args) {
  return execFileSync("xdotool", args, { encoding: "utf8", timeout: 4000 }).trim();
}

async function until(label, predicate, timeout = 8000) {
  const start = performance.now();
  do {
    const value = predicate();
    if (value) return value;
    await wait(25);
  } while (performance.now() - start < timeout);
  throw new Error("Timed out waiting for " + label);
}

function thenStandalone(pid) {
  const status = readFileSync("/proc/" + pid + "/maps", "utf8");
  assert.doesNotMatch(status, /lib(coreclr|hostfxr|node)\./i);
  const handles = new Set();
  const dir = "/proc/" + pid + "/fd";
  for (const file of readdirSync(dir)) {
    try { handles.add(readlinkSync(join(dir, file))); }
    catch (err) { if (err.code !== "ENOENT") throw err; }
  }
  for (const proto of ["tcp", "tcp6", "udp", "udp6"]) {
    for (const line of readFileSync("/proc/" + pid + "/net/" + proto, "utf8").trim().split("\n").slice(1)) {
      const columns = line.trim().split(/\s+/);
      assert.equal(handles.has("socket:[" + columns[9] + "]"), false, "unexpected IP socket in desktop process");
    }
  }
}

function thenStored(path, count) {
  const db = new DatabaseSync(path, { readOnly: true });
  try {
    assert.equal(db.prepare("PRAGMA quick_check").get().quick_check, "ok");
    assert.equal(db.prepare("PRAGMA application_id").get().application_id, 0x57425244);
    const products = db.prepare("SELECT * FROM products").all();
    assert.equal(products.length, count);
    assert.equal(new Set(products.map(p => p.id)).size, count);
    assert.ok(products.every(p => p.name === "Clinic" && p.revision === 1));
    assert.equal(db.prepare("SELECT count(*) AS n FROM registry_operations").get().n, count);
    assert.equal(db.prepare("SELECT count(*) AS n FROM desktop_intents").get().n, 0);
    return products.map(p => p.id);
  } finally { db.close(); }
}

async function journey() {
  const home = mkdtempSync(join(tmpdir(), "board-desktop-zip-"));
  const empty = join(home, "empty-path");
  const data = join(home, "data");
  const path = join(data, "WorkflowBoard", "RustDesktop", "desktop-rust.sqlite");
  const children = new Set();
  try {
    mkdirSync(empty);
    const root = join(home, "package");
    execFileSync("unzip", ["-q", zip, "-d", root]);
    const [name] = readdirSync(root);
    assert.match(name, /^WorkflowBoard-Rust-(x86_64|aarch64)-unknown-linux-gnu$/);
    const binary = join(root, name, "board-desktop");
    const launch = async () => {
      const child = spawn(binary, [], { cwd: home, stdio: ["ignore", "ignore", "inherit"], env: {
        DISPLAY: process.env.DISPLAY, XAUTHORITY: process.env.XAUTHORITY, HOME: home,
        PATH: empty, LANG: "C.UTF-8", XDG_DATA_HOME: data, XDG_RUNTIME_DIR: home, LIBGL_ALWAYS_SOFTWARE: "1",
      } });
      children.add(child);
      const end = once(child, "exit");
      const id = await until("workspace window", () => {
        assert.equal(child.exitCode, null);
        try { return xdo("search", "--onlyvisible", "--pid", String(child.pid)).split("\n")[0]; }
        catch (e) { if (e.status !== 1) throw e; }
      });
      xdo("windowfocus", "--sync", id);
      await wait(350);
      thenStandalone(child.pid);
      return { child, end, id };
    };
    async function close({ child, end, id }, failed) {
      xdo("windowfocus", "--sync", id);
      xdo("key", "--clearmodifiers", failed ? "Escape" : "ctrl+w");
      await until("application exit", () => child.exitCode !== null);
      assert.deepEqual(await end, [failed ? 1 : 0, null]);
      children.delete(child);
    }
    let original;
    for (let count = 1; count <= 2; count++) {
      const app = await launch();
      if (original) assert.deepEqual(thenStored(path, 1), original);
      xdo("key", "--clearmodifiers", "ctrl+n");
      await wait(200);
      xdo("type", "--delay", "45", "Clinic");
      xdo("key", "--clearmodifiers", "ctrl+Return");
      await until("confirmed product", () => {
        const db = new DatabaseSync(path, { readOnly: true });
        try {
          db.exec("PRAGMA busy_timeout=1000");
          return db.prepare("SELECT (SELECT count(*) FROM products)=? AND NOT EXISTS(SELECT 1 FROM desktop_intents) AS ready").get(count).ready;
        } finally { db.close(); }
      });
      thenStandalone(app.child.pid);
      if (!original) {
        original = thenStored(path, 1);
        const blocked = await launch();
        await close(blocked, true);
        assert.deepEqual(thenStored(path, 1), original);
      }
      await close(app, false);
      assert.ok(thenStored(path, count).includes(original[0]));
    }
    console.log("PASS extracted desktop ZIP, private X11 keyboard, exclusive launch, persisted same-name products, no IP socket at checkpoints");
  } finally {
    for (const child of children) {
      if (child.exitCode === null && child.signalCode === null) {
        const exit = once(child, "exit");
        child.kill("SIGKILL");
        await exit;
      }
    }
    rmSync(home, { recursive: true, force: true });
  }
}
