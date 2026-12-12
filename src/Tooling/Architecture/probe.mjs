// Run after restore. Build both controls outside the checkout using only local packages.
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { copyFileSync, mkdtempSync, readFileSync, readdirSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const src = fileURLToPath(new URL("../../", import.meta.url));
assert(process.argv[2], "Usage: node Tooling/Architecture/probe.mjs <existing scratch directory>");
const root = realpathSync(process.argv[2]);
const scratch = mkdtempSync(join(root, "archprecept-probe-"));
const packages = process.env.NUGET_PACKAGES || join(homedir(), ".nuget", "packages");

function build(parameter, restore) {
  writeFileSync(join(scratch, "Offer.cs"), `
using ArchPrecept.Contracts.Domain;
namespace Probe.Domains;
public sealed class Offer : IAggregateRoot<string>
{
    public string Id => "offer";
    public int Version => 1;
    public void Observe(System.${parameter} observation) { }
}
`);
  const result = spawnSync("dotnet", [
    "build", "Probe.Domains.csproj", "--no-incremental", "--verbosity", "quiet",
    ...(restore ? ["--source", packages] : ["--no-restore"]),
  ], { cwd: scratch, encoding: "utf8", windowsHide: true });
  if (result.error) throw result.error;
  const output = result.stdout + result.stderr;
  const reports = readdirSync(join(scratch, "obj")).filter(file => /^archprecept-.+\.sarif$/.test(file));
  assert.equal(reports.length, 1, output);
  const report = JSON.parse(readFileSync(join(scratch, "obj", reports[0]), "utf8"));
  const results = report.runs.flatMap(run => run.results);
  assert(results.some(entry => {
    const scope = entry.properties?.customProperties;
    return entry.ruleId === "APDDD0002" && scope?.type === "Probe.Domains.Offer" &&
      scope.diagnosticId === "APDDD1031" && scope.status === "applicable";
  }), "ArchPrecept did not recognize the test aggregate for APDDD1031.\n" + output);
  return { output, status: result.status, errors: results.filter(entry => entry.level === "error") };
}

try {
  for (const name of ["Directory.Build.props", "Directory.Packages.props", "archprecept.repository.xml"]) {
    copyFileSync(join(src, name), join(scratch, name));
  }
  writeFileSync(join(scratch, "Probe.Domains.csproj"), `<Project Sdk="Microsoft.NET.Sdk">
  <ItemGroup><PackageReference Include="ArchPrecept.Contracts.Domain" /></ItemGroup>
</Project>`);
  writeFileSync(join(scratch, "archprecept.project.xml"), `<ArchPrecept version="1" layer="domain">
  <Expected type="Probe.Domains.Offer" role="aggregate" />
</ArchPrecept>`);
  const valid = build("DateTimeOffset", true);
  assert.equal(valid.status, 0, valid.output);
  assert.equal(valid.errors.length, 0, valid.output);
  const invalid = build("TimeProvider", false);
  assert.equal(invalid.status, 1, invalid.output);
  assert.deepEqual(invalid.errors.map(entry => entry.ruleId), ["APDDD1031"], invalid.output);
  console.log("PASS ArchPrecept control: DateTimeOffset built, TimeProvider failed with APDDD1031.");
} finally {
  assert.equal(dirname(realpathSync(scratch)), root);
  rmSync(scratch, { recursive: true, force: true });
}
