// Debian x64. Rebuild only with the Rust sources, contracts and local Cargo cache.
// The build and native UI run without networking. The test client alone uses Node.
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, rmSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";
import { common, mount, offlineX11, systemLibraries } from "./isolation-linux.mjs";

const root = fileURLToPath(new URL("../../", import.meta.url));
const { values: { build, api, desktop } } = parseArgs({ options: {
  build: { type: "boolean" }, api: { type: "string" }, desktop: { type: "string" }
} });
if (process.arch !== "x64" || process.platform !== "linux" ||
    (build ? api || desktop : !api && !desktop)) {
  throw new Error("Debian x64: node standalone-linux.mjs --build | [--api <board-api>] [--desktop <registry_check>]");
}

function read(program, ...args) {
  return execFileSync(program, args, { cwd: root, encoding: "utf8" }).trim();
}

// Bind one immutable source tree. A long clean build can otherwise combine a
// compiled core with newly edited adapters or a different version of the tests.
const scripts = ["Tooling/Local/run.mjs", "Tests/Conformance/api-target.mjs", "Tests/Conformance/ProductRegistry"];
function snapshot(directory) {
  const revision = read("git", "rev-parse", "--verify", "HEAD^{commit}");
  const files = read("git", "ls-tree", "-rz", "--name-only", revision, "--", ".").split("\0").filter(file =>
    /^(Cargo\.(lock|toml)|rust-toolchain\.toml)$/.test(file) ||
    /\.Rust\/(Cargo\.toml|.*\.rs)$/.test(file) ||
    file === "Board/Presentation/WorkflowBoard.Desktop.Rust/assets/BoardTC-Regular.otf" ||
    /^(BC-Contracts|Tests\/Conformance)\/.*\.json$/.test(file));
  const source = join(directory, "source");
  mkdirSync(source);
  const archive = join(directory, "source.tar");
  execFileSync("git", ["archive", "--format=tar", "--output", archive, revision, "--", ...files, ...scripts], { cwd: root });
  execFileSync("tar", ["-xf", archive, "-C", source, "--no-same-owner"]);
  console.log("Building committed Board sources and fixtures at", revision);
  return { source, files };
}

function compile(directory, { source, files }) {
  const registry = join(process.env.CARGO_HOME ?? join(homedir(), ".cargo"), "registry");
  const target = join(directory, "target");
  mkdirSync(target);
  const tools = ["cc", "as", "ar", "ld", "pkg-config"].flatMap(tool => mount("/usr/bin/" + tool));
  const args = [...common, "--unshare-net", ...systemLibraries(), ...mount("/usr/include"),
    ...(existsSync("/usr/lib/linux/uapi") ? mount("/usr/lib/linux/uapi") : []),
    ...mount("/usr/lib/gcc"), ...mount("/usr/libexec/gcc"), ...tools,
    ...mount(read("rustc", "--print", "sysroot"), "/rust"),
    ...mount(join(registry, "cache"), "/cargo/registry/cache"),
    ...mount(join(registry, "index"), "/cargo/registry/index"),
    "--setenv", "PATH", "/rust/bin:/usr/bin", "--setenv", "CARGO_HOME", "/cargo",
    "--setenv", "CARGO_BUILD_JOBS", process.env.CARGO_BUILD_JOBS || "4",
    ...files.flatMap(file => mount(join(source, file), "/src/" + file)),
    "--bind", target, "/target", "--setenv", "CARGO_TARGET_DIR", "/target", "--chdir", "/src"];
  for (const packages of [["-p", "board-api", "-p", "board-desktop"], ["-p", "board-desktop", "--example", "registry_check"]]) {
    execFileSync("bwrap", [...args, "/rust/bin/cargo", "build", "--release", "--frozen", ...packages], { stdio: "inherit" });
  }
  return join(target, "release");
}

function conformance(executable, source = root) {
  const libraries = new Set();
  for (const binary of [process.execPath, executable]) {
    const records = read("ldd", binary).split("\n");
    for (const line of records) {
      const path = line.match(/^\s*(?:\S+ => )?(\/\S+)\s+\(/)?.[1];
      if (!path) continue;
      if (!/^\/(usr\/)?lib(64|\/x86_64-linux-gnu)\/(ld-linux-x86-64|lib(c|m|dl|gcc_s|pthread|stdc\+\+|rt))\.so(\.\d+)*$/.test(path)) {
        throw new Error("Unexpected dependency " + path);
      }
      libraries.add(path);
    }
  }
  execFileSync("bwrap", [...common, ...[...libraries].flatMap(path => mount(path)), "--setenv", "PATH", "/bin",
    ...mount(process.execPath, "/bin/node"), ...mount(executable, "/app/board-api"),
    ...scripts.flatMap(file => mount(join(source, file), "/app/" + file)), "--chdir", "/app",
    "/bin/node", "Tests/Conformance/ProductRegistry/run.mjs", "--api", "/app/board-api"], { stdio: "inherit" });
}

function nativeWindows(executable) {
  execFileSync("xvfb-run", ["-a", "-s", "-screen 0 1440x960x24 -nolisten tcp", ...offlineX11(executable)], {
    stdio: "inherit", timeout: 90000
  });
}

if (build) {
  const directory = mkdtempSync(join(tmpdir(), "board-standalone-"));
  try {
    const input = snapshot(directory);
    const release = compile(directory, input);
    conformance(join(release, "board-api"), input.source);
    nativeWindows(join(release, "examples/registry_check"));
  } finally { rmSync(directory, { recursive: true, force: true }); }
} else {
  if (api) conformance(resolve(api));
  if (desktop) nativeWindows(resolve(desktop));
}
