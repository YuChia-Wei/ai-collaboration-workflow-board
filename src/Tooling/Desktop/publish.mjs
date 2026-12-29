import { spawnSync } from "node:child_process";
import { chmodSync, copyFileSync, existsSync, mkdirSync, readFileSync, renameSync, statSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";
import { archive } from "./zip.mjs";

const source = fileURLToPath(new URL("../../", import.meta.url));
const app = "WorkflowBoard.Desktop";
const targets = ["win-x64", "win-arm64", "osx-x64", "osx-arm64", "linux-x64", "linux-arm64"];

function infoPlist(version) {
  return `<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleExecutable</key><string>${app}</string>
  <key>CFBundleName</key><string>Workflow Board</string>
  <key>CFBundleIdentifier</key><string>io.github.yuchia-wei.workflowboard.desktop</string>
  <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>${version}</string>
  <key>CFBundleVersion</key><string>${version}</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
`;
}

function publish() {
  const { values } = parseArgs({ options: {
    rid: { type: "string" },
    output: { type: "string" },
    "no-restore": { type: "boolean" }
  } });
  const rid = values.rid;
  if (!targets.includes(rid) || !values.output?.trim()) {
    throw new Error("Usage: node Tooling/Desktop/publish.mjs --rid <" + targets.join("|") + "> --output <directory> [--no-restore]");
  }

  const mac = rid.startsWith("osx-");
  const windows = rid.startsWith("win-");
  const output = resolve(values.output);
  const release = join(output, "WorkflowBoard-" + rid);
  const zip = release + ".zip";
  if (existsSync(zip) || existsSync(release)) throw new Error("Choose a new output directory for " + rid);
  mkdirSync(output, { recursive: true });
  mkdirSync(release);
  const root = mac ? join(release, "Workflow Board.app") : release;
  const folder = mac ? join(root, "Contents", "MacOS") : root;
  const executable = join(folder, app + (windows ? ".exe" : ""));

  function publishProject(project) {
    const args = ["publish", project, "-c", "Release", "--runtime", rid, "--self-contained", "true",
      "--output", folder, "-p:PublishSingleFile=false", "-p:PublishTrimmed=false", "-p:DebugType=None", "-p:DebugSymbols=false"];
    if (values["no-restore"]) args.push("--no-restore");
    const result = spawnSync(process.env.DOTNET_HOST_PATH || "dotnet", args, {
      cwd: source, windowsHide: true, stdio: "inherit"
    });
    if (result.error) throw result.error;
    if (result.status !== 0) throw new Error("dotnet publish failed for " + project + " on " + rid);
  }
  publishProject(join("Board", "Presentation", app, app + ".csproj"));
  if (windows) {
    // Share the same self-contained runtime. Keep connection settings, credentials and data out of the package.
    copyFileSync(executable, join(folder, "WorkflowBoard.Sprints.exe"));
    publishProject(join("Clients", "WorkflowBoard.SprintCli", "WorkflowBoard.SprintCli.csproj"));
    renameSync(join(folder, "WorkflowBoard.SprintCli.exe"), join(folder, "wb-sprint.exe"));
    for (const name of ["wb-sprint.exe", "WorkflowBoard.SprintCli.dll", "WorkflowBoard.SprintCli.runtimeconfig.json",
      "WorkflowBoard.SprintCli.deps.json", "SprintSources.Http.dll"]) {
      if (!statSync(join(folder, name)).size) throw new Error("Empty sprint asset: " + name);
    }
    copyFileSync(join(source, "Clients", "WorkflowBoard.SprintCli", "README.md"), join(folder, "SPRINT-README.md"));
  }

  const deps = JSON.parse(readFileSync(join(folder, app + ".deps.json"), "utf8"));
  if (!deps.runtimeTarget.name.endsWith("/" + rid)) throw new Error("Unexpected runtime in desktop package.");
  const core = windows ? "coreclr.dll" : mac ? "libcoreclr.dylib" : "libcoreclr.so";
  for (const file of [executable, join(folder, core), join(folder, app + ".dll"),
    join(folder, "Microsoft.Data.Sqlite.dll"), join(folder, "Avalonia.Controls.dll")]) {
    if (!statSync(file).size) throw new Error("Empty publish asset: " + file);
  }
  if (!windows && process.platform !== "win32") chmodSync(executable, 0o755);

  if (mac) {
    const project = Object.keys(deps.libraries).find(id => id.startsWith(app + "/"));
    const version = project?.split("/")[1].match(/^\d+\.\d+\.\d+/)?.[0];
    if (!version) throw new Error("Missing application version.");
    writeFileSync(join(root, "Contents", "Info.plist"), infoPlist(version), { flag: "wx" });
  }

  const metadata = archive(root, zip, executable);
  console.log(JSON.stringify({ rid, executable, zip, ...metadata }));
}

try {
  publish();
} catch (error) {
  console.error(error.message);
  process.exitCode = 1;
}
