import assert from "node:assert/strict";
import {test} from "node:test";
import {check} from "./commits.mjs";

const body = "\n\nWhy:\nA\n\nWhat:\nB\n\nValidation:\nC\n\nWorkflow:\nboard-test\n\nCo-Authored-By: Agent (model, effort) <noreply@example.org>";

function givenCompleteMessage(title) {
  return title + body;
}

function givenInvalidMessages() {
  const good = givenCompleteMessage("test(#24): read the version");
  return [
    "Read the version" + body,
    good.replace("#24", "#24|source"),
    good.replace("\nC\n", "\n"),
    good.replace("board-test", "another"),
    good + "\nCo-Authored-By: Agent (model, effort) <noreply@example.org>",
    good.replace(", effort", ""),
    good.split("Co-Authored")[0],
    good + "\nextra",
  ];
}

function whenCheckingMessage(message) {
  try {
    check(message, "board-test", true);
    return null;
  } catch (error) {
    return error;
  }
}

function thenAccepted(error) {
  assert.ifError(error);
}

function thenRejected(error) {
  assert.ok(error instanceof Error);
}

test("both title forms accept the actual workflow and a complete trailer", () => {
  const withIssues = givenCompleteMessage("fix(#22,#24): retain links");
  const withScope = givenCompleteMessage("test(work-records): recover a pack");

  const issuesError = whenCheckingMessage(withIssues);
  const scopeError = whenCheckingMessage(withScope);

  thenAccepted(issuesError);
  thenAccepted(scopeError);
});

test("free text, missing results, mismatched identity and bad attribution fail", () => {
  const invalid = givenInvalidMessages();

  for (const message of invalid) {
    const error = whenCheckingMessage(message);
    thenRejected(error);
  }
});
