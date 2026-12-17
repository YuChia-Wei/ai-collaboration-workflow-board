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
const adapters = {
  "WorkflowBoard.GatewayAccess": [],
  "WorkflowBoard.Gateway": ["WorkflowBoard.GatewayAccess"],
  "WorkflowBoard.Sqlite": applications,
  "SourceArchive.Files": [],
  "WorkRecords.Client": ["WorkRecords.Domains", "WorkRecords.Applications"],
  "WorkflowBoard.WebApi": [...applications, "WorkflowBoard.GatewayAccess", "WorkflowBoard.Sqlite", "SourceArchive.Files"],
};

export function dependencies(project, references) {
  const [group, layer] = project.split(".");
  if (layer === "Domains" || layer === "Applications") {
    assert(Object.hasOwn(groups, group), project + ": unknown business group");
    assert.deepEqual(references, layer === "Domains" ? [] : [group + ".Domains"],
      project + ": invalid dependency direction");
  } else if (project.endsWith(".Tests")) {
    assert(!references.some(ref => ref.endsWith(".Tests")), project + ": depends on another test project");
  } else {
    assert(Object.hasOwn(adapters, project), project + ": unclassified project");
    for (const ref of references) {
      assert(adapters[project].includes(ref), project + " must not reference " + ref);
    }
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
    const externalWrites = /\b(?:insert(?: or \w+)? into|replace into|delete from|update(?: or \w+)?) (?:main\.)?(product_catalog|catalog_operations|source_replica_\w+)\b/g;
    for (const [, table] of sql.matchAll(externalWrites)) {
      const archive = table.startsWith("source_replica_");
      const writer = archive ? /^SqliteSourceReplica(?:\.\w+)?\.cs$/ : /^SqliteProductCatalog\.cs$/;
      assert(project === "WorkflowBoard.Sqlite" && writer.test(basename(file)),
        file + ": " + table + " writes belong to " + (archive ? "SourceArchive" : "SourceObservation"));
    }
    if (/\b(?:insert(?: or \w+)? into|replace into|delete from|update(?: or \w+)?) (?:main\.)?sprint_calendars\b/.test(sql)) {
      assert(project === "WorkflowBoard.Sqlite" && basename(file) === "SqliteSprintCalendar.cs",
        file + ": sprint_calendars writes belong to SprintCalendar");
    }
    if (project === "WorkflowBoard.Sqlite" && basename(file) === "SqliteProductRegistry.cs") continue;
    const writes = /\b(?:insert(?: or \w+)? into|replace into|delete from|update(?: or \w+)?) (?:main\.)?products\b/g;
    for (const write of sql.matchAll(writes)) {
      const backlog = project === "WorkflowBoard.Sqlite" && basename(file) === "SqliteProductBacklog.cs" &&
        /^update products set backlog\s*=\s*[$:@]\w+ where\b/.test(sql.slice(write.index));
      assert(backlog, file + ": products writes belong to ProductRegistry except for the backlog column");
    }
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
  if (project.endsWith(".Domains") || project.endsWith(".Applications") || project === "WorkflowBoard.Sqlite") {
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
