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

test("a loaded analyzer with missing roles or invalid settings fails closed", () => {
  const scope = fields => ({ruleId:"APDDD0002",properties:{customProperties:fields}});
  const assembly = {scopeKind:"assembly",assembly:"Sources.Domains",layer:"domain",status:"configured"};
  const expected = {type:"SourceCatalog.Domains.CatalogSnapshot",role:"aggregate"};
  const inspect = results => analyzer(assembly.assembly, results, assembly.layer, [expected]);
  inspect([scope(assembly),scope({...expected,scopeKind:"type",status:"applicable"})]);
  assert.throws(() => inspect([scope(assembly)]), /did not recognize/);
  assert.throws(() => inspect([scope({...assembly,status:"not-evaluated"})]), /unevaluated/);
  assert.throws(() => inspect([{ruleId:"APDDD0001",level:"warning"}]), /configuration error/);
});
