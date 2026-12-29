import assert from "node:assert/strict";
import { test } from "node:test";
import { analyzer, dependencies, sourceBoundary, solutionFolders, webApiStorage } from "./rules.mjs";

function givenProject(name, ...references) {
  return { name, references };
}

function whenCheckingDependencies(project) {
  return checkResult(() => dependencies(project.name, project.references));
}

function checkResult(check) {
  try {
    return { value: check() };
  } catch (error) {
    return { error };
  }
}

function thenAllowed(result) {
  assert.ifError(result.error);
}

function thenRejected(result, reason) {
  assert.ok(result.error instanceof assert.AssertionError);
  assert.match(result.error.message, reason);
}

test("The desktop uses composed services without loading the HTTP host or a SQLite adapter", () => {
  const desktop = givenProject("WorkflowBoard.Desktop", "WorkflowBoard.Composition", "ProductPlanning.Applications");
  const benchmark = givenProject("Board.Desktop.Performance", "WorkflowBoard.Desktop");
  thenAllowed(whenCheckingDependencies(desktop));
  thenAllowed(whenCheckingDependencies(benchmark));
  for (const reference of ["ProductPlanning.Sqlite", "WorkflowBoard.WebApi", "WorkflowBoard.Gateway", "Board.Desktop.Performance"]) {
    thenRejected(whenCheckingDependencies(givenProject(desktop.name, reference)), /must not reference/);
  }
});

test("Sprint clients share a transport without access to the desktop database or web host", () => {
  const client = givenProject("WorkflowBoard.SprintCli", "SprintSources.Http");
  const adapter = givenProject("SprintSources.Http", "ExternalSources.Applications");
  const desktop = givenProject("WorkflowBoard.Desktop", "SprintSources.Http");
  for (const project of [client, adapter, desktop]) thenAllowed(whenCheckingDependencies(project));
  for (const project of [client, adapter]) {
    for (const ref of ["WorkflowBoard.Composition", "ExternalSources.Sqlite", "WorkflowBoard.WebApi", "WorkflowBoard.Desktop"]) {
      thenRejected(whenCheckingDependencies(givenProject(project.name, ref)), /must not reference/);
    }
  }
  thenRejected(whenCheckingDependencies(givenProject("WorkflowBoard.WebApi", "SprintSources.Http")), /must not reference/);
});

test("Performance tests use composed applications and stay out of the service dependency graph", () => {
  const probe = givenProject("Board.Performance", "WorkflowBoard.Composition", "ProductPlanning.Applications");
  const shortcut = givenProject("Board.Performance", "ProductPlanning.Sqlite");
  const runtime = givenProject("WorkflowBoard.WebApi", "Board.Performance");

  const measured = whenCheckingDependencies(probe);
  const bypassed = whenCheckingDependencies(shortcut);
  const deployed = whenCheckingDependencies(runtime);

  thenAllowed(measured);
  thenRejected(bypassed, /must not reference/);
  thenRejected(deployed, /must not reference/);
});

test("Core layers depend only on their own domain", () => {
  const valid = givenProject("Delivery.Applications", "Delivery.Domains");
  const outward = givenProject("Delivery.Domains", "Delivery.Sqlite");
  const foreign = givenProject("WorkRecords.Applications", "Delivery.Domains");

  const validResult = whenCheckingDependencies(valid);
  const outwardResult = whenCheckingDependencies(outward);
  const foreignResult = whenCheckingDependencies(foreign);

  thenAllowed(validResult);
  thenRejected(outwardResult, /invalid dependency/);
  thenRejected(foreignResult, /invalid dependency/);
});

