import assert from "node:assert/strict";
import {test} from "node:test";
import {check} from "./commits.mjs";

const body = "\n\nWhy:\nA\n\nWhat:\nB\n\nValidation:\nC\n\nWorkflow:\nboard-test\n\nCo-Authored-By: Agent (model, effort) <noreply@example.org>";
test("both title forms accept the actual workflow and a complete trailer", () => {
  for (const title of ["fix(#22,#24): retain links","test(work-records): recover a pack"])
    check(title+body,"board-test",true);
});
test("free text, missing results, mismatched identity and bad attribution fail", () => {
  const good = "test(#24): read the version"+body;
  for (const input of ["Read the version"+body, good.replace("#24","#24|source"),
    good.replace("\nC\n","\n"), good.replace("board-test","another"),
    good+"\nCo-Authored-By: Agent (model, effort) <noreply@example.org>",
    good.replace(", effort",""), good.split("Co-Authored")[0], good+"\nextra"])
    assert.throws(()=>check(input,"board-test",true));
});
