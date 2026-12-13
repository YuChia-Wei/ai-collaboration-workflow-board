import assert from "node:assert/strict";
import { test } from "node:test";
import { analyzer, dependencies, sourceBoundary } from "./rules.mjs";

test("core layers reject outward references and references to a different group", () => {
  dependencies("Delivery.Applications", ["Delivery.Domains"]);
  assert.throws(() => dependencies("Delivery.Domains", ["WorkflowBoard.Sqlite"]), /invalid dependency/);
  assert.throws(() => dependencies("WorkRecords.Applications", ["Delivery.Domains"]), /invalid dependency/);
});

test("sharing an assembly does not authorize sibling imports or qualified references", () => {
  const inspect = source => sourceBoundary("ProductPlanning.Applications", "ProductRegistry/Create.cs",
    "namespace ProductRegistry.Applications;\n" + source);
  inspect('class Create { string Name => "ProductBacklog.Domains"; } // ProductBacklog.Domains');
  assert.throws(() => inspect("using Other = global::ProductBacklog.Domains;"), /references ProductBacklog/);
  assert.throws(() => sourceBoundary("Sources.Domains", "SourceReplica/Projection.cs",
    "namespace SourceReplica.Domains;\nrecord Projection(SourceCatalog.Domains.CatalogSnapshot Snapshot);"),
    /references SourceCatalog/);
});

test("shared application assemblies no longer allow repository markers at the root", () => {
  for (const group of ["ProductPlanning", "Sources"]) {
    assert.throws(() => sourceBoundary(group + ".Applications", "ISharedRepository.cs",
      "namespace " + group + ".Applications; public interface ISharedRepository { }"), /module/);
  }
});

test("only the registry can create products or change their identity fields", () => {
  const inspect = (file, sql) => sourceBoundary("WorkflowBoard.Sqlite", file, 'cmd.CommandText = """\n' + sql + '\n""";');
  inspect("SqliteProductBacklog.cs", "UPDATE products SET backlog = $value WHERE id = $id");
  inspect("SqliteProductRegistry.cs", "UPDATE products SET name = $name WHERE id = $id");
  assert.throws(() => inspect("SqliteCollaboration.cs", 'INSERT INTO "products"(id,name) VALUES ($id,$name)'), /writes belong/);
  assert.throws(() => inspect("SqliteProductBacklog.cs",
    "UPDATE products SET backlog = $value,\nrevision = revision + 1 WHERE id = $id"), /writes belong/);
});

test("calendar and backlog writers cannot change one another's storage", () => {
  const inspect = (file, sql) => sourceBoundary("WorkflowBoard.Sqlite", file, 'cmd.CommandText = """\n' + sql + '\n""";');
  inspect("SqliteSprintCalendar.cs", "INSERT INTO sprint_calendars(product_id, body) VALUES ($id, $body)");
  assert.throws(() => inspect("SqliteProductBacklog.cs", "UPDATE sprint_calendars SET body = $body"), /writes belong/);
  assert.throws(() => inspect("SqliteProductRegistry.cs", "DELETE FROM main.sprint_calendars"), /writes belong/);
  assert.throws(() => inspect("SqliteSprintCalendar.cs", "UPDATE products SET backlog = $data WHERE id = $id"), /writes belong/);
});

const scope = fields => ({ruleId: "APDDD0002", properties: {customProperties: fields}});
const assembly = {scopeKind: "assembly", assembly: "Sources.Domains", layer: "domain", status: "configured"};
const aggregate = {type: "SourceCatalog.Domains.CatalogSnapshot", role: "aggregate"};
const clock = {...aggregate, diagnosticId: "APDDD1031"};
const applicable = scope({...clock, scopeKind: "type", status: "applicable"});
const method = {...clock, scopeKind: "member", status: "evaluated"};
const inspect = (...rows) => analyzer(assembly.assembly, [scope(assembly), ...rows], assembly.layer, [aggregate]);

test("shared applications map each module's repository directly and verify both contracts", () => {
  const project = "Sources.Applications";
  const types = ["SourceCatalog.Applications.IProductCatalog", "SourceReplica.Applications.ISourceReplica"];
  const expected = types.map(type => ({type, role: "repository"}));
  const mappings = types.map(metadataName => ({name: "repository", metadataName, assembly: project}));
  const results = [
    scope({scopeKind: "assembly", assembly: project, layer: "application", status: "configured"}),
    ...expected.map(item => scope({...item, scopeKind: "type", status: "not-applicable", roleEvidence: "configured-contract"})),
  ];
  const check = (items, roles) => analyzer(project, results, "application", items, roles);
  check(expected, mappings);
  assert.throws(() => check(expected.slice(1), mappings.slice(1)), /SourceCatalog/);
  assert.throws(() => check(expected, mappings.slice(1)), /IProductCatalog/);
  assert.throws(() => check(expected, [mappings[0], {...mappings[1], assembly: "Other"}]), /ISourceReplica/);
  assert.throws(() => check(expected, [...mappings, mappings[0]]), /IProductCatalog/);
  assert.throws(() => check(expected, [...mappings, {...mappings[0], metadataName: "Other"}]), /unexpected repository/);
  assert.throws(() => analyzer(project, results.slice(0, 2), "application", expected, mappings), /ISourceReplica/);
});

test("a loaded analyzer with missing roles or invalid settings fails closed", () => {
  assert.throws(() => inspect(), /did not recognize/);
  assert.throws(() => analyzer(assembly.assembly, [scope({...assembly, status: "not-evaluated"})],
    assembly.layer, [aggregate]), /unevaluated/);
  assert.throws(() => inspect({ruleId: "APDDD0001", level: "warning"}), /configuration error/);
});

test("APDDD1031 needs execution evidence for the same type, role and diagnostic", () => {
  assert.throws(() => inspect(applicable), /APDDD1031/);
  for (const mismatch of [{type: "Other"}, {role: "entity"}, {diagnosticId: "APDDD1030"}, {status: "not-evaluated"}]) {
    assert.throws(() => inspect(applicable, scope({...method, ...mismatch})), /APDDD1031/);
  }
  assert.throws(() => inspect(applicable, {...scope(method), suppressions: [{kind: "inSource"}]}), /APDDD1031/);
  assert.equal(inspect(applicable, scope(method)).methods, 1);
});

test("no APDDD1031 targets is distinct from missing or disabled coverage", () => {
  const other = scope({...clock, scopeKind: "type", diagnosticId: "APDDD1030", status: "applicable"});
  const noTargets = scope({...clock, scopeKind: "type", status: "not-applicable"});
  assert.throws(() => inspect(other), /APDDD1031/);
  assert.throws(() => inspect(other, scope({...clock, scopeKind: "type", status: "disabled"})), /APDDD1031/);
  assert.throws(() => inspect(noTargets, scope(method)), /APDDD1031/);
  assert.equal(inspect(noTargets).noTargets, 1);
  assert.equal(inspect(noTargets).methods, 0);
});
