import assert from "node:assert/strict";
import { basename } from "node:path";

export const groups = {
  ProductPlanning: ["ProductRegistry", "ProductBacklog"],
  ExternalSources: ["SourceObservation", "SourceArchive"],
  Delivery: ["Delivery"],
  WorkflowCollaboration: ["WorkflowCollaboration"],
  WorkRecords: ["WorkRecords"],
};

const applications = Object.keys(groups).map(group => group + ".Applications");
const persistence = Object.keys(groups).map(group => group + ".Sqlite");
const adapters = {
  "Board.Desktop.Performance": ["WorkflowBoard.Desktop"],
  "WorkflowBoard.Desktop": [...applications, "WorkflowBoard.Composition", "SprintSources.Http"],
  "WorkflowBoard.SprintCli": ["SprintSources.Http"],
  "SprintSources.Http": ["ExternalSources.Applications"],
  "Board.Performance": ["WorkflowBoard.Composition", "ProductPlanning.Applications", "WorkflowCollaboration.Applications"],
  SqliteSupport: [],
  "WorkflowBoard.Composition": ["SqliteSupport", ...persistence],
  "WorkflowBoard.GatewayAccess": [],
  "WorkflowBoard.Gateway": ["WorkflowBoard.GatewayAccess"],
  "SourceArchive.Files": [],
  "WorkRecords.Client": ["WorkRecords.Domains", "WorkRecords.Applications"],
  "WorkflowBoard.WebApi": [...applications, "WorkflowBoard.GatewayAccess", "WorkflowBoard.Composition", "SourceArchive.Files"],
};

// The solution mirrors the project parent directories and the folders containing loose files.
export function solutionFolders(xml) {
  const projects = [], files = [];
  for (const [, folder, body] of xml.matchAll(/<Folder\s+Name="\/([^"]+)\/"\s*>([\s\S]*?)<\/Folder>/g)) {
    for (const [, kind, path] of body.matchAll(/<(Project|File)\s+Path="([^"]+)"\s*\/>/g)) {
      const item = path.replaceAll("\\", "/");
      const expected = item.split("/").slice(0, kind === "Project" ? -2 : -1).join("/");
      assert.equal(folder, expected, item + ": expected solution folder /" + expected + "/");
      if (kind === "Project") projects.push(item);
      else files.push(item);
    }
  }
  assert.equal(projects.length + files.length, (xml.match(/<(?:Project|File)\b/g) ?? []).length,
    "Every project and file needs a solution folder");
  return { projects, files };
}

export function dependencies(project, references) {
  const [group, layer] = project.split(".");
  if (layer === "Domains" || layer === "Applications") {
    assert(Object.hasOwn(groups, group), project + ": unknown business group");
    assert.deepEqual(references, layer === "Domains" ? [] : [group + ".Domains"],
      project + ": invalid dependency direction");
  } else if (layer === "Sqlite") {
    assert(persistence.includes(project), project + ": unknown SQLite adapter");
    assert.deepEqual([...references].sort(), [group + ".Applications", "SqliteSupport"].sort(),
      project + ": invalid dependency for SQLite adapter");
  } else if (project.endsWith(".Tests")) {
    assert(!references.some(ref => ref.endsWith(".Tests")), project + ": depends on another test project");
  } else {
    assert(Object.hasOwn(adapters, project), project + ": unclassified project");
    for (const ref of references) {
      assert(adapters[project].includes(ref), project + " must not reference " + ref);
    }
    if (project === "WorkflowBoard.Composition") {
      for (const ref of adapters[project]) {
        assert(references.includes(ref), project + ": missing reference to " + ref);
      }
    }
  }
}

// Inspect the restored assets so private compile dependencies still ship with the host.
export function webApiStorage(target, host = "Web API") {
  const libraries = Object.values(target);
  for (const name of [...persistence, "SqliteSupport", "Microsoft.Data.Sqlite"]) {
    const contains = files => Object.keys(files ?? {}).some(path => basename(path) === name + ".dll");
    assert(!libraries.some(library => contains(library.compile)), host + " must not compile against " + name);
    assert(libraries.some(library => contains(library.runtime)), host + " missing runtime assembly " + name);
  }
}

