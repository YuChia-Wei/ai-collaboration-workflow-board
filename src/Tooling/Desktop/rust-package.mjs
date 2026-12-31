// Local test bundles only. macOS seals its own .app without a signing identity.
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { chmodSync, constants, copyFileSync, existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { homedir } from "node:os";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";
import { archive } from "./zip.mjs";
import supplements from "./notices/sources.json" with { type: "json" };

const src = fileURLToPath(new URL("../../", import.meta.url));
const app = "board-desktop";
const macBundle = "Workflow Board Rust.app";
const supported = /^(x86_64|aarch64)-(apple-darwin|unknown-linux-gnu|pc-windows-msvc)$|^x86_64-pc-windows-gnu$/;

function run(program, args, env = process.env) {
  return execFileSync(program, args, {
    cwd: src, env, encoding: "utf8", stdio: ["ignore", "pipe", "inherit"], maxBuffer: 64 * 1024 * 1024
  });
}

export function verifyTarget(target, bytes) {
  // Reject a stale host executable even if copied into the expected target folder.
  const arm = target.startsWith("aarch64-");
  if (supported.test(target) && bytes.length > 64) {
    if (target.includes("windows")) {
      const offset = bytes.readUInt32LE(60);
      if (bytes.readUInt16LE(0) === 0x5a4d && offset + 6 <= bytes.length &&
          bytes.readUInt32LE(offset) === 0x4550 && bytes.readUInt16LE(offset + 4) === (arm ? 0xaa64 : 0x8664)) return;
    } else if (target.includes("darwin")) {
      if (bytes.readUInt32LE(0) === 0xfeedfacf && bytes.readUInt32LE(4) === (arm ? 0x0100000c : 0x01000007)) return;
    } else if (bytes.readUInt32BE(0) === 0x7f454c46 && bytes[4] === 2 && bytes[5] === 1 &&
               bytes.readUInt16LE(18) === (arm ? 183 : 62)) return;
  }
  throw new Error("Unexpected executable for " + target);
}

export function plist(version) {
  if (!/^\d+\.\d+\.\d+$/.test(version)) throw new Error("Expected a numeric bundle version.");
  return `<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleExecutable</key><string>${app}</string>
  <key>CFBundleName</key><string>Workflow Board Rust</string>
  <key>CFBundleIdentifier</key><string>io.github.yuchia-wei.workflowboard.rust-desktop</string>
  <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>${version}</string>
  <key>CFBundleVersion</key><string>${version}</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
`;
}

// Some crates keep their license in the upstream workspace, which is
// outside the .crate archive. A package upgrade must not reuse an unrelated text.
function supplemental(name, dir, lines, collect) {
  const file = join(dir, ".cargo_vcs_info.json");
  if (!existsSync(file)) return false;
  const revision = JSON.parse(readFileSync(file, "utf8")).git?.sha1;
  if (!/^[0-9a-f]{40}$/.test(revision)) return false;
  const record = supplements.find(r => r.revisions[revision]?.includes(name));
  if (!record) return false;
  for (const notice of record.documents) {
    const data = readFileSync(new URL("./notices/" + notice.file, import.meta.url), "utf8").replaceAll("\r\n", "\n");
    // Compare the archived text against the upstream Git blob identifier.
    const id = createHash("sha1").update("blob " + Buffer.byteLength(data) + "\0" + data).digest("hex");
    if (id !== notice.blob) throw new Error("Changed license document " + notice.file);
    lines.push("  https://github.com/" + record.project + "/blob/" + revision + "/" + notice.path);
    collect(name, data);
  }
  for (const attribution of record.copyright ?? []) lines.push("  " + attribution);
  return record.documents.length > 0 && !record.review;
}

export function notices(packages) {
  const font = readFileSync(join(src, "Board/Presentation/WorkflowBoard.Desktop.Rust/assets/OFL.txt"), "utf8");
  const lines = [font.trim(), "", "Cargo build inventory (includes build tools and macros).",
    "SQLite — public domain — https://sqlite.org/copyright.html", ""];
  const texts = new Map();
  const missing = [];
  function collect(name, data) {
    const text = data.trim();
    if (!text) throw new Error("Empty license document for " + name);
    if (!texts.has(text)) texts.set(text, new Set());
    texts.get(text).add(name);
  }
  for (const source of packages.toSorted((a, b) => a.id.localeCompare(b.id, "en"))) {
    const name = source.name + " " + source.version;
    const location = "https://crates.io/crates/" + source.name + "/" + source.version;
    lines.push([name, source.license, location, source.repository].filter(Boolean).join(" | "));
    const dir = dirname(source.manifest_path);
    const files = readdirSync(dir, { withFileTypes: true })
      .filter(f => f.isFile() && /^(?:[a-z0-9]+[-_.])?(?:licen[cs]e|copyright|copying|notice)(?:[-_.]|$)/i.test(f.name)).map(f => f.name).sort();
    if (!files.length && !supplemental(name, dir, lines, collect)) missing.push(name);
    if (source.name === "epaint_default_fonts") {
      for (const file of readdirSync(join(dir, "fonts")).sort()) {
        if (file.endsWith(".txt")) files.push(join("fonts", file));
      }
    }
    for (const file of files) {
      collect(name, readFileSync(join(dir, file), "utf8"));
    }
  }
  if (missing.length) lines.push("", "Missing or partial notices (review before redistribution)", ...missing);
  for (const [text, names] of texts) lines.push("", [...names].join(", "), "", text);
  return { text: lines.join("\n") + "\n", missing };
}

export function binaries(target, includeApi = false) {
  if (!target.includes("windows")) {
    if (includeApi) throw new Error("--with-api requires a Windows target");
    return [app];
  }
  const desktop = [app, "wb-sprint", "wb-workspace"];
  return includeApi ? [...desktop, "board-api"] : desktop;
}

// Both the native window and the local workspace command belong to board-desktop.
function packageFor(binary) {
  return binary === "wb-workspace" ? app : binary;
}

export function msvcEnvironment(metadata, env) {
  const flags = env.CARGO_ENCODED_RUSTFLAGS?.split("\x1f") ?? env.RUSTFLAGS?.split(/\s+/u) ?? [];
  // Apply to target executables only. The host still needs dynamic proc macros.
  flags.push("-Ctarget-feature=+crt-static", "-Cstrip=symbols", "-Clink-arg=/PDBALTPATH:%_PDB%");
  const paths = [
    [metadata.workspace_root, "src"],
    [metadata.target_directory, "target"],
    [env.CARGO_HOME ?? join(homedir(), ".cargo"), "cargo"],
  ];
  for (const [root, name] of paths) {
    for (const prefix of new Set([root, root.replaceAll("\\", "/")])) {
      flags.push("--remap-path-prefix=" + prefix + "=" + name);
    }
  }
  return { ...env, CARGO_ENCODED_RUSTFLAGS: flags.filter(Boolean).join("\x1f") };
}

function packageDesktop() {
  const { values } = parseArgs({ options: {
    output: { type: "string" }, target: { type: "string" }, "with-api": { type: "boolean" }
  } });
  const host = run("rustc", ["-vV"]).match(/^host: (\S+)$/m)?.[1];
  const target = values.target ?? process.env.CARGO_BUILD_TARGET ?? host;
  if (!values.output?.trim() || !supported.test(target)) {
    throw new Error("Usage: node Tooling/Desktop/rust-package.mjs --output <new directory> [--target <Rust target>] [--with-api]");
  }
  const mac = target.includes("darwin");
  const windows = target.includes("windows");
  const output = resolve(values.output);
  const release = join(output, "WorkflowBoard-Rust-" + target);
  const zip = release + ".zip";
  if (existsSync(release) || existsSync(zip)) throw new Error("Choose an unused package destination.");
  const metadata = JSON.parse(run("cargo", ["metadata", "--locked", "--format-version", "1", "--filter-platform", target]));
  const desktop = metadata.packages.find(p => p.name === app && metadata.workspace_members.includes(p.id));
  const names = binaries(target, values["with-api"]);
  const packages = [...new Set(names.map(packageFor))];
  const args = ["build", "--locked", "--release", ...packages.flatMap(name => ["-p", name]),
    ...names.flatMap(name => ["--bin", name]), "--message-format=json-render-diagnostics"];
  const msvc = target.endsWith("-windows-msvc");
  if (values.target || msvc) args.push("--target", target);
  const artifacts = run("cargo", args, msvc ? msvcEnvironment(metadata, process.env) : process.env)
    .trim().split("\n").map(line => JSON.parse(line))
    .filter(message => message.reason === "compiler-artifact");
  const programs = names.map(name => {
    const pkg = metadata.packages.find(p => p.name === packageFor(name) && metadata.workspace_members.includes(p.id));
    const built = artifacts.find(a => a.package_id === pkg?.id && a.target.name === name && a.executable);
    if (!built) throw new Error("Missing executable " + name);
    const bytes = readFileSync(built.executable);
    verifyTarget(target, bytes);
    return { name, path: built.executable, size: bytes.length, sha256: createHash("sha256").update(bytes).digest("hex") };
  });
  const ids = new Set(artifacts.map(a => a.package_id));
  const inventory = metadata.packages.filter(p => p.source && ids.has(p.id));
  if (!inventory.length || ids.size !== inventory.length + metadata.workspace_members.filter(id => ids.has(id)).length) {
    throw new Error("Incomplete dependency inventory.");
  }
  const licenses = notices(inventory);
  mkdirSync(output, { recursive: true });
  mkdirSync(release);
  const root = mac ? join(release, macBundle) : release;
  const folder = mac ? join(root, "Contents", "MacOS") : root;
  const data = mac ? join(root, "Contents", "Resources") : root;
  mkdirSync(folder, { recursive: true });
  mkdirSync(data, { recursive: true });
  const executable = join(folder, app + (windows ? ".exe" : ""));
  for (const program of programs) {
    const destination = program.name === "board-api" ? join(folder, "api") : folder;
    mkdirSync(destination, { recursive: true });
    const file = join(destination, program.name + (windows ? ".exe" : ""));
    copyFileSync(program.path, file, constants.COPYFILE_EXCL);
    if (createHash("sha256").update(readFileSync(file)).digest("hex") !== program.sha256) throw new Error("Executable changed during packaging");
  }
  if (windows) {
    copyFileSync(join(src, "Clients/WorkflowBoard.SprintCli.Rust/README.md"),
      join(data, "SPRINT-README.md"), constants.COPYFILE_EXCL);
    copyFileSync(join(src, "Board/Presentation/WorkflowBoard.Desktop.Rust/WORKSPACES.md"),
      join(data, "WORKSPACES.md"), constants.COPYFILE_EXCL);
  }
  if (!windows && process.platform !== "win32") chmodSync(executable, 0o755);
  copyFileSync(join(src, "..", "LICENSE"), join(data, "LICENSE"), constants.COPYFILE_EXCL);
  writeFileSync(join(data, "THIRD-PARTY.txt"), licenses.text, { flag: "wx" });
  if (mac) writeFileSync(join(root, "Contents", "Info.plist"), plist(desktop.version), { flag: "wx" });
  if (mac && process.platform === "darwin") {
    // The linker's signature covers only the bare Mach-O. Seal the complete
    // staged app and report the bytes that will actually ship in the ZIP.
    run("/usr/bin/codesign", ["--force", "--sign", "-", "--timestamp=none", root]);
    run("/usr/bin/codesign", ["--verify", "--strict", root]);
    const sealed = readFileSync(executable);
    programs[0].size = sealed.length;
    programs[0].sha256 = createHash("sha256").update(sealed).digest("hex");
  }
  const report = archive(root, zip, executable);
  console.log(JSON.stringify({ target, version: desktop.version, executable, executableBytes: programs[0].size,
    programs: programs.map(({ name, size, sha256 }) => ({ name, size, sha256 })),
    zip, ...report, thirdPartyPackages: inventory.length, licenseReview: licenses.missing }));
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) packageDesktop();
