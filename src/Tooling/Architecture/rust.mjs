import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { dirname, relative, resolve, sep } from "node:path";
import { fileURLToPath } from "node:url";

const src = fileURLToPath(new URL("../../", import.meta.url));
const groups = new Map([
  ["ProductPlanning", ["product-planning", "planning-sqlite"]],
  ["ExternalSources", ["external-sources", "sources-sqlite"]],
  ["Delivery", ["delivery", "delivery-sqlite"]],
  ["WorkflowCollaboration", ["collaboration", "collaboration-sqlite"]],
  ["WorkRecords", ["work-records", "records-sqlite"]],
]);
const shared = ["board-wire", "board-operations"];
const gui = ["eframe", "egui", "egui-winit", "rfd", "winit", "accesskit",
  "accesskit_unix", "accesskit_windows", "accesskit_macos"];
const storage = ["rusqlite", "libsqlite3-sys", "sqlx", "diesel"];
const http = ["axum", "hyper", "actix-web", "reqwest"];
const domains = [...groups.values()].map(([core]) => core);
const adapters = [...groups.values()].map(([, adapter]) => adapter);

function cargo(...args) {
  return execFileSync("cargo", args, { encoding: "utf8", cwd: src, stdio: ["ignore", "pipe", "inherit"], maxBuffer: 8 * 1024 * 1024 });
}

export function workspace() {
  return JSON.parse(cargo("metadata", "--locked", "--no-deps", "--format-version", "1"));
}

export function check(metadata) {
  const packages = new Map(metadata.packages.map(p => [p.name, p]));
  assert.equal(packages.size, metadata.workspace_members.length);
  const production = new Set();

  function requireCrate(name, folder, required, allowed, banned) {
    const item = packages.get(name);
    assert.ok(item, "Missing " + name);
    production.add(name);
    const parts = relative(metadata.workspace_root, dirname(item.manifest_path)).split(sep);
    assert.equal(parts.slice(0, -1).join("/"), folder);
    assert.ok(parts.at(-1).endsWith(".Rust"), item.manifest_path);
    const local = new Set();
    for (const dep of item.dependencies.filter(d => d.kind !== "dev")) {
      const edge = name + " -> " + dep.name;
      assert.ok(!banned.includes(dep.name), edge);
      if (dep.path || packages.has(dep.name)) {
        assert.ok(allowed.includes(dep.name), edge);
        assert.equal(resolve(dep.path, "Cargo.toml"), packages.get(dep.name)?.manifest_path, edge);
        local.add(dep.name);
      }
    }
    for (const dep of required) assert.ok(local.has(dep), name + " must reference " + dep);
  }

  const noUi = [...gui, ...http];
  const coreBans = [...noUi, ...storage];
  requireCrate("board-operations", "BuildingBlocks", [], [], coreBans);
  requireCrate("board-wire", "BuildingBlocks", [], ["board-operations"], coreBans);
  requireCrate("sqlite-support", "BuildingBlocks", [], shared, noUi);
  for (const [group, [core, adapter]] of groups) {
    requireCrate(core, group + "/DomainCore", [], shared, coreBans);
    const own = [core, "sqlite-support"];
    requireCrate(adapter, group + "/Infrastructure", own, [...own, ...shared], noUi);
  }
  requireCrate("archive-files", "ExternalSources/Infrastructure", ["external-sources"], ["external-sources", ...shared], coreBans);
  requireCrate("sprint-sources", "ExternalSources/Infrastructure", ["external-sources"], ["external-sources"], coreBans);
  requireCrate("wb-sprint", "Clients", ["sprint-sources"], ["sprint-sources"], coreBans);
  const bound = [...domains, ...adapters, "sqlite-support", "archive-files"];
  requireCrate("board-composition", "Board/Composition", bound, [...bound, ...shared], noUi);
  const ports = ["board-composition", ...shared];
  requireCrate("board-api", "Board/Presentation", ["board-composition"], ports, [...storage, ...gui]);
  requireCrate("board-desktop", "Board/Presentation", ["board-composition", "sprint-sources"], [...ports, "sprint-sources"], [...storage, ...http]);
  for (const [name, pkg] of packages) {
    if (!production.has(name)) assert.equal(relative(metadata.workspace_root, pkg.manifest_path).split(sep)[0], "Tests", name);
  }
  return production.size;
}

function tree(names, forbidden, flags = []) {
  const output = cargo("tree", "--locked", "--prefix", "none", "--edges", "normal",
    ...names.flatMap(name => ["-p", name]), ...flags);
  const dependencies = new Set(output.trim().split("\n").map(line => line.split(" ")[0]));
  for (const name of names) assert.ok(dependencies.has(name), "Missing tree for " + name);
  for (const name of forbidden) assert.ok(!dependencies.has(name), "Unexpected " + name + " in " + names.join(", "));
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const count = check(workspace());
  tree(domains, [...gui, ...storage, ...http]);
  tree(["board-api"], [...gui, "board-desktop", "sprint-sources", "stats_alloc", "board-performance"]);
  tree(["board-desktop"], [...http, "board-api", "tauri", "wry", "stats_alloc", "board-performance"]);
  tree(["board-desktop"], [...gui, "sprint-sources"], ["--no-default-features"]);
  tree(["wb-sprint"], [...gui, ...storage, ...http, "board-desktop", "board-api"]);
  console.log("PASS Rust dependencies,", count, "product crates, five domains and five independent Cargo trees");
}
