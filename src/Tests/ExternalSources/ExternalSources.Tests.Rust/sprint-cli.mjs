import assert from "node:assert/strict";
import { readFileSync, writeFileSync, existsSync } from "node:fs";
import { isAbsolute, join } from "node:path";
import { test } from "node:test";
import { givenOfflineProfile, whenRunning } from "../sprint-azure.mjs";

const executable = process.env.BOARD_TEST_SPRINT_EXE;
assert.ok(executable && isAbsolute(executable) && existsSync(executable), "Set BOARD_TEST_SPRINT_EXE to the compiled Rust CLI");
console.log("Testing Rust CLI", executable);

test("A changed template requires a new confirmation and expands the parent safely", t => {
  const profile = givenOfflineProfile(t);
  const request = ["101", "--only", "test"];
  const preview = whenRunning(profile, ["preview", ...request]);
  const path = join(profile, "templates.json");
  const rows = JSON.parse(readFileSync(path, "utf8"));
  rows[0].tasks[1].title = "[BE] 驗證 {id} {title}";
  writeFileSync(path, JSON.stringify(rows));
  whenRunning(profile, ["apply", ...request, "--confirm", preview.confirmation], 1);
  const next = whenRunning(profile, ["preview", ...request]);
  assert.equal(next.tasks[0].fields.title, "[BE] 驗證 101 查詢可預約的時段");
  assert.notEqual(next.confirmation, preview.confirmation);
  assert.deepEqual(whenRunning(profile, ["show", "101"]).parent.children.map(i => i.id), [202]);
});

test("Reject PAT arguments, repeated flags, wrong parents and invalid templates before mutation", t => {
  const profile = givenOfflineProfile(t);
  const result = whenRunning(profile, ["profile", "--pat", "sensitive-value"], 1);
  assert.doesNotMatch(JSON.stringify(result), /sensitive-value/);
  whenRunning(profile, ["preview", "101", "--only", "dev", "--only", "test"], 1);
  whenRunning(profile, ["preview", "201"], 1);
  writeFileSync(join(profile, "templates.json"), "[]");
  whenRunning(profile, ["preview", "101"], 1);
  assert.equal(existsSync(join(profile, "azure.mock.json")), false);
  assert.equal(existsSync(join(profile, "sprint.log")), false);
});
