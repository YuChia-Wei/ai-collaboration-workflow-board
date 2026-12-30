import assert from "node:assert/strict";
import { resolve } from "node:path";
import test from "node:test";
import { launchApi, localOptions } from "./run.mjs";

function whenStarting(args, env = {}) {
  return () => localOptions(args, env);
}

test("The reference keeps its own data and an alternate backend must name its database", () => {
  assert.deepEqual(localOptions([], {}), {});
  const api = "program files/board-api";
  const db = "data files/board.sqlite";
  const result = localOptions(["--api", api, "--database", db, "--port", "0"], {});
  assert.deepEqual(result, { apiExecutable: resolve(api), database: resolve(db), port: 0 });
});

test("Partial or ambiguous host arguments never fall back to the reference", () => {
  for (const args of [["--api", "a"], ["--database", "b"], ["--api=", "--database", "db"],
    ["--api", "a", "--database", "b", "--api", "c"], ["--port", "65536"], ["--port", "-2"], ["--rust"]])
    assert.throws(whenStarting(args));
  assert.throws(whenStarting([], { npm_config_api: "a" }));
  assert.throws(whenStarting([], { npm_config_database: "b" }));
});

test("a standalone counter stream cannot inject a managed hook or select the .NET default", () => {
  const options = { database: resolve("new.sqlite"), standaloneMonitor() {} };
  assert.throws(() => launchApi(options), /explicit test API/);
  assert.throws(() => launchApi({ ...options, apiExecutable: resolve("api"), probe: {} }), /no .NET probe/);
});
