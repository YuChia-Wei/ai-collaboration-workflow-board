import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { basename, dirname, join, relative, resolve, sep } from "node:path";
import { fileURLToPath } from "node:url";
import { analyzer, dependencies, groups, solutionFolders, sourceBoundary, webApiStorage } from "./rules.mjs";

const root = fileURLToPath(new URL("../../", import.meta.url));
const configuration = process.argv[2] ?? "Debug";
const read = path => readFileSync(join(root, path), "utf8");
const xml = path => read(path).replace(/<!--[\s\S]*?-->/g, "");
const json = path => JSON.parse(read(path).replace(/^\uFEFF/, ""));
const name = path => basename(path, ".csproj");
const normalize = path => relative(root, path).split(sep).join("/");

// Read Board's simple literal XML items. Resolved MSBuild dependencies and versions
// come from NuGet restore below, including items supplied through imported props.
function items(text, tag) {
  return Array.from(text.matchAll(new RegExp("<" + tag + "\\b([^>]*)>", "gi")), match =>
    Object.fromEntries(Array.from(match[1].matchAll(/(\w+)\s*=\s*(["'])(.*?)\2/g), attr => [attr[1], attr[3]])));
}

function files(folder = "") {
  return readdirSync(join(root, folder), {withFileTypes: true}).flatMap(entry => {
    if (["bin", "obj", "node_modules", "dist", "App_Data", ".git"].includes(entry.name)) return [];
    const path = folder ? folder + "/" + entry.name : entry.name;
    return entry.isDirectory() ? files(path) : [path];
  });
}

const all = files();
const projects = all.filter(path => path.endsWith(".csproj"));
const solution = solutionFolders(xml("Board.slnx"));
assert.deepEqual(solution.projects.sort(), projects.sort(), "Board.slnx and the physical projects must match");
const testScript = path => path.startsWith("Tests/") && path.endsWith(".mjs");
assert.deepEqual(solution.files.filter(testScript).sort(), all.filter(testScript).sort(),
  "Board.slnx and the scripts under Tests must match");
const names = new Set(projects.map(name));
assert.equal(names.size, projects.length, "Duplicate project name");
for (const group of Object.keys(groups)) {
  for (const layer of ["Domains", "Applications", "Sqlite"]) {
    const project = group + "." + layer;
    assert(names.has(project), "Missing " + project);
    const area = layer === "Sqlite" ? "Infrastructure" : "DomainCore";
    const folder = group + "/" + area + "/" + project + "/";
    assert(projects.includes(folder + project + ".csproj"), "Project outside its group: " + project);
    for (const module of groups[group]) {
      const prefix = folder + (module === group ? "" : module + "/");
      assert(all.some(file => file.startsWith(prefix) && file.endsWith(".cs")), "Missing sources in " + prefix);
    }
  }
}

const central = "Directory.Packages.props";
assert.deepEqual(all.filter(file => basename(file) === central), [central], "Expected a single CPM version source");
const versions = xml(central);
const archPreceptVersion = versions.match(/<ArchPreceptVersion>([^<]+)<\/ArchPreceptVersion>/)?.[1];
assert(archPreceptVersion, "Expected a central ArchPrecept version");
const packages = items(versions, "PackageVersion").map(item => item.Include.toLowerCase());
assert.equal(packages.length, new Set(packages).size, "Duplicate central package version");
const resolved = new Map();
const withoutRoles = [];
let roles = 0;
let methods = 0, observed = 0, noTargets = 0;
for (const path of projects) {
  const project = name(path);
  const folder = dirname(path);
  const content = xml(path);
  const assets = json(join(folder, "obj/project.assets.json"));
  const restore = assets.project.restore;
  assert.equal(normalize(restore.projectPath), path, project + ": restore belongs to another project");
  assert.equal(restore.centralPackageVersionsManagementEnabled, true, project + ": CPM not enabled");
  assert(!/<PackageReference\b[^>]*\bVersion(?:Override)?\s*=|<VersionOverride\b/i.test(content),
    project + ": set all package versions in " + central);
  const config = xml(join(folder, "archprecept.project.xml"));
  const layer = items(config, "ArchPrecept")[0].layer;
  if (project.endsWith(".Domains")) assert.equal(layer, "domain", project);
  if (project.endsWith(".Applications")) assert.equal(layer, "application", project);
  if (project.endsWith(".Sqlite")) assert.equal(layer, "persistence", project);
  const expected = items(config, "Expected");
  const mappings = items(config, "Role");
  roles += expected.length;
  assert(restore.originalTargetFrameworks.length, project + ": missing target framework");
  for (const framework of restore.originalTargetFrameworks) {
    const refs = Object.values(restore.frameworks[framework].projectReferences).map(ref => normalize(ref.projectPath));
    for (const ref of refs) assert(projects.includes(ref), project + ": reference outside solution " + ref);
    const declared = items(content, "ProjectReference")
      .map(item => normalize(resolve(root, folder, item.Include.replaceAll("\\", "/"))));
    assert.deepEqual(declared.sort(), refs.sort(), project + ": update restore or check imported references");
    dependencies(project, refs.map(name));
    if (project === "WorkflowBoard.WebApi" || project === "WorkflowBoard.Desktop") webApiStorage(assets.targets[framework], project);
    const dependenciesById = assets.project.frameworks[framework].dependencies;
    assert(dependenciesById["ArchPrecept.Analyzers.Core"], project + ": missing ArchPrecept analyzer");
    for (const [id, dependency] of Object.entries(dependenciesById)) {
      if (dependency.autoReferenced) continue;
      assert(dependency.versionCentrallyManaged && packages.includes(id.toLowerCase()), project + ": unmanaged " + id);
      const key = Object.keys(assets.libraries).find(key => key.toLowerCase().startsWith(id.toLowerCase() + "/"));
      assert(key, project + ": missing restored package " + id);
      const version = key.split("/")[1];
      if (id.startsWith("ArchPrecept.")) {
        assert.equal(version, archPreceptVersion, project + ": restore " + id + " at the central version");
      }
      assert.equal(version, resolved.get(id) ?? version, project + ": divergent package " + id);
      resolved.set(id, version);
    }
    const sarif = json(join(folder, "obj", "archprecept-" + configuration + "-" + framework + ".sarif"));
    const evidence = analyzer(project, sarif.runs.flatMap(run => run.results), layer, expected, mappings);
    if (evidence.status === "no-recognized-roles") withoutRoles.push(project);
    methods += evidence.methods;
    observed += evidence.observed;
    noTargets += evidence.noTargets;
  }
  if (!project.endsWith(".Tests")) {
    for (const source of all.filter(file => file.startsWith(folder + "/") && file.endsWith(".cs"))) {
      sourceBoundary(project, source.slice(folder.length + 1), read(source));
    }
  }
}
console.log("PASS Board architecture:", projects.length, "projects,", resolved.size, "central packages,",
  roles, "expected ArchPrecept roles.");
console.log("ArchPrecept", archPreceptVersion, "APDDD1031:", methods, "method checks across",
  observed, "types,", noTargets, "types without targets.");
console.log("Loaded without recognized source roles:", withoutRoles.join(", ") || "none");