// Match both the project and the writer. A same-named file in another
// assembly must not gain access to the table.
const writers = [
  [/^(?:products|registry_operations|registry_pages)$/, "ProductPlanning", "ProductRegistry", "SqliteProductRegistry"],
  [/^backlog_operations$/, "ProductPlanning", "ProductBacklog", "SqliteProductBacklog"],
  [/^sprint_calendars$/, "ProductPlanning", "SprintCalendar", "SqliteSprintCalendar"],
  [/^(?:product_catalog|catalog_operations)$/, "ExternalSources", "SourceObservation", "SqliteProductCatalog"],
  [/^source_replica_/, "ExternalSources", "SourceArchive", "SqliteSourceReplica"],
  [/^collaboration_/, "WorkflowCollaboration", "WorkflowCollaboration", "SqliteCollaboration"],
  [/^(?:deliveries|delivery_operations)$/, "Delivery", "Delivery", "SqliteDelivery"],
  [/^record_/, "WorkRecords", "WorkRecords", "SqliteWorkRecords"],
];

function checkWrites(project, file, sql) {
  if (project === "SqliteSupport" || project === "WorkflowBoard.Composition") {
    assert(!/\b(?:select\b.*\bfrom|create table|alter table|drop table|insert|replace into|update|delete from)\b/.test(sql),
      project + ": SQL belongs in a domain adapter");
  }
  const writes = /\b(insert(?: or \w+)? into|replace into|delete from|update(?: or \w+)?|create table(?: if not exists)?|alter table|drop table(?: if exists)?) (?:main\.)?(\w+)\b/g;
  for (const match of sql.matchAll(writes)) {
    const [, action, table] = match;
    const writer = writers.find(([pattern]) => pattern.test(table));
    if (!writer) continue;
    const [, group, owner, type] = writer;
    if (project === "ProductPlanning.Sqlite" && file === "ProductBacklog/SqliteProductBacklog.cs") {
      if (table === "products" && /^update (?:main\.)?products set backlog\s*=\s*[$:@]\w+ where\b/.test(sql.slice(match.index))) continue;
      if (table === "sprint_calendars" && action === "create table") continue; // Atomic legacy split
    }
    const correctType = basename(file).split(".")[0] === type;
    const correctModule = groups[group].length === 1 || file.startsWith((owner === "SprintCalendar" ? "ProductBacklog" : owner) + "/");
    assert(project === group + ".Sqlite" && correctType && correctModule, file + ": " + table + " writes belong to " + owner);
  }
}

