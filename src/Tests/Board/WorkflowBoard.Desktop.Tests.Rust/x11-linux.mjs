// XTEST helpers for the isolated Xvfb acceptance processes.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { readFileSync, readlinkSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { setTimeout as wait } from "node:timers/promises";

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

function visible(pid) {
  try { return xdo("search", "--onlyvisible", "--pid", String(pid)).split("\n"); }
  catch (e) { if (e.status !== 1) throw e; }
  return [];
}

function thenStandalone(pid, offline) {
  if (offline) {
    assert.notEqual(readlinkSync("/proc/self/ns/net"), readlinkSync("/proc/" + pid + "/ns/net"));
    assert.notEqual(readlinkSync("/proc/self/ns/pid"), readlinkSync("/proc/" + pid + "/ns/pid"));
    const network = readFileSync("/proc/" + pid + "/net/dev", "utf8");
    assert.deepEqual(network.trim().split("\n").slice(2).map(row => row.split(":")[0].trim()), ["lo"]);
  }
  const status = readFileSync("/proc/" + pid + "/maps", "utf8");
  assert.doesNotMatch(status, /lib(coreclr|hostfxr|hostpolicy|node)\./i);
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


export { xdo, until, visible, thenStandalone };