test("Each SQLite adapter has one business owner, even when a transaction spans products and workflows", () => {
  for (const group of ["ProductPlanning", "Delivery", "ExternalSources", "WorkflowCollaboration", "WorkRecords"]) {
    const adapter = givenProject(group + ".Sqlite", "SqliteSupport", group + ".Applications");
    const peer = group === "ProductPlanning" ? "ExternalSources" : "ProductPlanning";

    const adapterResult = whenCheckingDependencies(adapter);
    thenAllowed(adapterResult);
    for (const leak of [peer + ".Sqlite", peer + ".Applications", "WorkflowBoard.Composition", "WorkflowBoard.WebApi"]) {
      const coupled = givenProject(adapter.name, ...adapter.references, leak);
      const coupledResult = whenCheckingDependencies(coupled);
      thenRejected(coupledResult, /invalid dependency/);
    }
  }
  const sharedWithPolicy = givenProject("SqliteSupport", "ProductPlanning.Applications");
  const sharedWithPolicyResult = whenCheckingDependencies(sharedWithPolicy);
  thenRejected(sharedWithPolicyResult, /must not reference/);
});

test("Board composes all five stores and leaves business rules to their owners", () => {
  const composition = givenProject("WorkflowBoard.Composition", "ProductPlanning.Sqlite", "ExternalSources.Sqlite",
    "Delivery.Sqlite", "WorkflowCollaboration.Sqlite", "WorkRecords.Sqlite", "SqliteSupport");
  const missingRecords = givenProject(composition.name, ...composition.references.filter(ref => ref !== "WorkRecords.Sqlite"));
  const reachingIntoDelivery = givenProject(composition.name, ...composition.references, "Delivery.Domains");

  const compositionResult = whenCheckingDependencies(composition);
  const missingRecordsResult = whenCheckingDependencies(missingRecords);
  const reachingIntoDeliveryResult = whenCheckingDependencies(reachingIntoDelivery);

  thenAllowed(compositionResult);
  thenRejected(missingRecordsResult, /missing reference/);
  thenRejected(reachingIntoDeliveryResult, /must not reference/);
});

function givenDeliveryAdapterIn(folder) {
  return '<Solution><Folder Name="/' + folder + '/">' +
    '<Project Path="Delivery/Infrastructure/Delivery.Sqlite/Delivery.Sqlite.csproj" /></Folder></Solution>';
}

function whenOpeningSolution(xml) {
  return checkResult(() => solutionFolders(xml));
}

test("The solution shows each project under its physical folder", () => {
  const correct = givenDeliveryAdapterIn("Delivery/Infrastructure");
  const misleading = givenDeliveryAdapterIn("Board/Infrastructure");

  const correctResult = whenOpeningSolution(correct);
  const misleadingResult = whenOpeningSolution(misleading);

  thenAllowed(correctResult);
  thenRejected(misleadingResult, /solution folder/);
});

function givenPerformanceScriptIn(folder) {
  return '<Solution><Folder Name="/' + folder + '/">' +
    '<File Path="Tests/Performance/run.mjs" /></Folder></Solution>';
}

test("A performance script belongs to its physical test folder without becoming a project", () => {
  const correct = givenPerformanceScriptIn("Tests/Performance");
  const hiddenAmongJourneys = givenPerformanceScriptIn("Tests/Acceptance");

  const open = whenOpeningSolution(correct);
  const misplaced = whenOpeningSolution(hiddenAmongJourneys);

  thenOnlyTheScriptIsVisible(open);
  thenRejected(misplaced, /solution folder/);
});

function thenOnlyTheScriptIsVisible(open) {
  thenAllowed(open);
  assert.deepEqual(open.value, { projects: [], files: ["Tests/Performance/run.mjs"] });
}

function givenSource(project, module, file, text) {
  const layer = project.split(".")[1];
  const folder = module && !project.startsWith(module + ".") ? module + "/" : "";
  const prefix = module ? "namespace " + module + "." + layer + ";\n" : "";
  return { project, file: folder + file, text: prefix + text };
}

function whenCheckingSource(source) {
  return checkResult(() => sourceBoundary(source.project, source.file, source.text));
}

