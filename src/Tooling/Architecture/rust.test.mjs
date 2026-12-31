import assert from "node:assert/strict";
import test from "node:test";
import { check, workspace } from "./rust.mjs";

const actual = workspace();

function givenExtraEdge(from, to) {
  const changed = structuredClone(actual);
  const crate = changed.packages.find(p => p.name === from);
  crate.dependencies.push({ name: to, path: "unexpected" });
  return changed;
}

function whenChecked(changed) {
  return () => check(changed);
}

test("Rust compilation boundaries reject cross-domain writes and adapter coupling", () => {
  assert.ok(check(actual) > 0);
  for (const [from, to] of [
    ["product-planning", "rusqlite"], ["delivery", "work-records"], ["collaboration", "axum"],
    ["planning-sqlite", "delivery-sqlite"], ["archive-files", "planning-sqlite"], ["board-wire", "eframe"],
    ["board-api", "accesskit_unix"], ["board-api", "accesskit_windows"], ["board-api", "accesskit_macos"],
    ["board-api", "board-desktop"], ["board-desktop", "board-api"], ["board-api", "rusqlite"],
    ["sprint-sources", "board-desktop"], ["sprint-sources", "sources-sqlite"],
    ["sprint-sources", "egui"], ["board-api", "sprint-sources"], ["external-sources", "sprint-sources"],
    ["wb-sprint", "board-desktop"], ["wb-sprint", "board-composition"], ["wb-sprint", "eframe"],
  ]) {
    const changed = givenExtraEdge(from, to);
    assert.throws(whenChecked(changed), new RegExp(from + " -> " + to));
  }
});

test("Composition cannot lose a domain storage adapter", () => {
  const changed = structuredClone(actual);
  const composition = changed.packages.find(p => p.name === "board-composition");
  composition.dependencies = composition.dependencies.filter(d => d.name !== "sources-sqlite");
  assert.throws(whenChecked(changed), /board-composition must reference sources-sqlite/);
});
