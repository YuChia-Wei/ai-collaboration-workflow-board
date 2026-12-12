using System.Text.Json.Nodes;
using Microsoft.Data.Sqlite;
using ProductRegistry.Applications;
using WorkflowBoard.Sqlite;
using WorkflowCollaboration.Applications;
using WorkflowCollaboration.Domains;

namespace WorkflowCollaboration.Tests;

public sealed class SqliteCollaborationTests : IDisposable
{
    private readonly string _path = Path.Combine(Environment.GetEnvironmentVariable("BOARD_TEST_SCRATCH") ?? Path.GetTempPath(),
        "workflow-collaboration-" + Guid.NewGuid().ToString("N") + ".sqlite");
    private readonly BoardDatabase _database;
    private readonly SqliteCollaboration _store;
    private readonly Guid _project = Guid.NewGuid();
    private readonly CollaborationAccess _planner = CollaborationAccess.Local("local-owner", true);

    public SqliteCollaborationTests()
    {
        _database = new BoardDatabase(_path);
        SqliteProductRegistry.Initialize(_database);
        SqliteCollaboration.Initialize(_database);
        _store = new SqliteCollaboration(_database);
        _store.Command(ProjectCommand(_project, "project.create", "register", 0), _planner);
    }

    [Fact]
    public void RestartRecoversTheOriginalReceiptAndReauthorizesReplay()
    {
        var create = WorkflowCommand(_project, "W", "first");
        var accepted = _store.Command(create, _planner);
        var reopened = new SqliteCollaboration(new BoardDatabase(_path));
        Assert.True((bool)accepted["accepted"]!);
        Assert.Equal(1L, (long)accepted["revision"]!);
        Assert.True(JsonNode.DeepEquals(accepted, reopened.Command(create, _planner)));
        var operation = Query("operation.get", new JsonObject { ["workflow_ref"] = create["workflow_ref"]!.DeepClone(), ["operation_id"] = "first" });
        Assert.True(JsonNode.DeepEquals(accepted, reopened.Query(operation, _planner)["receipt"]));
        Assert.Equal("forbidden", Assert.Throws<CollaborationFault>(() =>
            reopened.Command(create, CollaborationAccess.Local("local-owner", false))).Code);
        create["payload"]!["title"] = "changed";
        Assert.Equal("operation_payload_conflict", Assert.Throws<CollaborationFault>(() => reopened.Command(create, _planner)).Code);
        Assert.Equal("Assess workflow", (string?)reopened.Overview(_project)["items"]![0]!["title"]);
    }

    [Fact]
    public void ProductAndWorkflowReceiptsShareOneScopedOperationIdentity()
    {
        var command = WorkflowCommand(_project, "W", "register");
        Assert.Equal("operation_payload_conflict", Assert.Throws<CollaborationFault>(() => _store.Command(command, _planner)).Code);
        var query = Query("operation.get", new JsonObject { ["workflow_ref"] = command["workflow_ref"]!.DeepClone(), ["operation_id"] = "register" });
        Assert.Equal("operation_target_mismatch", Assert.Throws<CollaborationFault>(() => _store.Query(query, _planner)).Code);
        var second = Guid.NewGuid();
        _store.Command(ProjectCommand(second, "project.create", "register", 0), _planner);
        _store.Command(WorkflowCommand(second, "W", "first"), _planner);
        Assert.Empty(_store.Overview(_project)["items"]!.AsArray());
        Assert.Single(_store.Overview(second)["items"]!.AsArray());
    }