test("Planning modules reject sibling imports but allow a name in a comment or string", () => {
  for (const layer of ["Applications", "Domains", "Sqlite"]) {
    const givenRegistry = code => givenSource("ProductPlanning." + layer, "ProductRegistry", "Create.cs", code);
    const description = givenRegistry('class Create { string Name => "ProductBacklog.Domains"; } // ProductBacklog.Domains');
    const dependency = givenRegistry("using Other = global::ProductBacklog.Domains;");

    const descriptionResult = whenCheckingSource(description);
    const dependencyResult = whenCheckingSource(dependency);

    thenAllowed(descriptionResult);
    thenRejected(dependencyResult, /references ProductBacklog/);
  }
});

test("Observation and archive cannot reach into each other through shared assemblies or the file reader", () => {
  const applications = givenProject("ExternalSources.Applications", "ExternalSources.Domains");
  const unknown = givenProject("Sources.Applications", "Sources.Domains");
  const coupledFiles = givenProject("SourceArchive.Files", "ExternalSources.Applications");
  const importInFiles = givenSource("SourceArchive.Files", "SourceArchive", "Reader.cs", "using SourceObservation.Domains;");

  const applicationsResult = whenCheckingDependencies(applications);
  const unknownResult = whenCheckingDependencies(unknown);
  const coupledFilesResult = whenCheckingDependencies(coupledFiles);
  const importInFilesResult = whenCheckingSource(importInFiles);

  thenAllowed(applicationsResult);
  thenRejected(unknownResult, /unknown business group/);
  thenRejected(coupledFilesResult, /must not reference/);
  thenRejected(importInFilesResult, /references SourceObservation/);
  for (const layer of ["Domains", "Applications", "Sqlite"]) {
    const givenReader = (owner, code) => givenSource("ExternalSources." + layer, owner, "Reader.cs", code);
    const qualified = givenReader("SourceArchive", "record Reader(SourceObservation.Domains.CatalogSnapshot Snapshot);");
    const alias = givenReader("SourceObservation", "using Archive = global::SourceArchive.Domains;");

    const observation = givenReader("SourceObservation", "class Reader {}");
    const archive = givenReader("SourceArchive", "class Reader {}");

    const observationResult = whenCheckingSource(observation);
    const archiveResult = whenCheckingSource(archive);
    const qualifiedResult = whenCheckingSource(qualified);
    const aliasResult = whenCheckingSource(alias);

    thenAllowed(observationResult);
    thenAllowed(archiveResult);
    thenRejected(qualifiedResult, /references SourceObservation/);
    thenRejected(aliasResult, /references SourceArchive/);
  }
});

function givenWebApiAssets({ visible, missing } = {}) {
  const storage = ["SqliteSupport", "ProductPlanning.Sqlite", "Delivery.Sqlite", "WorkRecords.Sqlite",
    "ExternalSources.Sqlite", "WorkflowCollaboration.Sqlite", "Microsoft.Data.Sqlite"];
  return Object.fromEntries(storage.map(name => [name + "/1.0", {
    compile: { ["bin/" + (name === visible ? name + ".dll" : "_._")]: {} },
    runtime: name === missing ? {} : { ["bin/" + name + ".dll"]: {} },
  }]));
}

function whenCheckingWebAccess(assets) {
  return checkResult(() => webApiStorage(assets));
}

test("Web API can run each store but cannot compile against a SQLite adapter or the database driver", () => {
  const isolated = givenWebApiAssets();
  const leakedStore = givenWebApiAssets({ visible: "Delivery.Sqlite" });
  const leakedDriver = givenWebApiAssets({ visible: "Microsoft.Data.Sqlite" });
  const missingStore = givenWebApiAssets({ missing: "WorkRecords.Sqlite" });
  const coupled = givenProject("WorkflowBoard.WebApi", "Delivery.Sqlite");

  const isolatedResult = whenCheckingWebAccess(isolated);
  const leakedStoreResult = whenCheckingWebAccess(leakedStore);
  const leakedDriverResult = whenCheckingWebAccess(leakedDriver);
  const missingStoreResult = whenCheckingWebAccess(missingStore);
  const coupledResult = whenCheckingDependencies(coupled);

  thenAllowed(isolatedResult);
  thenRejected(leakedStoreResult, /compile.*Delivery/);
  thenRejected(leakedDriverResult, /compile.*Microsoft/);
  thenRejected(missingStoreResult, /runtime.*WorkRecords/);
  thenRejected(coupledResult, /must not reference/);
});

