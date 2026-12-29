import assert from "node:assert/strict";
import { execFile } from "node:child_process";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";
import { assessAllocations } from "./measurements.mjs";

const executable = fileURLToPath(new URL("./Board.Performance/bin/Release/net10.0/Board.Performance.dll", import.meta.url));
const prefix = "BoardMemory/1 ";

// Private redirected streams of these child processes only. Each window has exactly one outstanding request.
export function attach(child, lines) {
  let pending;
  function finish(error, value) {
    if (!pending) return;
    clearTimeout(pending.timer);
    if (error) pending.reject(error);
    else pending.resolve(value);
    pending = undefined;
  }
  child.stdin.on("error", finish);
  lines.once("close", () => finish(new Error("Memory probe closed")));
  lines.on("line", line => {
    if (!line.startsWith(prefix)) return;
    try {
      finish(null, JSON.parse(line.slice(prefix.length)));
    } catch (error) {
      finish(error);
    }
  });
  return command => new Promise((resolve, reject) => {
    assert.ok(!pending && child.stdin.writable, "Memory probe unavailable or busy");
    const timer = setTimeout(() => finish(new Error("Memory probe timeout")), 10000);
    pending = { timer, resolve, reject };
    child.stdin.write(command);
  });
}

export const probe = { attach, env: { DOTNET_STARTUP_HOOKS: executable } };

export async function readServices({ api, gateway }, command) {
  const [backend, proxy] = await Promise.all([api(command), gateway(command)]);
  if (command === "B") assert.ok(backend.begun && proxy.begun, "Missing memory window");
  if (command === "H") {
    for (const service of [backend, proxy]) {
      assert.ok(Number.isSafeInteger(service.liveBytes) && service.liveBytes > 0, "Missing live heap");
      assert.ok(Number.isSafeInteger(service.workingSetBytes) && service.workingSetBytes > 0, "Missing working set");
      assert.ok(service.runtime && typeof service.serverGC === "boolean", "Missing runtime details");
    }
  }
  return { api: backend, gateway: proxy };
}

export async function allocationChecks(folder) {
  const { stdout } = await promisify(execFile)("dotnet", [executable, join(folder, "allocations.sqlite")], {
    env: { ...process.env, DOTNET_TieredCompilation: "0" }, windowsHide: true, timeout: 60000,
  });
  const report = JSON.parse(stdout);
  return { ...report, tieredCompilation: false, ...assessAllocations(report) };
}
