import assert from "node:assert/strict";
import { test } from "node:test";
import { givenOfflineProfile, whenRunning } from "./sprint-azure.mjs";

test("The .NET GitHub Issues reader stays separate from Azure writes", t => {
  const profile = givenOfflineProfile(t);
  const previous = whenRunning(profile, ["github"]);
  assert.equal(previous.issues.length, 4);
  const plan = whenRunning(profile, ["preview", "101"]);
  whenRunning(profile, ["apply", "101", "--confirm", plan.confirmation]);
  assert.deepEqual(whenRunning(profile, ["github"]), previous);
});