test("Shared assemblies cannot put a storage contract or implementation outside its module", () => {
  for (const group of ["ProductPlanning", "ExternalSources"]) {
    for (const layer of ["Applications", "Sqlite"]) {
      const marker = givenSource(group + "." + layer, null, "ISharedRepository.cs", "public interface ISharedRepository { }");
      const markerResult = whenCheckingSource(marker);
      thenRejected(markerResult, /module/);
    }
  }
});

const writers = {
  registry: ["ProductPlanning.Sqlite", "ProductRegistry", "SqliteProductRegistry.cs"],
  backlog: ["ProductPlanning.Sqlite", "ProductBacklog", "SqliteProductBacklog.cs"],
  calendar: ["ProductPlanning.Sqlite", "ProductBacklog", "SqliteSprintCalendar.cs"],
  observation: ["ExternalSources.Sqlite", "SourceObservation", "SqliteProductCatalog.cs"],
  archive: ["ExternalSources.Sqlite", "SourceArchive", "SqliteSourceReplica.Commands.cs"],
  workflow: ["WorkflowCollaboration.Sqlite", "WorkflowCollaboration", "SqliteCollaboration.cs"],
  delivery: ["Delivery.Sqlite", "Delivery", "SqliteDelivery.cs"],
  records: ["WorkRecords.Sqlite", "WorkRecords", "SqliteWorkRecords.Portable.cs"],
};

function givenSql(owner, sql) {
  const literal = sql.includes("\\") ? '"' + sql + '"' : '"""\n' + sql + '\n"""';
  return givenSource(...writers[owner], "cmd.CommandText = " + literal + ";");
}

test("Only the owning adapter may change observations, archive versions and their receipts", () => {
  for (const sql of ["INSERT INTO product_catalog VALUES (1, 2)", "DELETE FROM main.catalog_operations",
    "UPDATE main . [product_catalog] SET snapshot = NULL"]) {
    const owned = givenSql("observation", sql);
    const foreign = givenSql("archive", sql);

    const ownedResult = whenCheckingSource(owned);
    const foreignResult = whenCheckingSource(foreign);

    thenAllowed(ownedResult);
    thenRejected(foreignResult, /writes belong to SourceObservation/);
  }
  for (const sql of ["UPDATE source_replica_versions SET active = 1", "INSERT OR IGNORE INTO source_replica_operations VALUES (1)",
    "DELETE FROM\\nsource_replica_heads", "DELETE\\tFROM main . [source_replica_heads]"]) {
    const owned = givenSql("archive", sql);
    const foreign = givenSql("observation", sql);

    const ownedResult = whenCheckingSource(owned);
    const foreignResult = whenCheckingSource(foreign);

    thenAllowed(ownedResult);
    thenRejected(foreignResult, /writes belong to SourceArchive/);
  }
  const read = givenSql("workflow", "SELECT snapshot FROM product_catalog");
  const removal = givenSql("workflow", "DELETE FROM source_replica_heads");

  const readResult = whenCheckingSource(read);
  const removalResult = whenCheckingSource(removal);

  thenAllowed(readResult);
  thenRejected(removalResult, /writes belong to SourceArchive/);
});

test("An adapter cannot impersonate another writer, including by copying its file name", () => {
  for (const [owner, table] of [["records", "record_workflows"], ["workflow", "collaboration_receipts"],
    ["delivery", "delivery_operations"], ["registry", "registry_pages"], ["backlog", "backlog_operations"]]) {
    const update = givenSql(owner, "DELETE FROM main . [" + table + "]");
    const other = givenSql(owner === "delivery" ? "records" : "delivery", "DELETE FROM " + table);
    const disguised = { ...other, file: update.file };

    const updateResult = whenCheckingSource(update);
    const otherResult = whenCheckingSource(other);
    const disguisedResult = whenCheckingSource(disguised);

    thenAllowed(updateResult);
    thenRejected(otherResult, /writes belong/);
    thenRejected(disguisedResult, /writes belong/);
  }
});

