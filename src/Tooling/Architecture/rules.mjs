import assert from "node:assert/strict";
import { basename } from "node:path";

export const groups = {
  ProductPlanning: ["ProductRegistry", "ProductBacklog"],
  Sources: ["SourceCatalog", "SourceReplica"],
  Delivery: ["Delivery"],
  WorkflowCollaboration: ["WorkflowCollaboration"],
  WorkRecords: ["WorkRecords"],
};

const applications = Object.keys(groups).map(group => group + ".Applications");
const adapters = {
  "WorkflowBoard.GatewayAccess": [],
  "WorkflowBoard.Gateway": ["WorkflowBoard.GatewayAccess"],
  "WorkflowBoard.Sqlite": applications,
  "SourceCatalog.Files": ["Sources.Domains", "Sources.Applications"],
  "WorkRecords.Client": ["WorkRecords.Domains", "WorkRecords.Applications"],
  "WorkflowBoard.WebApi": [...applications, "WorkflowBoard.GatewayAccess", "WorkflowBoard.Sqlite", "SourceCatalog.Files"],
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
    const parts = file.split("/");
    const owner = parts.length === 1 ? group : parts[0];
    if (owner === group) {
      assert(layer === "Applications" && /\binterface\s+\w+Repository\s*{\s*}/.test(code),
        file + ": only the ArchPrecept repository marker belongs at the shared root");
    } else {
      assert(modules.includes(owner), file + ": unknown module");
    }
    const names = Array.from(code.matchAll(/\bnamespace\s+([\w.]+)/g), match => match[1]);
    const expected = owner + "." + layer;
    assert(names.length && names.every(name => name === expected || name.startsWith(expected + ".")),
      file + ": expected namespace " + expected);
    for (const sibling of modules.filter(module => module !== owner)) {
      assert(!new RegExp("\\b" + sibling + "\\s*(?:\\.|;)").test(code), file + ": references " + sibling);
    }
    assert(!/\bglobal\s+using\b/.test(code), file + ": global imports would leak across modules");
  }

  for (const literal of strings) {
    const sql = literal.replace(/["\\\[\]\x60]/g, "").replace(/\s+/g, " ").toLowerCase();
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

export function analyzer(project, results, layer, expected) {
  const scopes = results.filter(entry => entry.ruleId === "APDDD0002").map(entry => entry.properties.customProperties);
  const assembly = scopes.find(scope => scope.scopeKind === "assembly");
  assert(!results.some(entry => entry.ruleId === "APDDD0001" || entry.level === "error"),
    project + ": compiler or ArchPrecept configuration error");
  assert(assembly?.assembly === project && assembly.layer === layer &&
    ["configured", "no-recognized-roles"].includes(assembly.status),
    project + ": missing or unevaluated ArchPrecept configuration for " + layer);
  if (project.endsWith(".Domains") || project.endsWith(".Applications") || project === "WorkflowBoard.Sqlite") {
    const role = project.endsWith(".Domains") ? "aggregate" : "repository";
    assert(expected.some(item => item.role === role), project + ": no declared " + role);
  }
  for (const {type, role} of expected) {
    assert(assembly.status === "configured" && scopes.some(scope =>
      scope.scopeKind === "type" && scope.type === type && scope.role === role &&
      ["applicable", "not-applicable"].includes(scope.status)),
      project + ": ArchPrecept did not recognize " + type + " as " + role);
  }
  return assembly.status;
}
