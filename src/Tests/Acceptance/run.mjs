import { spawnSync } from "node:child_process";
import { mkdir, mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { selectedApi } from "../Conformance/api-target.mjs";

// Keep each script's data, permissions and environment in its own process.
const api = selectedApi();
const args = api ? ["--api", api] : [];
const scripts = [
  "../Conformance/ProductRegistry/run.mjs",
  "Board/smoke.mjs",
  "Board/mcp-http.mjs",
  "ProductRegistry/registry.mjs",
  "ProductBacklog/backlog.mjs",
  "ProductBacklog/browser.mjs",
  "ProductBacklog/status-board.mjs",
  "ProductBacklog/calendar-browser.mjs",
  "Delivery/browser.mjs",
  "WorkflowCollaboration/browser.mjs",
  "WorkRecords/gateway.mjs",
  "SourceArchive/browser.mjs",
  "Board/clients.mjs",
  "Board/core.mjs",
  "Board/service-integration.mjs",
];
const referenceOnly = new Set(["Board/mcp-http.mjs", "WorkRecords/gateway.mjs"]);
if (api) console.log("Outside the interchangeable API suite (.NET SQLite schema):", ...referenceOnly);
const selected = scripts.filter(script => !api || !referenceOnly.has(script));
const scratch = resolve(process.env.BOARD_BROWSER_SCRATCH || process.env.BOARD_TEST_SCRATCH || tmpdir());
await mkdir(scratch, { recursive: true });
const suite = await mkdtemp(join(scratch, "acceptance-"));
try {
  const env = { ...process.env, BOARD_BROWSER_SCRATCH: suite, BOARD_TEST_SCRATCH: process.env.BOARD_TEST_SCRATCH || suite };
  for (const script of selected) {
    const file = fileURLToPath(new URL(script, import.meta.url));
    const result = spawnSync(process.execPath, [file, ...args], { env, stdio: "inherit", windowsHide: true });
    if (result.error) throw result.error;
    if (result.status !== 0) throw new Error(`${script} failed (${result.signal ?? result.status})`);
  }
} finally {
  await rm(suite, { recursive: true, force: true, maxRetries: 3 });
}
console.log(`PASS ${selected.length} acceptance scripts (${api ? "interchangeable API" : ".NET reference"})`);