test("Connection support and composition cannot acquire business tables", () => {
  for (const name of ["SqliteSupport", "WorkflowBoard.Composition"]) {
    const schema = givenSource(name, null, "Storage.cs", 'cmd.CommandText = "CREATE TABLE IF NOT EXISTS products(id TEXT)";');
    const schemaResult = whenCheckingSource(schema);
    thenRejected(schemaResult, /SQL/);
  }
});

test("Only the registry can create products or change identity fields", () => {
  const rename = givenSql("registry", "UPDATE products SET name = $name WHERE id = $id");
  const create = givenSql("workflow", 'INSERT INTO "products"(id,name) VALUES ($id,$name)');
  const overwrite = givenSql("backlog", "UPDATE products SET backlog = $value,\nrevision = revision + 1 WHERE id = $id");

  const renameResult = whenCheckingSource(rename);
  const createResult = whenCheckingSource(create);
  const overwriteResult = whenCheckingSource(overwrite);

  thenAllowed(renameResult);
  thenRejected(createResult, /writes belong/);
  thenRejected(overwriteResult, /writes belong/);
});

test("Calendar and backlog writers cannot change one another's storage", () => {
  const period = givenSql("calendar", "INSERT INTO sprint_calendars(product_id, body) VALUES ($id, $body)");
  const edit = givenSql("backlog", "UPDATE products SET backlog = $value WHERE id = $id");
  const calendarOverwrite = givenSql("backlog", "UPDATE sprint_calendars SET body = $body");
  const deletion = givenSql("registry", "DELETE FROM main.sprint_calendars");
  const backlogOverwrite = givenSql("calendar", "UPDATE products SET backlog = $data WHERE id = $id");

  const periodResult = whenCheckingSource(period);
  const editResult = whenCheckingSource(edit);
  const calendarOverwriteResult = whenCheckingSource(calendarOverwrite);
  const deletionResult = whenCheckingSource(deletion);
  const backlogOverwriteResult = whenCheckingSource(backlogOverwrite);

  thenAllowed(periodResult);
  thenAllowed(editResult);
  thenRejected(calendarOverwriteResult, /writes belong/);
  thenRejected(deletionResult, /writes belong/);
  thenRejected(backlogOverwriteResult, /writes belong/);
});

const scope = fields => ({ruleId: "APDDD0002", properties: {customProperties: fields}});
const assembly = {scopeKind: "assembly", assembly: "ExternalSources.Domains", layer: "domain", status: "configured"};
const aggregate = {type: "SourceObservation.Domains.CatalogSnapshot", role: "aggregate"};
const clock = {...aggregate, diagnosticId: "APDDD1031"};
const applicable = scope({...clock, scopeKind: "type", status: "applicable"});
const method = {...clock, scopeKind: "member", status: "evaluated"};
function givenDomainEvidence(...rows) {
  return { project: assembly.assembly, results: [scope(assembly), ...rows], layer: assembly.layer, expected: [aggregate] };
}

function whenInspecting({ project, results, layer, expected, mappings }) {
  return checkResult(() => analyzer(project, results, layer, expected, mappings));
}

function givenRepositoryContracts() {
  const project = "ExternalSources.Applications";
  const types = ["SourceObservation.Applications.IProductCatalog", "SourceArchive.Applications.ISourceReplica"];
  const expected = types.map(type => ({type, role: "repository"}));
  const mappings = types.map(metadataName => ({name: "repository", metadataName, assembly: project}));
  const results = [
    scope({scopeKind: "assembly", assembly: project, layer: "application", status: "configured"}),
    ...expected.map(item => scope({...item, scopeKind: "type", status: "not-applicable", roleEvidence: "configured-contract"})),
  ];
  return { project, results, layer: "application", expected, mappings };
}

