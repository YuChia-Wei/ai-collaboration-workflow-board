// Exercise the Web client's actual reminder projection against either local server.
import assert from "node:assert/strict";
import { randomBytes } from "node:crypto";
import { mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { closureReminders } from "../../../Frontend/Web/src/delivery/closureReminders.js";
import { launchApi } from "../../../Tooling/Local/run.mjs";
import { selectedApi } from "../api-target.mjs";
import fixture from "./closure-reminders.json" with { type: "json" };

const apiExecutable = selectedApi();
assert.ok(apiExecutable, "Supply one --api executable");
assert.equal(fixture.scenario, "delivery/closure-reminders/v1");
for (const name of Object.keys(process.env)) if (/^Board__/i.test(name)) delete process.env[name];
const { productId, create, steps } = fixture;
const scratch = await mkdtemp(join(tmpdir(), "delivery-"));
let stop;

async function start(access) {
  const key = randomBytes(32).toString("hex");
  const shutdown = new AbortController();
  const api = launchApi({
    apiExecutable, database: join(scratch, "board.sqlite"), signal: shutdown.signal,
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
  return async (path, data) => {
    const response = await fetch(url + "/api/local/products/" + productId + path, {
      method: data ? "PUT" : "GET", redirect: "error", signal: AbortSignal.timeout(15000),
      headers: { "X-Board-Gateway-Key": key, ...data && { "Content-Type": "application/json" } },
      body: JSON.stringify(data),
    });
    const body = await response.json();
    assert.equal(response.status, 200, path + " " + JSON.stringify(body));
    return body;
  };
}

async function verify(send, { check, recipient, environment, expected }, revisions) {
  const model = await send("/delivery");
  const backlog = await send("/backlog");
  assert.deepEqual([backlog.revision, model.revision], [revisions.backlog, revisions.delivery], check);
  const reminders = closureReminders(model, backlog.items,
    model.handoffs.filter(h => !recipient || h.recipient === recipient),
    model.attempts.filter(a => !environment || a.environment_id === environment));
  const actual = [];
  for (const itemId of [...reminders.keys()].sort()) {
    const { item, checks } = reminders.get(itemId);
    assert.equal(item.id, itemId);
    for (const environment of [...checks.keys()].sort()) {
      const row = checks.get(environment);
      assert.equal(row.environment_id, environment);
      actual.push({ itemId, environment, artifact: row.artifact, observationId: row.observation_id });
    }
  }
  assert.deepEqual(actual, expected, check);
  return { model, backlog };
}

try {
  const send = await start("Planner");
  assert.equal((await send("", create)).accepted, true);
  const revisions = { backlog: 0, delivery: 0 };
  let snapshot, checks = 0;
  for (const step of steps) {
    if (step.check) {
      snapshot = await verify(send, step, revisions);
      checks++;
    } else {
      const area = step.backlog ? "backlog" : "delivery";
      const path = "/" + area + "/operations/" + step.operationId;
      const receipt = await send(path, step[area]);
      assert.equal(receipt.accepted, true);
      assert.equal(receipt.revision, ++revisions[area]);
      assert.equal(receipt.operationId ?? receipt.operation_id, step.operationId);
      assert.deepEqual(await send(path, step[area]), receipt);
    }
  }
  assert.equal(checks, 25);
  await stop();
  const readOnly = await start("ReadOnly");
  assert.deepEqual(await verify(readOnly, steps.at(-1), revisions), snapshot);
  console.log("PASS delivery closure reminders", { ...revisions, checks, reopened: true });
} finally {
  await stop?.();
  await rm(scratch, { recursive: true, force: true });
}
