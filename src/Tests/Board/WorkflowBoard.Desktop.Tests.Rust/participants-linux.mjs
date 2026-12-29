// Debian x64 only. A private user namespace maps our generated, read-only
// policy to uid 0. No host policy, production workspace or network is used.
import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import { createHash, randomBytes } from "node:crypto";
import { once } from "node:events";
import { mkdtempSync, readFileSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { parseArgs } from "node:util";
import { DatabaseSync } from "node:sqlite";
import { setTimeout as wait } from "node:timers/promises";
import { offlineX11 } from "../../../Tooling/Architecture/isolation-linux.mjs";
import { thenTaskHandoff } from "./handoff-linux.mjs";
import { xdo, until, visible, thenStandalone } from "./x11-linux.mjs";

const { values, positionals } = parseArgs({
  options: { api: { type: "string" }, reference: { type: "string" } },
  allowPositionals: true,
});
const [build, worker] = positionals;
assert.ok(positionals.length <= 2);
const pair = [];
if (values.api !== undefined || values.reference !== undefined) {
  assert.ok(values.api && values.reference, "Specify both --api and --reference");
  pair.push(realpathSync(values.reference), realpathSync(values.api));
  assert.notEqual(pair[0], pair[1], "Use distinct executables");
}
assert.ok(build && process.platform === "linux" && process.arch === "x64",
  "Usage on Debian x64: node participants-linux.mjs target/release");
if (!worker) {
  execFileSync("xvfb-run", ["-a", "-s", "-screen 0 1440x960x24 -nolisten tcp -noreset",
    process.execPath, import.meta.filename, resolve(build), "xvfb",
    ...(pair.length ? ["--reference", pair[0], "--api", pair[1]] : [])],
  { stdio: "inherit", timeout: pair.length ? 180000 : 120000 });
} else {
  assert.equal(worker, "xvfb");
  assert.match(process.env.XAUTHORITY, /xvfb-run\./);
  const root = mkdtempSync(join(tmpdir(), "board-participant-"));
  try { await review(root); }
  finally { rmSync(root, { recursive: true, force: true }); }
}

async function activate(tabs) {
  for (let n = 0; n < tabs; n++) {
    xdo("key", "--clearmodifiers", "Tab");
    await wait(110);
  }
  xdo("key", "--clearmodifiers", "Return");
  await wait(275);
}

async function review(root) {
  const data = join(root, "workspace");
  const file = join(data, "desktop-rust.sqlite");
  const { workspace, product, workflow, namespace } = JSON.parse(
    execFileSync(join(build, "examples", "desktop-participants"), [data], { encoding: "utf8" }));
  const credentials = join(root, "reviewer.key");
  const policy = join(root, "policy.json");
  const token = randomBytes(32).toString("hex");
  const reviewer = {
    workspace, product, workflow, subject_id: "reviewer", binding_id: "review-grant",
    grant: { role: "approve", namespace },
    token_sha256: createHash("sha256").update(token).digest("hex"),
    expires_at: "2099-01-01T00:00:00Z",
  };
  writeFileSync(policy, JSON.stringify({ version: 1, bindings: [reviewer] }), { mode: 0o600 });
  writeFileSync(credentials, token + "\r\n", { mode: 0o600 });

  function inspect() {
    const db = new DatabaseSync(file, { readOnly: true });
    try {
      db.exec("PRAGMA busy_timeout=2000; BEGIN");
      const [record] = db.prepare("SELECT body FROM record_workflows WHERE id=?").all(workflow);
      const intents = db.prepare("SELECT scope, operation, payload FROM desktop_intents").all();
      const events = db.prepare("SELECT body FROM record_events ORDER BY seq").all().map(e => JSON.parse(e.body));
      const receipts = db.prepare("SELECT receipt FROM record_operations").all().map(o => JSON.parse(o.receipt));
      return { workflow: JSON.parse(record.body), intents, events, receipts };
    } finally { db.close(); }
  }

  async function launch(initial, action, { interrupt = false, owner = false } = {}) {
    const previous = new Set(visible(1));
    const [command, ...args] = offlineX11(join(build, "board-desktop"), [
      "--unshare-user", "--uid", "0", "--gid", "0", "--as-pid-1", "--info-fd", "3", "--bind", data, "/data",
      ...(owner ? [] : ["--ro-bind", policy, "/etc/workflow-board-rust-access.json", "--ro-bind", credentials, "/test.key"]),
    ]);
    const child = spawn(command, [...args, ...(owner ? [] : ["--participant"]), "--data-dir", "/data"],
      { stdio: ["ignore", "ignore", "inherit", "pipe"] });
    const end = once(child, "exit");
    try {
      let info = "";
      for await (const bytes of child.stdio[3]) info += bytes;
      const pid = JSON.parse(info)["child-pid"];
      assert.ok(Number.isInteger(pid) && pid > 1);
      const id = await until("isolated participant window", () => {
        assert.equal(child.exitCode, null);
        return visible(1).find(key => !previous.has(key));
      });
      // Native titles identify a stage without revealing the operator or
      // document. Let the app finish its asynchronous work between key groups.
      async function stage(name) {
        let current = "";
        try {
          await until(name, () => {
            assert.equal(child.exitCode, null);
            current = xdo("getwindowname", id);
            return current === name + " · Workflow Board";
          });
        } catch (error) {
          throw new Error("Expected " + name + ", current title " + current, { cause: error });
        }
        await wait(120);
      }
      if (owner) {
        await until("owner's product", () => xdo("getwindowname", id).startsWith(initial + " · "));
      } else {
        await stage("受託登入");
      }
      xdo("windowfocus", "--sync", id);
      await wait(130);
      thenStandalone(pid, true);
      if (!owner) {
        xdo("key", "--clearmodifiers", "Tab");
        await wait(150);
        xdo("type", "--delay", "20", "/test.key");
        await activate(2);
        await stage(initial);
      }
      await action(stage, pid, id);
      thenStandalone(pid, true);
      if (interrupt) {
        // Losing the window after the durable decision must not acknowledge it.
        child.kill("SIGKILL");
        await end;
        await until("killed native window", () => !visible(1).includes(id));
      } else {
        xdo("key", "--clearmodifiers", "ctrl+w");
        await until("normal exit", () => child.exitCode !== null);
        assert.deepEqual(await end, [0, null]);
      }
    } finally {
      if (child.exitCode === null && child.signalCode === null) child.kill("SIGKILL");
      await end;
    }
  }

  async function approve(stage) {
    await activate(3);
    await stage("核對文件版本");
    await activate(2);
    await stage("確認獨立審閱");
    xdo("key", "--clearmodifiers", "ctrl+w");
    await stage("確認關閉");
    await activate(1);
    await stage("確認獨立審閱");
    assert.deepEqual(inspect(), original);
    await activate(2);
    await stage("操作回條");
    await until("accepted independent approval", () => inspect().workflow.revision === 3);
  }
  const original = inspect();
  writeFileSync(credentials, randomBytes(32).toString("hex"));
  await launch("請核對憑證", () => assert.deepEqual(inspect(), original));
  writeFileSync(credentials, token + "\r\n");
  await launch("獨立審閱", approve, { interrupt: true });
  const committed = inspect();
  assert.equal(committed.intents.length, 1);
  assert.equal(committed.events.length, 3);
  assert.equal(committed.receipts.length, 3);
  const [intent] = committed.intents;
  assert.ok(intent.scope.includes("/review-grant/reviewer/approve/clinic"));
  const approval = committed.workflow.approvals;
  assert.equal(approval.length, 1);
  assert.equal(approval[0].principal, "reviewer");
  assert.equal(approval[0].revision, 1);
  assert.equal(approval[0].document_id, "plan");
  const last = committed.events[2];
  assert.equal(last.operation_id, intent.operation);
  assert.equal(last.principal, "reviewer");
  assert.equal(last.identity_source, "local desktop reviewer binding");
  assert.deepEqual(last.command, JSON.parse(intent.payload).Record.body);
  assert.equal(committed.receipts.find(row => row.operation_id === intent.operation).principal, last.principal);
  for (const excluded of [token, reviewer.token_sha256, "/test.key"]) {
    assert.equal(readFileSync(file).includes(excluded), false, "credential leaked into workspace");
  }

  await launch("待確認操作", async function acknowledge(stage) {
    await activate(3);
    await stage("操作回條");
    assert.deepEqual(inspect(), committed);
    await activate(2);
    await until("acknowledged original receipt", () => inspect().intents.length === 0);
    await stage("獨立審閱");
    writeFileSync(policy, JSON.stringify({ version: 1, bindings: [] }));
    await stage("授權已結束");
  });
  assert.deepEqual(inspect(), { ...committed, intents: [] });
  writeFileSync(policy, JSON.stringify({ version: 1, bindings: [reviewer] }));
  await launch("獨立審閱", async (stage, pid) => {
    await activate(3);
    await stage("核對文件版本");
    // Pause only this child. It cannot observe the change until SIGCONT.
    process.kill(pid, "SIGSTOP");
    try {
      await until("stopped desktop", () => /^State:\s+T/m.test(readFileSync("/proc/" + pid + "/status", "utf8")));
      writeFileSync(policy, JSON.stringify({ version: 1, bindings: [] }));
      await wait(3200);
    } finally {
      process.kill(pid, "SIGCONT");
    }
    await stage("授權已結束");
  });
  assert.deepEqual(inspect(), { ...committed, intents: [] });
  console.log("PASS DT-08 offline participant, invalid credential, close cancel, keyboard approval, kill, receipt, restart, pause and revocation");
  await thenTaskHandoff({ workspace, product, workflow, credentials, policy, file, launch, activate });
  assert.deepEqual(inspect(), { ...committed, intents: [] }, "task execution must not change the portable record");
  if (pair.length) {
    const { thenReviewTransfers } = await import("../../Conformance/LocalRecords/review.mjs");
    await thenReviewTransfers(join(build, "examples", "desktop-transfer"), pair, root, data, reviewer, token);
  }
}