    [Fact]
    public void ProjectAndRegistryUseOneProductRevisionAndKeepTheirOwnReceipts()
    {
        var productId = Guid.NewGuid();
        var create = ProjectCommand(productId, "project.create", "create-project", 0);
        Assert.True((bool)_store.Command(create, _planner)["accepted"]!);
        var registry = new ProductRegistryService(new SqliteProductRegistry(_database));
        Assert.Equal(new ProductSummary(productId, "Component", 1), registry.Get(productId));

        var renameId = Guid.NewGuid();
        var renamed = registry.Change(new ProductChange(productId, renameId, 1, "  門診預約  ", RegistrationAction.Rename));
        Assert.True(renamed.Accepted);
        var stale = ProjectCommand(productId, "project.rename", "stale-rename", 1);
        var refused = _store.Command(stale, _planner);
        Assert.False((bool)refused["accepted"]!);
        Assert.Equal("revision_conflict", (string?)refused["error"]);
        Assert.Equal(2, (int)refused["revision"]!);
        var read = Query("project.read", new JsonObject { ["project_ref"] = ProjectRef(productId) });
        var current = _store.Query(read, _planner);
        Assert.Equal("門診預約", (string?)current["name"]);
        Assert.Equal(2, (int)current["revision"]!);
        Assert.Equal(new ProductSummary(productId, "門診預約", 2), registry.Get(productId));

        var rename = ProjectCommand(productId, "project.rename", "confirm-rename", 2);
        rename["payload"]!["name"] = "  時段管理  ";
        Assert.True((bool)_store.Command(rename, _planner)["accepted"]!);
        Assert.Equal(new ProductSummary(productId, "時段管理", 3), registry.Get(productId));
        Assert.True(JsonNode.DeepEquals(refused, _store.Command(stale, _planner)));
        Assert.Equal(renamed, registry.FindReceipt(productId, renameId));
    }

    [Fact]
    public void PagedDiscoveryAndPointReadsKeepTheOriginalProductAndSnapshot()
    {
        var a = WorkflowCommand(_project,"A","first");
        var b = WorkflowCommand(_project,"B","second");
        _store.Command(a,_planner); _store.Command(b,_planner);
        var find = Query("workflow.find",ProjectRef(_project));
        var filter = find["payload"]!.AsObject();
        filter["q"] = "assess"; filter["limit"] = 1; filter["cursor"] = null;
        var first = _store.Query(find,_planner);
        Assert.True((bool)first["has_more"]!);
        Assert.Equal("A",(string?)first["items"]![0]!["workflow_ref"]!["workflow_id"]);
        filter["cursor"] = first["cursor"]!.DeepClone();
        Assert.Equal("B",(string?)_store.Query(find,_planner)["items"]![0]!["workflow_ref"]!["workflow_id"]);
        var plan = CollaborationWireTests.Example("C07");
        plan["workflow_ref"] = a["workflow_ref"]!.DeepClone();
        plan["expected_revision"] = 1;
        Assert.True((bool)_store.Command(plan,_planner)["accepted"]!);
        Assert.Equal("snapshot_expired",Assert.Throws<CollaborationFault>(() => _store.Query(find,_planner)).Code);
        var context = _store.Query(Query("workflow.context",new JsonObject { ["workflow_ref"] = a["workflow_ref"]!.DeepClone(), ["limit"] = 1 }),_planner);
        Assert.Equal("分析",(string?)context["tasks"]!["items"]![0]!["title"]);
        Assert.True((bool)context["tasks"]!["items"]![0]!["ready"]!);
        Assert.False((bool)context["tasks"]!["items"]![0]!["claimable"]!);
        var doc = Query("document.read", new JsonObject { ["workflow_ref"] = a["workflow_ref"]!.DeepClone(),
            ["document_ref"] = context["workflow"]!["plan"]!.DeepClone() });
        Assert.Equal("# 工作計畫\n",(string?)_store.Query(doc,_planner)["content"]);
        doc["payload"]!["document_ref"]!["content_hash"] = "sha256:" + new string('0',64);
        Assert.Equal("document_hash_mismatch",Assert.Throws<CollaborationFault>(() => _store.Query(doc,_planner)).Code);
    }

