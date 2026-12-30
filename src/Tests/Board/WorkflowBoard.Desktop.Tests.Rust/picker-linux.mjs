// DT-09. Drive the installed Linux system dialog from an isolated desktop.
// The normal application code opens the dialog and performs all I/O.
import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import { once } from "node:events";
import { existsSync, mkdtempSync, readFileSync, realpathSync, rmSync, unlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { createInterface } from "node:readline";
import { setTimeout as wait } from "node:timers/promises";
import { thenStandalone, until, xdo } from "./x11-linux.mjs";

const args = process.argv.slice(2);
const portal = args.at(-1) === "--portal";
if (portal) args.pop();
const [program, worker, ...extra] = args;
if (!program || process.platform !== "linux" || extra.length) {
  throw new Error("Usage: node picker-linux.mjs <usage_check> [--portal]");
}

if (!worker) {
  const home = mkdtempSync(join(tmpdir(), "board-picker-"));
  try {
    const env = { ...process.env, HOME: home, TMPDIR: home, XDG_RUNTIME_DIR: home, GSETTINGS_BACKEND: "memory",
      XDG_CONFIG_HOME: join(home, "config"), XDG_CACHE_HOME: join(home, "cache"), XDG_DATA_HOME: join(home, "data"),
      LANG: "C.UTF-8", LC_ALL: "C.UTF-8", LIBGL_ALWAYS_SOFTWARE: "1", GDK_BACKEND: "x11", GSK_RENDERER: "cairo" };
    for (const key of ["WAYLAND_DISPLAY", "XAUTHORITY", "AT_SPI_BUS_ADDRESS", "DBUS_SESSION_BUS_ADDRESS"]) delete env[key];
    execFileSync("xvfb-run", ["-a", "-s", "-screen 0 1440x960x24 -nolisten tcp", "dbus-run-session", "--",
      process.execPath, import.meta.filename, realpathSync(program), "isolated", ...(portal ? ["--portal"] : [])],
    { cwd: home, env, stdio: "inherit", timeout: 100000 });
  } finally {
    rmSync(home, { force: true, recursive: true, maxRetries: 3 });
  }
} else {
  assert.equal(worker, "isolated");
  assert.match(process.env.XAUTHORITY, /xvfb-run\./);
  assert.equal(tmpdir(), process.env.HOME);
  assert.match(tmpdir(), /\/board-picker-[a-zA-Z0-9]+$/);
  await transfer();
}

function active() {
  try {
    const activeId = execFileSync("xprop", ["-root", "_NET_ACTIVE_WINDOW"], { encoding: "utf8", timeout: 3000 });
    const id = /0x[\da-f]+/i.exec(activeId)?.[0];
    if (!Number(id)) return;
    const name = execFileSync("xprop", ["-id", id, "WM_CLASS"], { encoding: "utf8", timeout: 3000 }).trim();
    return { id, name };
  } catch (error) {
    if (error.status !== 1) throw error;
  }
}

async function select(action, app) {
  const dialog = await until("system file picker", () => {
    assert.equal(app.exitCode, null);
    const current = active();
    if (current && /zenity|xdg-desktop-portal-gtk/i.test(current.name)) return current;
  }, 10000);
  if (portal) assert.match(dialog.name, /xdg-desktop-portal-gtk/i);
  console.log("dialog", dialog.name);
  thenStandalone(app.pid, false);
  await wait(300);
  if (/xdg-desktop-portal-gtk/i.test(dialog.name)) {
    const transient = execFileSync("xprop", ["-id", dialog.id, "WM_TRANSIENT_FOR"], { encoding: "utf8" });
    const parent = /0x[\da-f]+/i.exec(transient)?.[0];
    assert.ok(parent, "Portal dialog has no parent: " + transient);
    assert.equal(Number(xdo("getwindowpid", parent)), app.pid, "dialog not owned by this board");
  }
  const key = shortcut => {
    assert.equal(active()?.id, dialog.id);
    xdo("key", "--clearmodifiers", "--delay", "85", shortcut);
  };
  if (action === "CANCEL") {
    key("Escape");
  } else {
    const [operation, path] = action.split("\t");
    assert.equal(operation, "PICK");
    assert.equal(dirname(path), tmpdir());
    key("ctrl+l");
    await wait(150);
    key("ctrl+a");
    execFileSync("xsel", ["--clipboard", "--input"], { input: path, timeout: 3000 });
    key("ctrl+v");
    await wait(240);
    key("Return");
  }
  await until("chooser close", () => active()?.id !== dialog.id);
}

async function transfer() {
  const wm = spawn("xfwm4", ["--compositor=off"], { stdio: ["ignore", "ignore", "inherit"] });
  const stopped = once(wm, "exit");
  try {
    await wait(750);
    assert.equal(wm.exitCode, null);
    const root = tmpdir();
    const input = join(root, "核對 #1.bin");
    const archive = join(root, "轉交 #1.json");
    const output = join(root, "結果 #1.bin");
    const bytes = Buffer.from([0, 13, 10, 255, 16]);
    writeFileSync(input, bytes, { flag: "wx" });
    let original;
    for (const step of ["source", "target"]) {
      const app = spawn(program, ["picker-" + step, root], { stdio: ["ignore", "pipe", "inherit"] });
      const closed = once(app, "close");
      const lines = [];
      try {
        for await (const line of createInterface({ input: app.stdout })) {
          lines.push(line);
          if (line.startsWith("PICK\t") || line === "CANCEL") await select(line, app);
        }
        assert.deepEqual(await closed, [0, null]);
      } finally {
        if (app.exitCode === null && !app.signalCode) app.kill();
      }
      if (step === "source") {
        assert.deepEqual(lines, ["PICK\t" + input, "PICK\t" + archive, "CANCEL", "PASS DT-09 source"]);
        assert.deepEqual(readFileSync(input), bytes);
        unlinkSync(input); // Only the package is available to the target process.
        original = readFileSync(archive);
        const report = JSON.parse(original);
        assert.equal(report.manifest.cutoff_seq, 3);
        assert.equal(report.manifest.counts.blobs, 1);
        assert.ok(!existsSync(output));
      } else {
        assert.deepEqual(lines, ["PICK\t" + archive, "PICK\t" + archive, "PICK\t" + output, "PASS DT-09 restored"]);
        assert.ok(!existsSync(input));
        assert.deepEqual(readFileSync(archive), original);
        assert.deepEqual(readFileSync(output), bytes);
      }
    }
    console.log("PASS DT-09 OS file picker, export, cancel, preflight, restore and save verified bytes");
  } finally {
    wm.kill();
    await Promise.race([stopped, wait(2000, undefined, { ref: false })]);
  }
}
