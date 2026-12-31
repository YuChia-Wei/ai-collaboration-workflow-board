// DT-08 on the private Xvfb started by participants-linux.mjs. The UI is
// the only writer after setup. SQLite is a read-only oracle across restarts.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { createHash, randomBytes } from "node:crypto";
import { readFileSync, writeFileSync } from "node:fs";
import { DatabaseSync } from "node:sqlite";
import { setTimeout as wait } from "node:timers/promises";
import examples from "../../../BC-Contracts/Collaboration/examples.json" with { type: "json" };
import input from "../../Conformance/WorkflowCollaboration/handoff.json" with { type: "json" };
import { until, xdo } from "./x11-linux.mjs";

const example = id => examples.find(row => row.id === id).value.payload;
const { expected } = input;
const actor = subject_id => ({ subject_id, kind: "agent", binding_id: "grant-" + subject_id });

function inspect(file, product, workflow) {
  const db = new DatabaseSync(file, { readOnly: true });
  try {
    db.exec("PRAGMA busy_timeout=2000; BEGIN");
    const rows = sql => db.prepare(sql).all(product, workflow).map(r => JSON.parse(r.value));
    const [state] = rows("SELECT state AS value FROM collaboration_workflows WHERE product_id=? AND workflow_id=?");
    const intents = db.prepare("SELECT scope, operation, payload FROM desktop_intents ORDER BY scope, operation").all();
    const events = rows("SELECT event AS value FROM collaboration_events WHERE product_id=? AND workflow_id=? ORDER BY revision");
    const documents = rows("SELECT record AS value FROM collaboration_documents WHERE product_id=? AND workflow_id=? ORDER BY document_id, revision");
    const receipts = db.prepare("SELECT receipt FROM collaboration_operations WHERE product_id=? ORDER BY operation_id")
      .all(product).map(r => JSON.parse(r.receipt));
    return { state, intents, events, receipts, documents };
  } finally { db.close(); }
}

function verify(snapshot, revision, subject, name) {
  const { state, events, receipts } = snapshot;
  assert.equal(state.revision, revision, name);
  assert.equal(events.length, revision, "one event per decision");
  assert.equal(receipts.length, revision, "no unexpected rejections or extra requests");
  const event = events.at(-1);
  assert.equal(event.name, name);
  assert.equal(event.actor.subject_id, subject);
  assert.equal(new Set(events.map(e => e.operation_id)).size, events.length);
  for (const [i, e] of events.entries()) {
    const decision = receipts.find(r => r.operation_id === e.operation_id);
    assert.equal(decision.accepted, true);
    assert.equal(e.revision, i + 1);
    assert.equal(decision.before_revision, i);
    assert.equal(decision.revision, e.revision);
    assert.equal(decision.accepted_at, e.occurred_at);
    assert.deepEqual(decision.actor, e.actor);
    assert.deepEqual(decision.effects, e.effects);
    assert.deepEqual(decision.workflow_ref, state.workflow_ref);
  }
  return event;
}

async function enter(content, tabs = 1) {
  assert.match(process.env.XAUTHORITY, /xvfb-run\./);
  for (let i = 0; i < tabs; i++) {
    xdo("key", "--clearmodifiers", "Tab");
    await wait(120);
  }
  execFileSync("xsel", ["--clipboard", "--input"], { input: content, timeout: 3000 });
  xdo("key", "--clearmodifiers", "ctrl+v");
  await wait(170);
}

