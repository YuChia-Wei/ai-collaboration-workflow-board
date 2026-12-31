import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";

// Linux procfs reports ticks for the whole process, including its threads.
// Keep per-service observations separate. Do not silently use the test client's RSS.
export function linuxSnapshot(status, stat, hz) {
  const kib = name => {
    const value = Number(new RegExp("^" + name + ":\\s+(\\d+) kB$", "m").exec(status)?.[1]);
    assert.ok(Number.isSafeInteger(value) && value > 0, "Missing " + name);
    return value * 1024;
  };
  const fields = stat.slice(stat.lastIndexOf(")") + 2).split(" ");
  const ticks = Number(fields[11]) + Number(fields[12]); // fields 14 and 15, utime and stime
  assert.ok(Number.isSafeInteger(ticks) && ticks >= 0 && Number.isInteger(hz) && hz > 0);
  const rssBytes = kib("VmRSS");
  const peakBytes = kib("VmHWM");
  return { rssBytes, peakBytes, cpuMs: ticks * 1000 / hz };
}

let hz;
export function snapshot(pids) {
  if (process.platform !== "linux") return null;
  hz ??= Number(execFileSync("getconf", ["CLK_TCK"], { encoding: "utf8" }));
  return Object.fromEntries(Object.entries(pids).map(([service, pid]) => {
    const read = name => readFileSync(`/proc/${pid}/${name}`, "utf8");
    return [service, linuxSnapshot(read("status"), read("stat"), hz)];
  }));
}