function givenBrokenRepositoryContracts(original) {
  const { expected, mappings, results } = original;
  const missing = mappings.slice(1);
  return [
    [{ ...original, expected: expected.slice(1), mappings: missing }, /SourceObservation/],
    [{ ...original, mappings: missing }, /IProductCatalog/],
    [{ ...original, mappings: [mappings[0], { ...mappings[1], assembly: "Other" }] }, /ISourceReplica/],
    [{ ...original, mappings: [...mappings, mappings[0]] }, /IProductCatalog/],
    [{ ...original, mappings: [...mappings, { ...mappings[0], metadataName: "Other" }] }, /unexpected repository/],
    [{ ...original, results: results.slice(0, 2) }, /ISourceReplica/],
  ];
}

test("shared applications map each module's repository directly and verify both contracts", () => {
  const contracts = givenRepositoryContracts();
  const broken = givenBrokenRepositoryContracts(contracts);

  const complete = whenInspecting(contracts);

  thenAllowed(complete);
  for (const [contract, reason] of broken) {
    const inspection = whenInspecting(contract);
    thenRejected(inspection, reason);
  }
});

test("a loaded analyzer with missing roles or invalid settings fails closed", () => {
  const missing = givenDomainEvidence();
  const unevaluated = { ...missing, results: [scope({ ...assembly, status: "not-evaluated" })] };
  const warning = givenDomainEvidence({ ruleId: "APDDD0001", level: "warning" });

  const missingResult = whenInspecting(missing);
  const unevaluatedResult = whenInspecting(unevaluated);
  const warningResult = whenInspecting(warning);

  thenRejected(missingResult, /did not recognize/);
  thenRejected(unevaluatedResult, /unevaluated/);
  thenRejected(warningResult, /configuration error/);
});

function thenCoverageIs(inspection, methods, noTargets) {
  thenAllowed(inspection);
  const coverage = inspection.value;
  assert.equal(coverage.methods, methods);
  assert.equal(coverage.noTargets, noTargets);
}

test("APDDD1031 needs execution evidence for the same type, role and diagnostic", () => {
  const evaluated = givenDomainEvidence(applicable, scope(method));
  const missing = givenDomainEvidence(applicable);
  const suppressed = givenDomainEvidence(applicable, { ...scope(method), suppressions: [{ kind: "inSource" }] });

  const evaluatedResult = whenInspecting(evaluated);
  const missingResult = whenInspecting(missing);
  const suppressedResult = whenInspecting(suppressed);

  thenCoverageIs(evaluatedResult, 1, 0);
  thenRejected(missingResult, /APDDD1031/);
  thenRejected(suppressedResult, /APDDD1031/);
  for (const mismatch of [{ type: "Other" }, { role: "entity" }, { diagnosticId: "APDDD1030" }, { status: "not-evaluated" }]) {
    const wrong = givenDomainEvidence(applicable, scope({ ...method, ...mismatch }));
    const wrongResult = whenInspecting(wrong);
    thenRejected(wrongResult, /APDDD1031/);
  }
});

test("no APDDD1031 targets is distinct from missing or disabled coverage", () => {
  const other = scope({ ...clock, scopeKind: "type", diagnosticId: "APDDD1030", status: "applicable" });
  const noTargets = scope({ ...clock, scopeKind: "type", status: "not-applicable" });
  const missing = givenDomainEvidence(other);
  const disabled = givenDomainEvidence(other, scope({ ...clock, scopeKind: "type", status: "disabled" }));
  const contradictory = givenDomainEvidence(noTargets, scope(method));
  const valid = givenDomainEvidence(noTargets);

  const missingResult = whenInspecting(missing);
  const disabledResult = whenInspecting(disabled);
  const contradictoryResult = whenInspecting(contradictory);
  const validResult = whenInspecting(valid);

  thenRejected(missingResult, /APDDD1031/);
  thenRejected(disabledResult, /APDDD1031/);
  thenRejected(contradictoryResult, /APDDD1031/);
  thenCoverageIs(validResult, 0, 1);
});
