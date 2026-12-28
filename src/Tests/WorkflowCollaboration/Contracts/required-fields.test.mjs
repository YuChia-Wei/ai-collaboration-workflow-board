import assert from "node:assert/strict";
import test from "node:test";
import Ajv2020 from "ajv/dist/2020.js";
import schema from "../../../BC-Contracts/Collaboration/schema.json" with { type: "json" };
import examples from "../../../BC-Contracts/Collaboration/examples.json" with { type: "json" };

const ajv = new Ajv2020({ strict: true });
ajv.addFormat("date-time", value => {
  const date = new Date(value);
  return Number.isFinite(date.valueOf()) && date.getUTCFullYear() > 0 && date.toISOString() === value;
});
ajv.addSchema(schema);

function example(id) {
  return structuredClone(examples.find(row => row.id === id).value);
}

const at = "2026-12-01T04:05:06.000Z";
const actor = { subject_id: "A", kind: "agent", binding_id: "grant-A" };

test("FT-P03 creation alone accepts revision zero and the caller cannot appoint an assignee", () => {
  const messages = givenNewWorkflowAndTaskClaim();

  const results = whenValidatingTheContract(messages);

  thenOriginalMessagesPassAndEachViolationIsRejected(results);
});

test("FT-P03 a draft names each absent plan, basis and progress explicitly", () => {
  const messages = givenDraftWithoutPlan();

  const results = whenValidatingTheContract(messages);

  thenOriginalMessagesPassAndEachViolationIsRejected(results);
});

test("FT-P03 progress identifies the author, time and evidence even after handoff", () => {
  const messages = givenProgressWithEvidence();

  const results = whenValidatingTheContract(messages);

  thenOriginalMessagesPassAndEachViolationIsRejected(results);
});

test("FT-P03 assignment and completion each require a concrete plan basis", () => {
  const messages = givenAssignmentAndResultWithPlan();

  const results = whenValidatingTheContract(messages);

  thenOriginalMessagesPassAndEachViolationIsRejected(results);
});

function variants(type, original, changes) {
  const invalid = Object.entries(changes).map(([name, change]) => {
    const message = structuredClone(original);
    change(message);
    return { name, message };
  });
  return { type, original, invalid };
}

function whenValidatingTheContract(messages) {
  return messages.map(({ type, original, invalid }) => {
    const validate = ajv.getSchema(schema.$id + "#/$defs/" + type);
    const accepted = validate(original);
    const errors = validate.errors;
    const changed = invalid.map(({ name, message }) => ({ name, accepted: validate(message) }));
    return { type, accepted, errors, changed };
  });
}

function thenOriginalMessagesPassAndEachViolationIsRejected(results) {
  for (const { type, accepted, errors, changed } of results) {
    assert.equal(accepted, true, JSON.stringify(errors));
    for (const variant of changed) {
      assert.equal(variant.accepted, false, type + " accepted " + variant.name);
    }
  }
}

function givenNewWorkflowAndTaskClaim() {
  const create = example("C01");
  const claim = example("C09");
  const creation = variants("command", create, {
    nonzero: c => { c.expected_revision = 1; },
  });
  const claiming = variants("command", claim, {
    owner: c => { c.workflow_ref.owner = "A"; },
    actor: c => { c.actor = actor; },
    profile: c => { c.service_contract_version = "workflow-board/collaboration/1"; },
    minor: c => { c.schema_version = "2.1"; },
    kind: c => { c.workflow_ref.record_kind = "human"; },
    store: c => { delete c.workflow_ref.store_id; },
    unsafe: c => { c.expected_revision = Number.MAX_SAFE_INTEGER + 1; },
    fractional: c => { c.expected_revision = 1.5; },
    nullRevision: c => { c.expected_revision = null; },
    zero: c => { c.expected_revision = 0; },
    missingPayload: c => { delete c.payload; },
    extra: c => { c.payload.other = true; },
    assignment: c => { c.payload.assignment = example("C10").payload.assignment; },
    blank: c => { c.operation_id = ""; },
    reserved: c => { c.operation_id = "constructor"; },
    nonAscii: c => { c.operation_id = "任務"; },
  });
  return [creation, claiming];
}

function givenDraftWithoutPlan() {
  const addition = example("C07");
  addition.payload.plan = null;
  addition.payload.task_changes[0].definition.plan_basis = null;
  const record = example("O06");
  record.definition.plan_basis = record.summary.plan_basis = null;
  record.summary.ready = record.summary.claimable = false;
  const draft = variants("command", addition, {
    plan: c => { delete c.payload.plan; },
    addedBasis: c => { delete c.payload.task_changes[0].definition.plan_basis; },
  });
  const unbound = variants("task_record", record, {
    definitionBasis: r => { delete r.definition.plan_basis; },
    summaryBasis: r => { delete r.summary.plan_basis; },
    progress: r => { delete r.progress; },
  });
  return [draft, unbound];
}

function givenProgressWithEvidence() {
  const record = example("O06");
  record.progress = { summary: "已找到公告", evidence_ids: ["E1"], actor, at };
  return [variants("task_record", record, {
    summary: r => { delete r.progress.summary; },
    evidence: r => { delete r.progress.evidence_ids; },
    author: r => { delete r.progress.actor; },
    time: r => { delete r.progress.at; },
    impossibleDate: r => { r.progress.at = "2026-02-30T04:05:06.000Z"; },
  })];
}

function givenAssignmentAndResultWithPlan() {
  const plan_basis = example("O06").definition.plan_basis;
  const assignment = { ref: example("C10").payload.assignment, actor, plan_basis, session: null, started_at: at };
  const completed = { ...example("C14").payload.result, actor, plan_basis, definition_revision: 1, completed_at: at };
  const removeBasis = { nullBasis: value => { value.plan_basis = null; } };
  return [
    variants("assignment", assignment, removeBasis),
    variants("completed_result", completed, removeBasis),
  ];
}