// Inspect explicit references and literal SQL in Board's C# sources. This lexical check
// cannot establish ownership of dynamically assembled statements or generated code.
export function sourceBoundary(project, file, source) {
  const strings = [];
  const code = source.replace(/\/\/[^\n]*|\/\*[\s\S]*?\*\/|("{3,})[\s\S]*?\1|@"(?:""|[^"])*"|"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])+'/g, token => {
    if (token.startsWith('"') || token.startsWith('@"')) strings.push(token);
    return " ";
  });
  const [group, layer] = project.split(".");
  const modules = groups[group];
  if (modules?.length === 1 && layer === "Sqlite") {
    assert(code.includes("namespace " + project + ";"), file + ": expected namespace " + project);
  }
  if (modules?.length > 1) {
    const [owner] = file.split("/");
    assert(modules.includes(owner), file + ": expected a source file in a named module");
    const names = Array.from(code.matchAll(/\bnamespace\s+([\w.]+)/g), match => match[1]);
    const expected = owner + "." + layer;
    assert(names.length && names.every(name => name === expected || name.startsWith(expected + ".")),
      file + ": expected namespace " + expected);
    for (const sibling of modules.filter(module => module !== owner)) {
      assert(!new RegExp("\\b" + sibling + "\\s*(?:\\.|;)").test(code), file + ": references " + sibling);
    }
    assert(!/\bglobal\s+using\b/.test(code), file + ": global imports would leak across modules");
  }

  if (project === "SourceArchive.Files") {
    assert(!/\bSourceObservation\s*(?:\.|;)/.test(code), file + ": references SourceObservation");
  }

  for (const literal of strings) {
    // Ordinary C# literals can separate SQL tokens with escaped whitespace.
    // Verbatim and raw literals keep their backslashes.
    const text = literal.startsWith('@"') || literal.startsWith('"""')
      ? literal : literal.replace(/\\[nrt]/g, " ");
    const sql = text.replace(/["\\\[\]\x60]/g, "").replace(/\s+/g, " ").toLowerCase()
      .replace(/\bmain ?\. ?/g, "main.");
    checkWrites(project, file, sql);
  }
}

function scopeRows(results) {
  return results.filter(entry => entry.ruleId === "APDDD0002" && !entry.suppressions?.length)
    .map(entry => entry.properties.customProperties);
}

// ArchPrecept 0.3 emits member checks for APDDD1031 on Expected aggregates and entities.
// A type-level "applicable" row alone does not establish that any method was checked.
export function clockParameterChecks(results, type, role) {
  const rows = scopeRows(results).filter(row =>
    row.type === type && row.role === role && row.diagnosticId === "APDDD1031");
  const declarations = rows.filter(row => row.scopeKind === "type");
  const methods = rows.filter(row => row.scopeKind === "member" && row.status === "evaluated");
  assert.equal(declarations.length, 1, type + ": expected one APDDD1031 type scope");
  if (declarations[0].status === "not-applicable") {
    assert.equal(methods.length, 0, type + ": conflicting APDDD1031 evidence");
    return 0;
  }
  assert.equal(declarations[0].status, "applicable", type + ": APDDD1031 unavailable");
  assert(methods.length > 0, type + ": missing APDDD1031 method checks");
  return methods.length;
}

// Each module in a shared assembly owns a storage port. Checking only the remaining
// Expected items would silently accept a module losing both XML declarations.
function sharedRepositories(project, expected, mappings) {
  const modules = groups[project.split(".")[0]] ?? [];
  if (!project.endsWith(".Applications") || modules.length < 2) return;
  const ports = expected.filter(item => item.role === "repository");
  const roles = mappings.filter(item => item.name === "repository");
  for (const module of modules) {
    assert(ports.some(port => port.type.startsWith(module + ".Applications.")),
      project + ": missing repository for " + module);
  }
  for (const {type} of ports) {
    assert.equal(roles.filter(role => role.metadataName === type && role.assembly === project).length, 1,
      project + ": expected one direct repository mapping for " + type);
  }
  assert.equal(roles.length, ports.length, project + ": unexpected repository mapping");
}

export function analyzer(project, results, layer, expected, mappings = []) {
  const scopes = scopeRows(results);
  const assembly = scopes.find(scope => scope.scopeKind === "assembly");
  assert(!results.some(entry => entry.ruleId === "APDDD0001" || entry.level === "error"),
    project + ": compiler or ArchPrecept configuration error");
  assert(assembly?.assembly === project && assembly.layer === layer &&
    ["configured", "no-recognized-roles"].includes(assembly.status),
    project + ": missing or unevaluated ArchPrecept configuration for " + layer);
  sharedRepositories(project, expected, mappings);
  if (persistence.includes(project)) {
    const [group] = project.split(".");
    for (const module of groups[group]) {
      assert(expected.some(item => item.role === "repository" && item.type.startsWith(module + ".Sqlite.")),
        project + ": missing repository for " + module);
    }
  }
  if (project.endsWith(".Domains") || project.endsWith(".Applications") || persistence.includes(project)) {
    const role = project.endsWith(".Domains") ? "aggregate" : "repository";
    assert(expected.some(item => item.role === role), project + ": no declared " + role);
  }
  let methods = 0, observed = 0, noTargets = 0;
  for (const {type, role} of expected) {
    assert(assembly.status === "configured" && scopes.some(scope =>
      scope.scopeKind === "type" && scope.type === type && scope.role === role &&
      ["applicable", "not-applicable"].includes(scope.status)),
      project + ": ArchPrecept did not recognize " + type + " as " + role);
    if (role === "aggregate" || role === "entity") {
      const count = clockParameterChecks(results, type, role);
      methods += count;
      if (count) observed++;
      else noTargets++;
    }
  }
  return {status: assembly.status, methods, observed, noTargets};
}
