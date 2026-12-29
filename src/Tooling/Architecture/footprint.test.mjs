import assert from "node:assert/strict";
import test from "node:test";
import { measure, registryCrates } from "./footprint.mjs";

test("counts shipped sources apart from test modules, desktop drivers, performance and client projects", () => {
  const files = {
    "Board/Presentation/WorkflowBoard.Desktop/Pane.axaml": "<Pane/>",
    "Board/Presentation/WorkflowBoard.Desktop/Pane.cs": "class Pane {}\r\n",
    "Gateway/Host.cs": "class Host {}",
    "Tests/Performance/Program.cs": "// runner",
    "BuildingBlocks/Example.Rust/src/lib.rs": [
      "struct Data;", "", "#[cfg(test)]", "mod test {", "    fn test() {}", "}", "impl Data {",
      "    #[cfg(test)]", "    fn fixture() {", "    }", "}",
    ].join("\n"),
    "BuildingBlocks/Example.Rust/Cargo.toml": "[package]",
    "BuildingBlocks/Example.Rust/examples/window.rs": "fn main() {}",
    "BuildingBlocks/Example.Rust/tests/scope.rs": "// test",
    "Tests/Board/Example.Tests.Rust/Cargo.toml": "[package]",
    "Tests/Board/Example.Tests.Rust/src/lib.rs": "// test helper",
    "Cargo.toml": "[workspace]",
    "Tests/Acceptance/test.mjs": "// shared",
  };
  assert.deepEqual(measure(Object.keys(files), name => files[name]), {
    dotnet: { desktop: { projects: 0, nonemptyLines: 2 }, otherClients: { projects: 0, nonemptyLines: 1 },
      performance: { projects: 0, nonemptyLines: 1 } },
    rust: { shared: { projects: 1, nonemptyLines: 3 }, tests: { projects: 1, nonemptyLines: 10 } },
  });
});

test("fails on unsupported or incomplete test sections", () => {
  for (const body of ["#[cfg(test)]\nmod tests {", "#[cfg(test)]\nconst A: u32 = 0;"]) {
    assert.throws(() => measure(["Feature.Rust/src/lib.rs"], () => body), /Feature.Rust/);
  }
});

test("includes build-time macros and counts distinct external versions once", () => {
  assert.equal(registryCrates([
    "board-api v0.1.0 (/work/Board)",
    "thiserror v2.0.27",
    "thiserror-impl v2.0.27 (proc-macro)",
    "thiserror v1.0.69",
    "thiserror v2.0.27 (*)",
  ].join("\n")), 3);
});

test("counts a private test module, conditional fixture variants and a Unix-only test separately", () => {
  const files = {
    "Feature.Rust/src/access.rs": [
      "mod policy;", "#[cfg(test)]", "mod tests;", "enum Source {", "    System,",
      "    #[cfg(test)]", "    Fixture(std::path::PathBuf),", "}",
      "fn read(source: Source) {", "    match source {", "        Source::System => machine(),",
      "        #[cfg(test)]", "        Source::Fixture(path) => fixture(path),", "    }", "}",
      "#[cfg(all(unix, test))]", "#[test]", "fn policy_directory() {", "    test_directory();", "}",
    ].join("\n"),
    "Feature.Rust/src/access/tests.rs": "#[test]\nfn read_scope() {}",
  };
  assert.deepEqual(measure(Object.keys(files), name => files[name]), {
    rust: { shared: { projects: 0, nonemptyLines: 9 }, tests: { projects: 0, nonemptyLines: 13 } },
  });
});