export async function thenTaskHandoff({ workspace, product, workflow, credentials, policy, file, launch, activate }) {
  assert.equal(input.scenario, "workflow/task-handoff/v1");
  const { reporter, successor, first, next } = input;
  assert.notEqual(reporter, successor);
  const tokens = new Map([reporter, successor].map(id => [id, randomBytes(32).toString("hex")]));
  const bindings = Array.from(tokens, ([subject_id, token]) => ({
    workspace, product, workflow, subject_id, binding_id: actor(subject_id).binding_id,
    grant: { role: "execute", kind: "agent" }, expires_at: "2099-01-01T00:00:00Z",
    token_sha256: createHash("sha256").update(token).digest("hex"),
  }));
  writeFileSync(policy, JSON.stringify({ version: 1, bindings }));
  const read = () => inspect(file, product, workflow);
  const select = id => writeFileSync(credentials, tokens.get(id) + "\n");
  const active = "受託執行";
  const task = example("C09").task_id;
  const release = example("C11").handoff;
  const document = example("C08").document;
  const initial = read();
  assert.equal(initial.state.revision, 3);
  assert.equal(initial.intents.length, 0);

  async function receipt(stage, revision, subject, name, interrupt = false) {
    await stage("操作回條");
    const saved = read();
    const event = verify(saved, revision, subject, name);
    assert.deepEqual(event.actor, actor(subject));
    assert.equal(saved.intents.length, 1);
    const [intent] = saved.intents;
    assert.equal(intent.scope, ["participant/v1", workspace, product, workflow, actor(subject).binding_id,
      subject, "execute/agent"].join("/"));
    assert.equal(intent.operation, event.operation_id);
    const request = JSON.parse(intent.payload).Collaborate;
    assert.equal(request.operation_id, intent.operation);
    assert.equal(request.expected_revision, revision - 1);
    assert.equal(request.payload.task_id, task);
    if (!interrupt) {
      await activate(2);
      await stage(active);
      assert.deepEqual(read(), { ...saved, intents: [] });
    }
    return request.payload;
  }
  async function claim(stage, revision, subject) {
    // The handoff and evidence add a focusable scrollbar on the second visit.
    await activate(subject === reporter ? 5 : 6); // claim
    await activate(1); // confirm
    await receipt(stage, revision, subject, "TaskClaimed");
    const assignment = read().state.tasks[task].assignment;
    assert.deepEqual(assignment.actor, actor(subject));
    return assignment.ref;
  }

  select(reporter);
  await launch(active, async stage => {
    const original = await claim(stage, 4, reporter);
    assert.equal(original.generation, 1);
    await activate(5);
    await enter(first);
    await activate(2);
    const before = await receipt(stage, 5, reporter, "TaskProgressRecorded");
    assert.equal(before.summary, first);
    assert.deepEqual(before.assignment, original);
    assert.deepEqual(read().state.tasks[task].progress.evidence_ids, []);

    await activate(5);
    await enter(next.summary);
    const [proof] = next.evidence;
    await enter(proof.summary);
    await activate(2); // passed
    await enter(proof.id, 4);
    await activate(5);
    const progress = await receipt(stage, 6, reporter, "TaskProgressRecorded");
    assert.deepEqual(progress, { task_id: task, assignment: original, ...next });
    assert.deepEqual(read().state.facts.evidence, next.evidence);

    await activate(7); // return task
    await enter(release.completed);
    await enter(release.remaining);
    await enter(release.next_step);
    await activate(3); // pin the first plan
    await activate(1);
    const returned = await receipt(stage, 7, reporter, "TaskReleased", true);
    assert.deepEqual(returned, { task_id: task, assignment: original, handoff: release });
  }, { interrupt: true });

  const committed = read();
  assert.equal(committed.intents.length, 1);
  assert.deepEqual(committed.state.facts.handoffs[0].handoff, release);
  assert.deepEqual(committed.state.facts.handoffs[0].actor, expected.progress.actor);
  assert.equal(committed.state.tasks[task].assignment, null);
  const progress = { ...expected.progress, at: committed.events[5].occurred_at };
  assert.deepEqual(committed.state.tasks[task].progress, progress);
  select(successor);
  await launch(active, () => assert.deepEqual(read(), committed));
  select(reporter);
  await launch("待確認操作", async stage => {
    await activate(3);
    await stage("操作回條");
    assert.deepEqual(read(), committed);
    await activate(2);
    await stage(active);
    assert.deepEqual(read(), { ...committed, intents: [] });
  });

  select(successor);
  let current;
  await launch(active, async stage => {
    current = await claim(stage, 8, successor);
    assert.equal(current.generation, expected.generation);
    assert.deepEqual(read().state.tasks[task].progress, progress);
  });

  // Only the planner can append documents. Open a separate owner window
  // with no credentials or policy mounted, then return to the executor.
  await launch("門診受託工作", async (_stage, _pid, id) => {
    const click = (x, y) => xdo("mousemove", "--window", id, String(x), String(y), "click", "1");
    click(464, 168); // 工作流與觀察
    await wait(700);
    click(843, 663); // 寫入文件
    await wait(300);
    await enter(document.document_id);
    await activate(2); // 成果文件
    await enter(document.content);
    await activate(1);
    await until("result document", () => {
      const current = read();
      return current.state.revision === 9 && current.intents.length === 0;
    });
    const saved = read();
    verify(saved, 9, "local-owner", "DocumentAppended");
    const result = saved.documents.find(d => d.ref.document_id === document.document_id);
    assert.equal(result.content, document.content);
    assert.deepEqual(result.ref, example("C14").result.artifacts[0].ref);
    assert.deepEqual(saved.state.tasks[task].assignment.ref, current);
  }, { owner: true });

  await launch(active, async stage => {
    await activate(7); // 完成任務
    await enter(example("C14").result.summary);
    await enter(example("C14").result.criterion_results[0].explanation);
    await activate(4); // existing evidence, new evidence, limits, result document
    await activate(2); // skip the plan
    const result = await receipt(stage, 10, successor, "TaskCompleted");
    assert.deepEqual(result, { ...example("C14"), assignment: current });
  });
  const complete = read();
  const saved = complete.state.tasks[task];
  assert.equal(saved.status, "completed");
  assert.equal(saved.assignment, null);
  assert.deepEqual(saved.progress, progress);
  assert.deepEqual(complete.state.facts.evidence, next.evidence);
  assert.equal(saved.result.actor.subject_id, expected.completedBy);
  assert.deepEqual(saved.result.actor, actor(successor));
  assert.equal(saved.result.completed_at, complete.events[9].occurred_at);
  assert.equal(saved.result.summary, expected.result.summary);
  assert.deepEqual(saved.result.criterion_results, expected.result.criterion_results);
  assert.deepEqual(saved.result.artifacts, example("C14").result.artifacts);
  assert.deepEqual(complete.state.facts.assignments.map(a => [a.actor.subject_id, a.ref.generation, a.status]), [
    [reporter, 1, "active"], [reporter, 1, "released"],
    [successor, expected.generation, "active"], [successor, expected.generation, "completed"],
  ]);
  select(reporter);
  await launch(active, () => assert.deepEqual(read(), complete));
  const database = readFileSync(file);
  for (const secret of [...tokens.values(), ...bindings.map(b => b.token_sha256), "/test.key"]) {
    assert.equal(database.includes(secret), false, "credential persisted in workspace");
  }
  console.log("PASS DT-08 native handoff, interrupted release, receipt isolation, owner document, independent completion, restart");
}