    [Fact]
    public void ContextPageRejectsAnotherWorkflowOrSectionAndExpiresOnTheNextChange()
    {
        var a = WorkflowCommand(_project, "A", "create-a");
        var b = WorkflowCommand(_project, "B", "create-b");
        _store.Command(a, _planner);
        _store.Command(b, _planner);
        var plan = CollaborationWireTests.Example("C07");
        plan["workflow_ref"] = a["workflow_ref"]!.DeepClone();
        var tasks = plan["payload"]!["task_changes"]!.AsArray();
        var second = tasks[0]!.DeepClone();
        second["definition"]!["id"] = "T2";
        tasks.Add(second);
        Assert.True((bool)_store.Command(plan, _planner)["accepted"]!);
        var context = Query("workflow.context", new JsonObject { ["workflow_ref"] = a["workflow_ref"]!.DeepClone(), ["limit"] = 1 });
        var first = _store.Query(context, _planner)["tasks"]!;
        Assert.Equal("T1", (string?)first["items"]![0]!["id"]);
        Assert.True((bool)first["has_more"]!);
        var next = Query("context.page", new JsonObject
        {
            ["workflow_ref"] = a["workflow_ref"]!.DeepClone(), ["section"] = "tasks", ["cursor"] = first["cursor"]!.DeepClone()
        });
        var last = _store.Query(next, _planner)["page"]!;
        Assert.Equal("T2", (string?)last["items"]![0]!["id"]);
        Assert.False((bool)last["has_more"]!);
        next["payload"]!["section"] = "decisions";
        Assert.Equal("invalid_cursor", Assert.Throws<CollaborationFault>(() => _store.Query(next, _planner)).Code);
        next["payload"]!["section"] = "tasks";
        next["payload"]!["workflow_ref"] = b["workflow_ref"]!.DeepClone();
        Assert.Equal("invalid_cursor", Assert.Throws<CollaborationFault>(() => _store.Query(next, _planner)).Code);
        next["payload"]!["workflow_ref"] = a["workflow_ref"]!.DeepClone();
        var start = CollaborationWireTests.Example("C02");
        start["workflow_ref"] = a["workflow_ref"]!.DeepClone();
        start["expected_revision"] = 2;
        Assert.True((bool)_store.Command(start, _planner)["accepted"]!);
        Assert.Equal("snapshot_expired", Assert.Throws<CollaborationFault>(() => _store.Query(next, _planner)).Code);
    }

    [Fact]
    public void UnlinkUsesTheSelectedVersionAfterTheNativeCardChanges()
    {
        var card = Guid.NewGuid();
        SqliteProductBacklog.Initialize(_database);
        var backlog = new SqliteProductBacklog(_database);
        var create = new ProductBacklog.Domains.CreateBacklogItem(card,"Bug","Original title","",null,null,"expected","actual",null);
        backlog.Execute(new ProductBacklog.Applications.BacklogOperation(_project,Guid.NewGuid(),0,"local-owner",create),DateTimeOffset.UtcNow);
        var version = backlog.Get(_project).Items.Single().SourceVersion;
        var selection = new JsonObject { ["source"] = "native", ["item_id"] = card.ToString(), ["source_version"] = version };
        var command = new JsonObject { ["type"] = "workflow.create", ["expectedRevision"] = 0,
            ["title"] = "Fix", ["goal"] = "Explain defect", ["pbis"] = new JsonArray(selection.DeepClone()) };
        var receipt = _store.Plan(_project,"w","create-with-card",command,_planner);
        Assert.True((bool)receipt["accepted"]!);
        var edit = new ProductBacklog.Domains.EditBacklogItem(card,"New title","",null,"expected","actual",null,false);
        backlog.Execute(new ProductBacklog.Applications.BacklogOperation(_project,Guid.NewGuid(),1,"local-owner",edit),DateTimeOffset.UtcNow);
        var stale = _store.Plan(_project,"another","stale",command,_planner);
        Assert.Equal("pbi_version_conflict",(string?)stale["failure"]!["error"]);
        Assert.True(JsonNode.DeepEquals(stale,_store.Plan(_project,"another","stale",command,_planner)));
        Assert.Single(_store.Overview(_project)["items"]!.AsArray());
        var unlink = new JsonObject { ["type"] = "workflow.unlink", ["expectedRevision"] = 1, ["pbis"] = new JsonArray(selection.DeepClone()) };
        Assert.True((bool)_store.Plan(_project,"w","unlink",unlink,_planner)["accepted"]!);
        var workflow = _store.Overview(_project)["items"]![0]!;
        Assert.Empty(workflow["pbis"]!.AsArray());
        Assert.Equal("Original title",(string?)workflow["history"]![0]!["pbis"]![0]!["title"]);
        Assert.Equal("unlinked",(string?)workflow["history"]![1]!["action"]);
    }

