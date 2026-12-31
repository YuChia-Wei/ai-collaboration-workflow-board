// Linux platform adapter for DT-05. Exercise the exported AT-SPI objects of
// the actual app, with a private session bus and display. No in-process hooks.
import assert from "node:assert/strict";
import { execFileSync, spawn, spawnSync } from "node:child_process";
import { once } from "node:events";
import { mkdirSync, mkdtempSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { createInterface } from "node:readline";
import { DatabaseSync } from "node:sqlite";
import { join } from "node:path";
import { setTimeout as wait } from "node:timers/promises";

const [exe, ...flags] = process.argv.slice(2);
const worker = flags.at(-1) === "isolated";
if (worker) flags.pop();
const cycles = flags.at(-2) === "--cycles" ? Number(flags.at(-1)) : 2;
if (flags.at(-2) === "--cycles") flags.splice(-2);
if (!Number.isSafeInteger(cycles) || cycles < 2 || cycles > 1000) {
  throw new Error("--cycles expects 2 to 1000 native secondary windows");
}
const chewing = flags.length === 1 && flags[0] === "--chewing";
const reader = flags.length === 1 && flags[0] === "--orca";
const reactivate = flags.length === 2 && flags[0] === "--reactivate" && flags[1];
if (!exe || process.platform !== "linux" || (flags.length && !chewing && !reader && !reactivate) ||
    (cycles !== 2 && (reader || reactivate))) {
  throw new Error("Usage: node accessibility-linux.mjs <Rust desktop> [[--chewing] [--cycles N]|--orca|--reactivate <viewport_lifetime>]");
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
      "dbus-run-session", "--", process.execPath, import.meta.filename, realpathSync(exe), ...flags, "--cycles", String(cycles), "isolated"],
    { env, stdio: "inherit", timeout: reactivate ? 120000 : 90000 + (cycles - 2) * 15000 });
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
  } else {
    // Winit needs the window manager's root-relative ConfigureNotify to
    // report a move. Leave the helper out of the application's AT-SPI tree.
    const wm = spawn("xfwm4", ["--compositor=off"], {
      env: { ...process.env, NO_AT_BRIDGE: "1" }, stdio: ["ignore", "ignore", "inherit"],
    });
    const stopped = once(wm, "exit");
    try {
      await wait(700);
      assert.equal(wm.exitCode, null);
      if (chewing) await withInputMethod(verify);
      else await verify();
      assert.equal(wm.exitCode, null);
    } finally {
      if (wm.exitCode === null) wm.kill();
      await stopped;
    }
  }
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
    const current = bus(process.env.DBUS_SESSION_BUS_ADDRESS, "call", "org.fcitx.Fcitx5",
      "/controller", "org.fcitx.Fcitx.Controller1", "CurrentUI");
    assert.deepEqual(JSON.parse(current).data, ["classicui"], "Fcitx candidate UI did not load");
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

function coordinates(id) {
  const geometry = x("getwindowgeometry", "--shell", id);
  return ["X", "Y"].map(axis => Number(new RegExp("^" + axis + "=(-?\\d+)$", "m").exec(geometry)[1]));
}

function inputWindows() {
  const windows = spawnSync("xdotool", ["search", "--onlyvisible", "--class", "^fcitx$"],
    { encoding: "utf8", timeout: 5000 });
  if (windows.status === 1 && !windows.stderr && !windows.stdout) return [];
  assert.equal(windows.status, 0, windows.stderr || windows.error?.message);
  return windows.stdout.trim().split("\n");
}

