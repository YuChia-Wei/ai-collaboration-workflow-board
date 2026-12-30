// Instrumented memory rerun of the existing PF workloads. Never instrument
// the production Rust binary or feed these intervals into the timing report.
import assert from "node:assert/strict";
import { randomBytes } from "node:crypto";
import { mkdir, mkdtemp, rm } from "node:fs/promises";
import { distinctExecutables } from "../Conformance/api-target.mjs";
import { availableParallelism, cpus, release, tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { parseArgs } from "node:util";
import { launchApi, startBoard } from "../../Tooling/Local/run.mjs";
import { columns, verifyHttpMemory } from "./allocation-report.mjs";
import { seed } from "./fixture.mjs";
import { client, measure, profile, repeatReads } from "./http.mjs";
import { attach, probe } from "./managed.mjs";
import { workloads } from "./workloads.mjs";

const { values } = parseArgs({ options: {
  api: { type: "string", multiple: true }, dotnet: { type: "boolean" }, gateway: { type: "boolean" },
  retention: { type: "boolean" }, rounds: { type: "string", default: "1" }, scratch: { type: "string", default: tmpdir() },
} });
assert.equal(process.env.npm_config_api, undefined, "Run the Node entry point directly");
assert.ok(values.api?.length === 1 && values.api[0].trim(), "Use --api with the Rust api-allocations example");
const [apiExecutable] = distinctExecutables(values.api[0]);
const rounds = Number(values.rounds);
assert.ok(Number.isSafeInteger(rounds) && rounds > 0, "Supply a positive number of rounds");
for (const key of Object.keys(process.env)) {
  if (/^Board__|^DOTNET_STARTUP_HOOKS$/i.test(key)) delete process.env[key];
}
process.env.Board__Access = "Planner";
process.env.Board__ContainerNetwork = "false";
process.env.Logging__LogLevel__Default = "Warning";

async function run(round, key, database, reads = false) {
  const rust = key === "api";
  console.error(reads ? "Retention" : "Allocation", round, key, values.gateway ? "YARP" : "direct");
  const shutdown = new AbortController();
  const abort = () => shutdown.abort();
  process.once("SIGINT", abort);
  process.once("SIGTERM", abort);
  const startup = setTimeout(abort, 30000);
  let stop;
  try {
    const options = { database, configuration: "Release", ...rust ?
      { apiExecutable, standaloneMonitor: attach } : { probe } };
    let url, headers, monitors;
    if (values.gateway) {
      ({ url, monitors, stop } = await startBoard({
        ...options, port: 0, shutdown, gatewayProbe: probe,
      }));
    } else {
      const secret = randomBytes(32).toString("hex");
      const api = launchApi({ ...options, signal: shutdown.signal,
        env: { Board__GatewayKey: secret, "Logging__LogLevel__Microsoft.Hosting.Lifetime": "Information" } });
      stop = async () => { shutdown.abort(); await Promise.allSettled([api.exited]); };
      url = await api.address;
      headers = { "X-Board-Gateway-Key": secret };
      monitors = { api: api.monitor };
    }
    clearTimeout(startup);
    const entries = Object.entries(monitors);
    const observe = async command => {
      const values = await Promise.all(entries.map(async ([name, monitor]) => {
        const point = await monitor(command);
        if (command === "B") assert.equal(point.begun, true);
        if (command === "H" && rust && name === "api") {
          assert.equal(point.instrument, "stats_alloc::System");
          assert.equal(point.configuration, "Release");
          assert.ok(point.platform, "Use the current api-allocations example");
        }
        return [name, point];
      }));
      return Object.fromEntries(values);
    };
    const initial = await observe("H");
    await observe("B");
    const empty = await observe("E");
    const services = Object.fromEntries(entries.map(([service]) =>
      [service, { initial: initial[service], empty: empty[service] }]));
    const send = client(url, undefined, headers);
    const scenarios = workloads(await seed(send), send);
    if (reads) return { services, ...await repeatReads(url, scenarios, () => observe("H"), headers) };
    const operations = {};
    for (const [name, scenario] of Object.entries(scenarios)) {
      operations[name] = columns(await measure(url, scenario, { observe, headers }), services);
    }
    return { round, key, services, operations };
  } finally {
    clearTimeout(startup);
    await stop?.();
    process.off("SIGINT", abort);
    process.off("SIGTERM", abort);
  }
}

const scratch = resolve(values.scratch);
await mkdir(scratch, { recursive: true });
const root = await mkdtemp(join(scratch, "http-allocations-"));
const runs = [];
const keys = values.dotnet ? ["reference", "api"] : ["api"];
try {
  for (let round = 1; round <= rounds; round++) {
    for (const key of round % 2 ? keys : keys.toReversed()) {
      const base = join(root, round + "-" + key);
      const result = await run(round, key, base + ".sqlite");
      if (values.retention) result.retention = await run(round, key, base + "-reads.sqlite", true);
      verifyHttpMemory(result, values.gateway);
      runs.push(result);
    }
  }
} finally {
  await rm(root, { recursive: true, force: true, maxRetries: 3 });
}
console.log(JSON.stringify({ mode: values.gateway ? "gateway-allocations" : "direct-allocations",
  profile, runtime: { node: process.version, platform: process.platform, os: release(),
    arch: process.arch, cpu: cpus()[0]?.model, parallelism: availableParallelism() }, runs }));