    [Fact]
    public async Task CompetingWritesAtOneRevisionPersistOneUpdateAndOneRejection()
    {
        _store.Command(WorkflowCommand(_project, "W", "init"), _planner);
        var first = Cancel("race-1");
        var second = Cancel("race-2");
        var writes = await Task.WhenAll(Task.Run(() => _store.Command(first, _planner)),
            Task.Run(() => _store.Command(second, _planner)));
        Assert.Single(writes, r => (bool)r["accepted"]!);
        var rejected = Assert.Single(writes, r => !(bool)r["accepted"]!);
        Assert.Equal("revision_conflict", (string?)rejected["failure"]!["error"]);
        var retry = (string?)rejected["operation_id"] == "race-1" ? first : second;
        Assert.True(JsonNode.DeepEquals(rejected, _store.Command(retry, _planner)));
        Assert.Equal("cancelled", (string?)_store.Overview(_project)["items"]![0]!["status"]);

        JsonObject Cancel(string operation)
        {
            var command = WorkflowCommand(_project, "W", operation);
            command["command"] = "workflow.cancel";
            command["expected_revision"] = 1;
            var examples = JsonNode.Parse(File.ReadAllText(Path.Combine(AppContext.BaseDirectory,"Fixtures","examples.json")))!.AsArray();
            command["payload"] = examples.Single(v => (string?)v!["id"] == "C05")!["value"]!["payload"]!.DeepClone();
            return command;
        }
    }

    private static JsonObject ProjectCommand(Guid project, string name, string op, long expected) => new()
    {
        ["service_contract_version"] = "workflow-board/collaboration/2", ["schema_version"] = "2.0",
        ["project_ref"] = ProjectRef(project), ["command"] = name, ["operation_id"] = op,
        ["expected_revision"] = expected, ["payload"] = new JsonObject { ["name"] = "Component" }
    };

    private static JsonObject WorkflowCommand(Guid project, string workflow, string op)
    {
        var reference = ProjectRef(project);
        reference["workflow_id"] = workflow; reference["record_kind"] = "collaboration";
        return new JsonObject
        {
            ["service_contract_version"] = "workflow-board/collaboration/2", ["schema_version"] = "2.0",
            ["command"] = "workflow.create", ["workflow_ref"] = reference, ["operation_id"] = op, ["expected_revision"] = 0,
            ["payload"] = new JsonObject
            {
                ["title"] = "Assess workflow", ["goal"] = "Decide", ["scope"] = new JsonObject { ["included"] = "Review", ["excluded"] = "" },
                ["skill"] = new JsonObject { ["id"] = "design", ["version"] = null }, ["external_work_refs"] = new JsonArray()
            }
        };
    }

    private static JsonObject ProjectRef(Guid project) => new() { ["store_id"] = "local", ["namespace"] = "personal", ["project_id"] = project.ToString() };
    private static JsonObject Query(string name, JsonObject payload) => new()
        { ["query"] = name, ["payload"] = payload, ["schema_version"] = "2.0", ["service_contract_version"] = "workflow-board/collaboration/2" };

    public void Dispose()
    {
        using var connection = new SqliteConnection(new SqliteConnectionStringBuilder { DataSource = _path }.ToString());
        SqliteConnection.ClearPool(connection);
        File.Delete(_path);
    }
}