async function compose(checkFocus, until) {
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
    const [left, top, width, height] = checkFocus();
    const candidates = await until(() => {
      const visible = inputWindows();
      return visible.length && visible;
    });
    assert.equal(candidates.length, 1);
    const [px, py] = coordinates(candidates[0]);
    assert.ok(px >= left && px <= left + width && py >= top && py <= top + 2 * height,
      `XIM popup (${px},${py}) detached from name field (${left},${top},${width},${height})`);
    await key(choice);
    await until(() => inputWindows().length === 0);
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
  const enable = value => bus(session, "set-property", ...provider, "org.a11y.Status", "IsEnabled", "b", String(value));
  enable(!reactivate);
  const call = (ref, ...args) => JSON.parse(bus(address, "call", ...ref, ...args)).data[0];
  const children = ref => call(ref, accessible, "GetChildren");
  const roots = ["org.a11y.atspi.Registry", "/org/a11y/atspi/accessible/root"];
  assert.deepEqual(children(roots), []);
  const child = spawn(exe, ["--data-dir", join(process.env.HOME, "workspace")],
    { stdio: ["ignore", "ignore", "pipe"] });
  let diagnostics = "";
  child.stderr.setEncoding("utf8").on("data", text => { diagnostics += text; });
  const end = once(child, "close");
  async function until(test, owner = child) {
    const start = performance.now();
    do {
      assert.equal(owner.exitCode, null);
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
  const exported = app => new Set(execFileSync("busctl",
    ["--address=" + address, "--timeout=4", "--list", "tree", app[0]],
    { encoding: "utf8", timeout: 5000 }).trim().split("\n"));

  async function inspectSessions() {
    const executable = realpathSync(reactivate);
    const host = spawn(executable, ["--workspace", "2", "--sessions", "32", "--inspect"]);
    let diagnostics = "";
    host.stderr.setEncoding("utf8").on("data", text => { diagnostics += text; });
    const closed = once(host, "close");
    let runs = 0;
    let releases = 0;
    try {
      for await (const line of createInterface({ input: host.stdout })) {
        if (line === "finished --workspace cycles=2") runs++;
        if (!line.startsWith("session=")) continue;
        const number = ++releases;
        assert.equal(runs, number);
        assert.match(line, new RegExp("^session=" + number + " ui=0 gl=0\\b"));
        // The same process keeps the connection, but every closed window
        // must have disappeared, including objects hidden from GetChildren.
        const app = await until(() => children(roots)[0], host);
        await until(() => {
          const objects = exported(app);
          return objects.has(app[1]) && !children(app).length &&
            ![...objects].some(path => /\/accessible\/\d+\//.test(path));
        }, host);
        host.stdin.write(number + "\n");
      }
      assert.deepEqual(await closed, [0, null]);
      assert.equal(releases, 32);
    } finally {
      if (host.exitCode === null) host.kill();
      // A background AT-SPI failure can leave the UI running with no reader.
      assert.doesNotMatch(diagnostics, /panicked|aborted|InterfaceNotFound/);
    }
  }

  async function verifyActivation(id) {
    // This is the private AT-SPI bus of the test. Keyboard grabs in readers
    // such as Orca rely on Window.Activate, not just a focused node.
    const monitor = spawn("dbus-monitor", ["--address", address,
      "type='signal',interface='org.a11y.atspi.Event.Window',member='Activate'"]);
    const stopped = once(monitor, "close");
    const signals = [];
    const stream = createInterface({ input: monitor.stdout });
    stream.on("line", line => {
      const match = line.match(/path=([^;]+); interface=org\.a11y\.atspi\.Event\.Window; member=Activate/);
      if (match) signals.push(match[1]);
    });
    try {
      await reconnect(id, signals);
      assert.equal(monitor.exitCode, null);
    } finally {
      if (monitor.exitCode === null) monitor.kill();
      await stopped;
    }
  }

  async function reconnect(id, signals) {
    const windows = () => x("search", "--onlyvisible", "--pid", String(child.pid)).split("\n");
    for (const count of [2, 3]) {
      x("windowfocus", "--sync", id);
      x("key", "--clearmodifiers", "ctrl+shift+n");
      await until(() => windows().length === count);
    }
    assert.deepEqual(children(roots), []);
    x("windowfocus", "--sync", id);
    await wait(240);
    for (let round = 0; round < 3; round++) {
      const start = signals.length;
      enable(true);
      const app = await until(() => children(roots)[0]);
      await until(() => children(app).length === 3);
      const frames = children(app);
      assert.equal(new Set(frames.map(f => f[1])).size, 3);
      for (const frame of frames) {
        await until(() => children(frame).length > 3);
        const nodes = tree(frame);
        one(nodes, Role.frame, "Workflow Board · 本機工作區");
        one(nodes, Role.button, "建立產品");
      }
      await until(() => signals.length > start);
      assert.deepEqual(signals.slice(start), [frames[0][1]], "one Window.Activate on connection " + (round + 1));
      if (round < 2) {
        enable(false);
        await until(() => children(roots).length === 0);
        continue;
      }
      const target = frames.at(-1);
      activate(one(tree(target), Role.button, "建立產品"));
      const title = "建立產品 · Workflow Board";
      const editor = await until(() => windows().find(handle => x("getwindowname", handle) === title));
      assert.notEqual(editor, id);
      x("windowfocus", "--sync", editor);
      await wait(240);
      const edited = tree(target);
      focused(one(edited, Role.entry, "產品名稱"));
      assert.equal(windows().filter(handle => x("getwindowname", handle) === title).length, 1);
      activate(one(edited, Role.button, "取消"));
      await until(() => x("getwindowname", editor) === "Workflow Board · 本機工作區");
      for (const handle of windows().filter(handle => handle !== id)) {
        const count = children(app).length;
        x("windowfocus", "--sync", handle);
        x("key", "--clearmodifiers", "ctrl+w");
        await until(() => children(app).length === count - 1);
      }
    }
    stored(null);
    x("windowfocus", "--sync", id);
    x("key", "--clearmodifiers", "ctrl+w");
    assert.deepEqual(await Promise.race([end, wait(4000, "timeout", { ref: false })]), [0, null]);
    stored(null);
  }
  try {
    const id = x("search", "--sync", "--onlyvisible", "--pid", String(child.pid)).split("\n")[0];
    x("windowfocus", "--sync", id);
    if (reactivate) {
      await verifyActivation(id);
      await inspectSessions();
      console.log("PASS AT-SPI late activation, reconnection, three windows and 32 native sessions");
      return;
    }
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
    const extents = node => call(node.ref, "org.a11y.atspi.Component", "GetExtents", "u", "0");
    if (chewing) {
      product = await compose(() => {
        const input = one(tree(frame), Role.entry, "產品名稱");
        focused(input);
        return extents(input);
      }, until);
    } else x("type", "--delay", "30", product);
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
    const rename = one(saved, Role.button, "變更產品名稱");
    focused(rename);
    const initial = extents(rename);
    // Opening a real secondary must publish its own frame on the system bus.
    // The application may reuse a viewport slot after close. An old AT-SPI
    // object must never identify the new window or send actions to it.
    function visible() {
      // While xdotool traverses the X11 window tree the window manager may
      // destroy a decoration or child it has just enumerated. Only poll for
      // a fresh list here. Never repeat an action or infer closure from an error.
      const query = spawnSync("xdotool", ["search", "--onlyvisible", "--pid", String(child.pid)],
        { encoding: "utf8", timeout: 5000 });
      if (query.status === 1 && /BadWindow.*\n.*X_(?:GetWindowAttributes|QueryTree)\b/.test(query.stderr)) return null;
      assert.equal(query.status, 0, query.stderr || query.error?.message);
      return query.stdout.trim().split("\n");
    }
    const paths = new Set([frame[1]]);
    let stale;
    for (let round = 0; round < cycles; round++) {
      activate(one(tree(frame), Role.button, "另開視窗"));
      const peerId = await until(() => visible()?.find(window => window !== id));
      x("windowfocus", "--sync", peerId);
      const other = await until(() => children(app).find(child => child[1] !== frame[1]));
      assert.equal(children(app).length, 2);
      assert.ok(!paths.has(other[1]), "stale AT-SPI object after reopening");
      paths.add(other[1]);
      await until(() => x("getwindowname", peerId) === caption);
      await wait(300);
      const peer = tree(other);
      one(peer, Role.frame, caption);
      const change = one(peer, Role.button, "變更產品名稱");
      assert.notDeepEqual(change.ref, rename.ref);
      const bounds = extents(change);
      assert.ok(bounds[2] > 0 && bounds[3] > 0);
      const position = () => coordinates(peerId);
      // The WM's decoration offsets differ between installations. Compare
      // actual pixel deltas, including an exact 70 by 40 pixel second move.
      const [left, top] = position();
      const startX = left > 145 ? 40 : 226;
      x("windowmove", "--sync", peerId, String(startX), "65");
      // windowmove --sync can return while xfwm4 still exposes the old
      // position. Poll the result, without repeating the move itself.
      await until(() => position()[0] !== left);
      const [x1, y1] = position();
      assert.ok(Math.abs(x1 - left) >= 70);
      const matches = (dx, dy) => {
        const [x, y, w, h] = extents(change);
        return x === bounds[0] + dx && y === bounds[1] + dy && w === bounds[2] && h === bounds[3];
      };
      async function checkBounds(targetX, targetY) {
        try {
          await until(() => matches(targetX - left, targetY - top));
        } catch (error) {
          console.error("Expected and actual window positions and AT-SPI bounds", {
            from: [left, top], to: [targetX, targetY], current: position(), before: bounds, now: extents(change),
          });
          throw error;
        }
      }
      await checkBounds(x1, y1);
      x("windowmove", "--sync", peerId, String(startX + 70), "105");
      await until(() => {
        const [px, py] = position();
        return px === x1 + 70 && py === y1 + 40;
      });
      await checkBounds(x1 + 70, y1 + 40);
      assert.deepEqual(position(), [x1 + 70, y1 + 40]);
      const objects = exported(app);
      for (const node of [frame, other, change.ref]) assert.ok(objects.has(node[1]));
      if (stale) {
        const result = spawnSync("busctl", ["--address=" + address, "--timeout=3", "call",
          ...stale, "org.a11y.atspi.Action", "DoAction", "i", "0"], { encoding: "utf8", timeout: 4000 });
        assert.equal(result.status, 1);
        assert.match(result.stderr, /Unknown object/i);
        assert.equal(x("getwindowname", peerId), caption);
      }
      stale = change.ref;
      activate(change);
      const title = "變更產品名稱 · " + code + " · Workflow Board";
      await until(() => x("getwindowname", peerId) === title);
      await wait(240);
      const form = tree(other);
      one(form, Role.frame, title);
      focused(one(form, Role.entry, "產品名稱"));
      assert.equal(x("getwindowname", id), caption);
      one(tree(frame), Role.frame, caption);
      assert.equal(hasFocus(rename), false);
      activate(one(form, Role.button, "取消"));
      await until(() => x("getwindowname", peerId) === caption);
      await wait(240);
      focused(one(tree(other), Role.button, "變更產品名稱"));
      x("key", "--clearmodifiers", "ctrl+w");
      await until(() => children(app).length === 1 && visible()?.length === 1);
      assert.deepEqual(await until(visible), [id]);
      assert.deepEqual(children(app), [frame]);
      await until(() => {
        const objects = exported(app);
        return objects.has(frame[1]) && [other, change.ref, ...form.map(node => node.ref)]
          .every(ref => !objects.has(ref[1]));
      });
      x("windowfocus", "--sync", id);
      stored(product);
    }
    console.log("PASS AT-SPI secondary windows, geometry, actions, focus, close and slot reuse", cycles);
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
    if (chewing) console.log("PASS XIM Chewing popup, cancellation and 你好 commit before storage");
    console.log("PASS native AT-SPI window, action, focus, validation, keyboard save, product identity, contrast and zoom");
  } finally {
    if (child.exitCode === null) child.kill();
    assert.doesNotMatch(diagnostics, /panicked|aborted|InterfaceNotFound/);
  }
}
