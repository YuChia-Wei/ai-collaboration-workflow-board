// Compare tracked implementation sources and the host's resolved normal + build dependencies.
// No build or package downloads. Run after dotnet restore and cargo fetch --locked.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { fileURLToPath } from "node:url";

const src = fileURLToPath(new URL("../../", import.meta.url));
const read = path => readFileSync(resolve(src, path), "utf8");
const invoke = (file, ...args) => execFileSync(file, args, { cwd: src, encoding: "utf8", maxBuffer: 8 * 1024 * 1024 });

function kind(path) {
  if (path.startsWith("Tests/Performance/")) return "performance";
  if (path.startsWith("Tests/") || /\.Rust\/(?:(tests|examples)\/|src\/(?:.*\/)?tests\.rs$)/.test(path)) return "tests";
  if (/^(Gateway|WorkRecords\/Presentation)\//.test(path)) return "otherClients";
  if (path.startsWith("Board/Presentation/WorkflowBoard.Desktop")) return "desktop";
  if (path.startsWith("Board/Presentation/WorkflowBoard.WebApi")) return "api";
  return "shared";
}

// rustfmt places an inline test module's closing brace at its declaration's indentation.
// Fail on new forms so an inline test cannot silently become a production line.
function splitSource(path, source, add) {
  const group = kind(path);
  const lines = source.split(/\r?\n/);
  let close;
  for (const [index, line] of lines.entries()) {
    if (!line.trim()) continue;
    if (group !== "tests" && path.endsWith(".rs") && /^#\[cfg\((?:test|all\(unix, test\))\)\]$/.test(line.trim())) {
      assert.equal(close, undefined, path);
      const next = lines[index + 1]?.trim();
      // A separate tests.rs, enum variant or single-line match arm ends on the next line.
      if (/^(?:mod tests;|\w+\([^{]+\),|\w+::\w+\([^)]+\) => [^{]+,)$/.test(next)) {
        close = index + 1;
      } else {
        const header = next === "#[test]" ? lines[index + 2] : next;
        assert.match(header, /^\s*(?:mod|fn) \w+.*\{$/, path);
        close = line.slice(0, line.indexOf("#")) + "}";
      }
    }
    add(close ? "tests" : group);
    if (index === close || line === close) close = undefined;
  }
  assert.equal(close, undefined, path);
}

export function measure(files, contents) {
  const report = {};
  for (const path of files) {
    const language = /\.(cs|axaml|csproj)$/.test(path) ? "dotnet"
      : path.endsWith(".rs") || path.endsWith(".Rust/Cargo.toml") ? "rust" : null;
    if (!language) continue;
    const metrics = report[language] ??= {};
    const row = group => metrics[group] ??= { projects: 0, nonemptyLines: 0 };
    if (path.endsWith(".csproj") || path.endsWith("Cargo.toml")) row(kind(path)).projects++;
    else splitSource(path, contents(path), group => row(group).nonemptyLines++);
  }
  return report;
}

export function registryCrates(graph) {
  // cargo tree marks local workspace packages with a source path. Reject an unfamiliar
  // format instead of silently discarding registry proc-macros or counting a local crate.
  const packages = new Set();
  for (const line of graph.trim().split(/\r?\n/)) {
    const entry = line.replace(/ \(\*\)$/, "").replace(/ \(proc-macro\)$/, "");
    const match = /^([\w-]+ v\S+)(?: \((.*)\))?$/.exec(entry);
    assert.ok(match, "Unexpected cargo tree entry " + line);
    if (!match[2]) packages.add(match[1]);
  }
  return packages.size;
}

function dependencyCount(role) {
  const presentation = role === "desktop" ? "Desktop" : "WebApi";
  const project = "Board/Presentation/WorkflowBoard." + presentation;
  const assets = JSON.parse(read(project + "/obj/project.assets.json"));
  const entries = Object.entries(assets.targets["net10.0"]);
  const packages = entries.filter(([, value]) => value.type === "package").length;
  const graph = invoke("cargo", "tree", "--locked", "--offline", "--edges", "normal,build",
    "--prefix", "none", "-p", "board-" + role);
  const crates = registryCrates(graph);
  assert.ok(packages && crates, "Missing packages for " + role);
  return { nuget: packages, crates };
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const files = invoke("git", "ls-files", "-z", "--", ".").split("\0").filter(Boolean);
  const sources = measure(files, read);
  for (const language of ["dotnet", "rust"]) {
    for (const group of ["shared", "desktop", "api", "tests", "performance"]) {
      assert.ok(sources[language][group].projects && sources[language][group].nonemptyLines);
    }
  }
  const packages = { api: dependencyCount("api"), desktop: dependencyCount("desktop") };
  console.log(JSON.stringify({ sources, packages }, null, 2));
}
