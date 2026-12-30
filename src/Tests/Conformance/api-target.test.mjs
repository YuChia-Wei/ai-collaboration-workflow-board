import assert from "node:assert/strict";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, join, resolve } from "node:path";
import test from "node:test";
import { distinctExecutables, resolveApi } from "./api-target.mjs";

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

test("comparison adapters must be existing, distinct files even in a Windows scratch folder", t => {
  const root = mkdtempSync(join(tmpdir(), "board API 驗收-"));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const files = ["reference.exe", "api.exe", "desktop.exe"].map(name => join(root, name));
  for (const file of files) writeFileSync(file, "");
  assert.deepEqual(distinctExecutables(...files).map(file => basename(file)),
    ["reference.exe", "api.exe", "desktop.exe"]);
  assert.throws(() => distinctExecutables(files[0], root), /file/);
  assert.throws(() => distinctExecutables(files[0], join(root, "absent")), /ENOENT/);
  assert.throws(() => distinctExecutables(...files, join(root, ".", "api.exe")), /distinct/);
  if (process.platform === "win32")
    assert.throws(() => distinctExecutables(files[0], join(root, "REFERENCE.EXE")), /distinct|ENOENT/);
});
