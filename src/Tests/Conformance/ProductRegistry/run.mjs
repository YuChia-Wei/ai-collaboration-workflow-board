import assert from "node:assert/strict";
import { randomBytes } from "node:crypto";
import { mkdir, mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { launchApi } from "../../../Tooling/Local/run.mjs";
import { selectedApi } from "../api-target.mjs";
import { checkRegistry, checkReadOnlyRegistry } from "./http.mjs";

const apiExecutable = selectedApi();
const scratch = resolve(process.env.BOARD_TEST_SCRATCH || process.env.BOARD_BROWSER_SCRATCH || tmpdir());
await mkdir(scratch, { recursive: true });
const directory = await mkdtemp(join(scratch, "registry-api-"));
let stop;

async function start(access = "Planner") {
  await stop?.();
  const key = randomBytes(32).toString("hex");
  const shutdown = new AbortController();
  const api = launchApi({
    apiExecutable, database: join(directory, "board.sqlite"), signal: shutdown.signal,
    env: {
      Board__GatewayKey: key, Board__Access: access, Board__ContainerNetwork: "false",
      Logging__LogLevel__Default: "Warning", "Logging__LogLevel__Microsoft.Hosting.Lifetime": "Information",
    },
  });
  stop = async () => {
    shutdown.abort();
    await Promise.allSettled([api.exited]);
  };
  const url = await api.address;
  for (const headers of [{}, { "X-Board-Gateway-Key": randomBytes(32).toString("hex") }]) {
    const denied = await fetch(url + "/api/local/products", {
      headers, redirect: "error", signal: AbortSignal.timeout(15000),
    });
    await denied.body?.cancel();
    assert.equal(denied.status, 403, "the backend must reject a missing or incorrect gateway credential");
  }
  return { url, headers: { "X-Board-Gateway-Key": key } };
}

try {
  await checkRegistry(start);
  await checkReadOnlyRegistry(await start("ReadOnly"));
} finally {
  await stop?.();
  await rm(directory, { recursive: true, force: true });
}
