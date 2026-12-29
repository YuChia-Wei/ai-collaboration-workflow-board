// Linux platform adapter for DT-05. Exercise the exported AT-SPI objects of
// the actual app, with a private session bus and display. No in-process hooks.
import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import { once } from "node:events";
import { mkdirSync, mkdtempSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { DatabaseSync } from "node:sqlite";
import { join } from "node:path";
import { setTimeout as wait } from "node:timers/promises";

const [exe, ...flags] = process.argv.slice(2);
const worker = flags.at(-1) === "isolated";
if (worker) flags.pop();
const chewing = flags.length === 1 && flags[0] === "--chewing";
const reader = flags.length === 1 && flags[0] === "--orca";
if (!exe || process.platform !== "linux" || (flags.length && !chewing && !reader)) {
  throw new Error("Usage: node accessibility-linux.mjs <Rust desktop> [--chewing|--orca]");
}
const Role = { frame: 23, button: 43, status: 54, entry: 79, notification: 101 };
const accessible = "org.a11y.atspi.Accessible";

if (!worker) {
  const root = mkdtempSync(join(tmpdir(), "board-atspi-"));
  try {
    const env = { ...process.env, HOME: root, XDG_RUNTIME_DIR: root, GSETTINGS_BACKEND: "memory",
      LIBGL_ALWAYS_SOFTWARE: "1", XDG_CONFIG_HOME: join(root, "config"), XDG_DATA_HOME: join(root, "data"),
      XDG_CACHE_HOME: join(root, "cache"), LC_ALL: "C.UTF-8", XMODIFIERS: chewing ? "@im=fcitx" : "@im=none" };
    for (const name of ["WAYLAND_DISPLAY", "AT_SPI_BUS_ADDRESS", "DBUS_SESSION_BUS_ADDRESS"]) delete env[name];
    execFileSync("xvfb-run", ["-a", "-s", "-screen 0 1440x960x24 -nolisten tcp",
      "dbus-run-session", "--", process.execPath, import.meta.filename, realpathSync(exe), ...flags, "isolated"],
    { env, stdio: "inherit", timeout: 60000 });
  } finally {
    rmSync(root, { recursive: true, force: true, maxRetries: 3 });
  }
} else {
  assert.match(process.env.XAUTHORITY, /xvfb-run\./);
  assert.ok(process.env.HOME.startsWith(join(tmpdir(), "board-atspi-")));
  assert.equal(process.env.HOME, process.env.XDG_RUNTIME_DIR);
  assert.equal(process.env.GSETTINGS_BACKEND, "memory");
  if (reader) {
    const { exerciseReader } = await import("./screen-reader-linux.mjs");
    await exerciseReader(exe, stored);
  } else if (chewing) await withInputMethod(verify);
  else await verify();
}

function bus(address, ...args) {
  return execFileSync("busctl", ["--address=" + address, "--timeout=3", "--json=short", ...args],
    { encoding: "utf8", timeout: 4000 }).trim();
}

function x(...args) {
  return execFileSync("xdotool", args, { encoding: "utf8", timeout: 5000 }).trim();
}

function remote(...args) {
  return execFileSync("fcitx5-remote", args, { encoding: "utf8", timeout: 3000 }).trim();
}

async function withInputMethod(run) {
  const config = join(process.env.XDG_CONFIG_HOME, "fcitx5");
  mkdirSync(config, { recursive: true });
  writeFileSync(join(config, "profile"), [
    "[Groups/0]", "Name=Test", "Default Layout=us", "DefaultIM=chewing", "",
    "[Groups/0/Items/0]", "Name=keyboard-us", "Layout=", "",
    "[Groups/0/Items/1]", "Name=chewing", "Layout=", "", "[GroupOrder]", "0=Test", "",
  ].join("\n"), { flag: "wx" });
  const server = spawn("fcitx5", ["-D", "--disable", "all", "--enable", "xcb,xim,dbus,keyboard,chewing,classicui"],
    { stdio: ["ignore", "ignore", "inherit"] });
  const end = once(server, "exit");
  try {
    await wait(800);
    assert.equal(server.exitCode, null);
    await run();
  } finally {
    try {
      if (server.exitCode === null) remote("-e");
      assert.deepEqual(await Promise.race([end, wait(4000, "timeout", { ref: false })]), [0, null]);
    } finally {
      if (server.exitCode === null) server.kill();
    }
  }
}

function stored(name) {
  const db = new DatabaseSync(join(process.env.HOME, "workspace/desktop-rust.sqlite"), { readOnly: true });
  try {
    db.exec("PRAGMA busy_timeout=1000");
    const products = db.prepare("SELECT name,revision FROM products").all().map(row => ({ ...row }));
    assert.deepEqual(products, name ? [{ name, revision: 1 }] : []);
    for (const [table, count] of [["desktop_intents", 0], ["registry_operations", products.length]]) {
      assert.equal(db.prepare("SELECT count(*) AS n FROM " + table).get().n, count);
    }
  } finally {
    db.close();
  }
}

async function compose(checkFocus) {
  const key = async (...keys) => {
    x("key", "--clearmodifiers", "--delay", "110", ...keys);
    await wait(180);
  };
  // The X11 input context can be recreated on the first physical key following
  // an AT-SPI action. Send the actual shortcut to the focused window.
  remote("-c");
  await key("ctrl+space");
  await wait(300);
  assert.equal(remote(), "2");
  assert.equal(remote("-n"), "chewing");
  for (const choice of ["Escape", "Return"]) {
    await key("s", "u", "3", "c", "l", "3"); // ㄋㄧˇ ㄏㄠˇ
    stored(null);
    await key(choice);
    checkFocus();
    stored(null);
  }
  return "你好";
}

async function verify() {
  const session = process.env.DBUS_SESSION_BUS_ADDRESS;
  assert.ok(session);
  const provider = ["org.a11y.Bus", "/org/a11y/bus"];
  const address = JSON.parse(bus(session, "call", ...provider, "org.a11y.Bus", "GetAddress")).data[0];
  bus(session, "set-property", ...provider, "org.a11y.Status", "IsEnabled", "b", "true");
  const call = (ref, ...args) => JSON.parse(bus(address, "call", ...ref, ...args)).data[0];
  const children = ref => call(ref, accessible, "GetChildren");
  const roots = ["org.a11y.atspi.Registry", "/org/a11y/atspi/accessible/root"];
  assert.deepEqual(children(roots), []);
  const child = spawn(exe, ["--data-dir", join(process.env.HOME, "workspace")],
    { stdio: ["ignore", "ignore", "inherit"] });
  const end = once(child, "exit");
  async function until(test) {
    const start = performance.now();
    do {
      assert.equal(child.exitCode, null);
      const value = test();
      if (value) return value;
      await wait(70);
    } while (performance.now() - start < 7000);
    throw new Error("Timed out waiting for " + test);
  }
  function tree(ref) {
    const props = call(ref, "org.freedesktop.DBus.Properties", "GetAll", "s", accessible);
    const role = call(ref, accessible, "GetRole");
    const node = { ref, role, name: props.Name.data, description: props.Description.data };
    return [node, ...(props.ChildCount.data ? children(ref).flatMap(tree) : [])];
  }
  function one(nodes, role, name) {
    const matching = nodes.filter(n => n.role === role && n.name === name);
    if (matching.length !== 1) console.error("Accessible objects", nodes.map(n => [n.role,n.name]));
    assert.equal(matching.length, 1, "Expected exactly one " + role + " named " + name);
    return matching[0];
  }
  function hasFocus(node) {
    const [low] = call(node.ref, accessible, "GetState");
    return (low & (1 << 12)) !== 0;
  }
  function focused(node) {
    assert.ok(hasFocus(node), node.name + " must have AT-SPI focus");
  }
  const activate = node => assert.equal(call(node.ref, "org.a11y.atspi.Action", "DoAction", "i", "0"), true);
  try {
    const id = x("search", "--sync", "--onlyvisible", "--pid", String(child.pid)).split("\n")[0];
    x("windowfocus", "--sync", id);
    const app = await until(() => children(roots)[0]);
    const frame = await until(() => children(app)[0]);
    await until(() => children(frame).length > 3);
    await wait(300);
    const controls = tree(frame);
    one(controls, Role.frame, "Workflow Board · 本機工作區");
    const search = one(controls, Role.entry, "搜尋產品名稱或識別碼");
    assert.match(search.description, /Enter/);
    activate(one(controls, Role.button, "建立產品"));
    await wait(300);
    const form = tree(frame);
    one(form, Role.frame, "建立產品 · Workflow Board");
    assert.equal(x("getwindowname", id), "建立產品 · Workflow Board");
    const name = one(form, Role.entry, "產品名稱");
    focused(name);
    assert.match(name.description, /160.*Enter/);
    activate(one(form, Role.button, "儲存"));
    await wait(400);
    const invalid = tree(frame);
    const error = "產品名稱須為 1 至 160 個字元。";
    one(invalid, Role.frame, "請核對 · 建立產品 · Workflow Board");
    one(invalid, Role.notification, error);
    assert.equal(invalid.filter(n => n.name === error).length, 1, "duplicate validation announcement");
    const field = one(invalid, Role.entry, "產品名稱");
    focused(field);
    assert.match(field.description, /160/);
    assert.equal(field.description, name.description, "do not read an alert as another field description");
    let product = "Clinic";
    if (chewing) product = await compose(() => focused(one(tree(frame), Role.entry, "產品名稱")));
    else x("type", "--delay", "30", product);
    x("key", "--clearmodifiers", "ctrl+Return");
    await wait(550);
    const saved = tree(frame);
    const caption = x("getwindowname", id);
    one(saved, Role.frame, caption);
    assert.ok(caption.startsWith(product + " · "));
    const code = / · ([a-f0-9]{8}…[a-f0-9]{4}) · Workflow Board$/.exec(caption)?.[1];
    assert.ok(code);
    one(saved, Role.button, product + "\n" + code);
    one(saved, Role.status, "已確認操作 · 登錄修訂 1");
    assert.ok(saved.some(n => n.role === Role.button && n.name.startsWith(product + "\n") &&
      n.description.includes(product) && /[a-f0-9-]{36}/.test(n.description)));
    assert.ok(!saved.some(n => n.name === error));
    stored(product);
    const extents = node => call(node.ref, "org.a11y.atspi.Component", "GetExtents", "u", "0");
    const rename = one(saved, Role.button, "變更產品名稱");
    focused(rename);
    const initial = extents(rename);
    x("key", "--clearmodifiers", "ctrl+shift+h");
    await wait(200);
    one(tree(frame), Role.button, "標準對比");
    x("windowsize", "--sync", id, "760", "510");
    for (let i = 0; i < 5; i++) {
      x("key", "--clearmodifiers", "ctrl+plus");
      await wait(100);
    }
    const zoomed = tree(frame);
    one(zoomed, Role.button, "產品清單");
    const larger = extents(one(zoomed, Role.button, "變更產品名稱"));
    assert.ok(larger[2] > 1.2 * initial[2] && larger[3] > 1.2 * initial[3], JSON.stringify({ initial, larger }));
    activate(one(zoomed, Role.button, "標準對比"));
    await wait(200);
    one(tree(frame), Role.button, "高對比");
    // Send each key exactly once. Wait for its effect, without replaying the action.
    async function press(key, title, role, label) {
      x("key", "--clearmodifiers", key);
      await wait(240);
      const nodes = await until(() => {
        if (x("getwindowname", id) !== title) return false;
        const snapshot = tree(frame);
        const control = snapshot.find(n => n.role === role && n.name === label);
        return control && hasFocus(control) && snapshot;
      });
      focused(one(nodes, role, label));
      return nodes;
    }
    const picker = "產品清單 · Workflow Board";
    await press("ctrl+f", picker, Role.entry, "搜尋產品名稱或識別碼");
    await press("Down", picker, Role.button, product + "\n" + code);
    await press("Return", caption, Role.button, "變更產品名稱");
    const editTitle = "變更產品名稱 · " + code + " · Workflow Board";
    const edit = await press("F2", editTitle, Role.entry, "產品名稱");
    one(edit, Role.frame, editTitle);
    if (!chewing) {
      x("type", "--delay", "30", "Draft");
      assert.equal(x("getwindowname", id), editTitle);
    }
    const cancelled = await press("Escape", caption, Role.button, "變更產品名稱");
    one(cancelled, Role.frame, caption);
    assert.equal(x("getwindowname", id), caption);
    stored(product);
    x("key", "--clearmodifiers", "ctrl+w");
    assert.deepEqual(await Promise.race([end, wait(4000, "timeout", { ref: false })]), [0, null]);
    stored(product);
    if (chewing) console.log("PASS XIM Chewing cancellation and 你好 commit before storage");
    console.log("PASS native AT-SPI window, action, focus, validation, keyboard save, product identity, contrast and zoom");
  } finally {
    if (child.exitCode === null) child.kill();
  }
}
