// Linux DT-01/02/06/07/11. Check the compositor protocol as well as the in-app assertions.
// A decorated window has several wl_surfaces. Only xdg_toplevel content counts.
import assert from "node:assert/strict";
import { execFileSync, spawn, spawnSync } from "node:child_process";
import { once } from "node:events";
import { existsSync, mkdtempSync, realpathSync, rmSync } from "node:fs";
import { join } from "node:path";
import { setTimeout as wait } from "node:timers/promises";

const [directory, ...extra] = process.argv.slice(2);
if (!directory || extra.length || process.platform !== "linux") {
  throw new Error("Usage: node wayland-linux.mjs <directory with compiled Rust desktop examples>");
}
const programs = realpathSync(directory);
const version = execFileSync("weston", ["--version"], { encoding: "utf8" }).trim();
console.log(version);

// libwayland uses @ or # in object IDs. IDs can be reused only after release.
function thenDisplayed(trace, expected, simultaneous) {
  const surfaces = new Map();
  const roles = new Map();
  const windows = new Map();
  let closed = 0, maximum = 0;
  for (const line of trace.split("\n")) {
    const role = /\.get_xdg_surface\(new id xdg_surface[#@](\d+), wl_surface[#@](\d+)\)/.exec(line);
    if (role) roles.set(role[1], role[2]);
    const opened = /xdg_surface[#@](\d+)\.get_toplevel\(new id xdg_toplevel[#@](\d+)\)/.exec(line);
    if (opened) {
      const surface = roles.get(opened[1]);
      assert.ok(surface && !surfaces.has(surface) && !windows.has(opened[2]), line);
      const state = { surface, configured: false, buffer: false, displayed: false };
      windows.set(opened[2], state);
      surfaces.set(surface, state);
      maximum = Math.max(maximum, windows.size);
    }
    const event = /xdg_toplevel[#@](\d+)\.(configure|destroy)\(/.exec(line);
    if (event) {
      const state = windows.get(event[1]);
      assert.ok(state, line);
      if (event[2] === "configure") state.configured = true;
      else {
        assert.ok(state.displayed, "toplevel closed before its first buffer commit " + line);
        surfaces.delete(state.surface);
        windows.delete(event[1]);
        closed++;
      }
    }
    const draw = /wl_surface[#@](\d+)\.(attach|commit)\(/.exec(line);
    const state = draw && surfaces.get(draw[1]);
    if (!state) continue;
    if (draw[2] === "attach") state.buffer = /\.attach\(wl_buffer[#@]\d+/.test(line);
    if (draw[2] === "commit" && state.configured && state.buffer) state.displayed = true;
  }
  assert.equal(maximum, simultaneous, "unexpected number of concurrent native toplevels");
  assert.equal(closed, expected);
  assert.equal(windows.size, 0);
}

function exercise(env, example, expected, ...args) {
  const result = spawnSync(join(programs, example), args, {
    env: { ...env, WAYLAND_DEBUG: "client" }, encoding: "utf8", timeout: 90000, maxBuffer: 32 * 1024 * 1024,
  });
  if (result.error) throw result.error;
  assert.equal(result.status, 0, result.signal ?? result.stderr.slice(-2400));
  if (args.length) {
    assert.match(result.stdout, /finished --workspace cycles=32/);
    assert.equal(result.stdout.match(/^cycle=\d+ fds=\d+$/gm)?.length, 32);
  } else {
    assert.match(result.stdout, /^PASS /m);
  }
  // DT-07 and DT-11 open consecutive processes. The other journeys must
  // display the main window and a native peer at the same time.
  const sequential = ["selection_window", "usage_check"].includes(example);
  thenDisplayed(result.stderr, expected, sequential ? 1 : 2);
  console.log("PASS", example, expected, "native Wayland windows configured, rendered and closed");
}

// Use a short private path to fit Unix socket limits, even on long CI paths.
const root = mkdtempSync("/tmp/board-wl-");
const socket = "board-test";
const env = { ...process.env, HOME: root, XDG_RUNTIME_DIR: root, XDG_CONFIG_HOME: join(root, "config"),
  XDG_CACHE_HOME: join(root, "cache"), XDG_DATA_HOME: join(root, "data"), LIBGL_ALWAYS_SOFTWARE: "1" };
for (const key of ["DISPLAY", "XAUTHORITY", "WAYLAND_DISPLAY", "WAYLAND_SOCKET", "WAYLAND_DEBUG",
  "AT_SPI_BUS_ADDRESS", "DBUS_SESSION_BUS_ADDRESS"]) delete env[key];
const compositor = spawn("weston", ["--no-config", "--backend=headless", "--renderer=pixman",
  "--width=1440", "--height=960", "--idle-time=0", "--socket=" + socket], { env, stdio: "inherit" });
const done = once(compositor, "exit");
try {
  for (let i = 0; i < 200 && !existsSync(join(root, socket)); i++) {
    if (compositor.exitCode !== null || compositor.signalCode) throw new Error("Weston quit during startup");
    await wait(50);
  }
  assert.ok(existsSync(join(root, socket)), "Weston did not open the private socket");
  const test = { ...env, WAYLAND_DISPLAY: socket };
  exercise(test, "window_check", 2);
  // One secondary closes after the conflict, another reopens in its slot.
  exercise(test, "registry_check", 3);
  exercise(test, "selection_window", 2);
  exercise(test, "usage_check", 7);
  exercise(test, "viewport_lifetime", 33, "--workspace", "32");
  assert.equal(compositor.exitCode, null);
} finally {
  if (compositor.exitCode === null && !compositor.signalCode) compositor.kill("SIGTERM");
  const guard = setTimeout(() => compositor.kill("SIGKILL"), 4000);
  try {
    await done;
  } finally {
    clearTimeout(guard);
    rmSync(root, { force: true, recursive: true, maxRetries: 3 });
  }
}
