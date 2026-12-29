import assert from "node:assert/strict";
import { resolve } from "node:path";
import test from "node:test";
import { resolveApi } from "./api-target.mjs";

function whenSelectingApi(args, env = {}) {
  return () => resolveApi(args, env);
}

test("an API argument consumed by npm cannot silently run the .NET reference", () => {
  const consumed = { npm_config_api: "other-server" };
  assert.throws(whenSelectingApi([], consumed), /npm consumed --api/);
  assert.equal(resolveApi([], {}), undefined);
});

test("a single explicit API path survives spaces and is resolved from the invoking directory", () => {
  const path = "server builds/board-api";
  assert.equal(resolveApi(["--api", path], {}), resolve(path));
});

test("blank, duplicate or unknown API selectors cannot select the reference", () => {
  for (const args of [["--api="], ["--api", "a", "--api", "b"], ["--backend", "a"]])
    assert.throws(whenSelectingApi(args));
});
