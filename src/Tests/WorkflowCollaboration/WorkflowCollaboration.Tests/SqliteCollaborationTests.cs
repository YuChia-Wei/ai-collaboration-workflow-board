using System.Text.Json.Nodes;
using Microsoft.Data.Sqlite;
using ProductBacklog.Sqlite;
using ProductRegistry.Sqlite;
using SqliteSupport;
using WorkflowBoard.Composition;
using WorkflowCollaboration.Sqlite;
using WorkflowCollaboration.Applications;
using WorkflowCollaboration.Domains;

namespace WorkflowCollaboration.Tests;

public sealed partial class SqliteCollaborationTests : IDisposable
{
    private readonly string _path = Path.Combine(Environment.GetEnvironmentVariable("BOARD_TEST_SCRATCH") ?? Path.GetTempPath(),
        "workflow-collaboration-" + Guid.NewGuid().ToString("N") + ".sqlite");
    private readonly BoardDatabase _database;
    private readonly ICollaborationStore _store;
    private readonly Guid _project = Guid.NewGuid();
    private readonly CollaborationAccess _planner = CollaborationAccess.Local("local-owner", true);

    public SqliteCollaborationTests()
    {
        _database = new BoardDatabase(_path);
        SqliteProductRegistry.Initialize(_database);
        SqliteCollaboration.Initialize(_database);
        _store = BoardStorage.CreateCollaboration(_database);
        _store.Command(ProjectCommand(_project, "project.create", "register", 0), _planner);
    }

    [Fact]
    public void RestartRecoversTheOriginalReceiptAndReauthorizesReplay()
    {
        var creation = GivenWorkflowCreatedWithReceipt();

        var reopened = WhenReopeningTheStore();

        ThenReceiptIsRecovered(reopened, creation);
        ThenReplayRequiresWriteAccess(reopened, creation.Request);
        ThenChangingThePayloadCannotReplaceTheOriginal(reopened, creation.Request);
    }

    [Fact]
    public void FailedClaimBeforeCommitPreservesSnapshotAndCanRetryTheSameOperation()
    {
        var (claim, originalRequest, before) = GivenClaimableTask();
        GivenCannotSave("receipt");

        var failure = WhenTryingToCommit(claim);
        ThenStorageIsUnavailable(failure);
        ThenTaskIsStillClaimableAndClaimIsUnknown(claim, before);

        WhenWritesResume();
        var result = WhenSubmittingFreshCopy(originalRequest);
        ThenFirstAssignmentIsRecorded(claim, result);
    }

    [Theory]
    [InlineData("document")]
    [InlineData("workflow")]
    [InlineData("event")]
    [InlineData("receipt")]
    public void SkippedWriteRollsBackPlanAndLeavesOperationRetryable(string missing)
    {
        var plan = GivenPlanForDraftWorkflow();
        GivenCannotSave(missing);

        var failure = WhenTryingToCommit(plan);
        ThenStorageIsUnavailable(failure);
        ThenOnlyTheOriginalWorkflowRemains(plan);

        WhenWritesResume();
        var receipt = WhenSubmitting(plan);
        ThenPlanIsPublishedWithItsReceipt(plan, receipt);
    }

    [Fact]
    public void RepeatingOneSelectionCannotCreateAWorkflowWithOnlyOneLink()
    {
        var request = GivenTheSameCardSelectedTwice();

        var refusal = WhenCreatingFromBothSelections(request);

        ThenNoWorkflowWasCreatedAndTheDuplicateIsReported(refusal);
    }

    [Fact]
    public void UnlinkUsesTheSelectedVersionAfterTheNativeCardChanges()
    {
        var linked = GivenLinkedCardWithChangedTitle();

        var stale = WhenLinkingOldVersionToAnotherWorkflow(linked.Command);
        ThenStaleSelectionIsRejectedOnEveryAttempt(stale, linked.Command);

        var result = WhenUnlinkingTheSelectedVersion(linked.Selection);
        ThenOriginalTitleRemainsInHistory(result);
    }

    [Fact]
    public async Task CompetingWritesAtOneRevisionPersistOneUpdateAndOneRejection()
    {
        var (first, second) = GivenTwoCancellationsAtTheSameRevision();

        var writes = await WhenCancellingTwiceConcurrently(first, second);

        ThenOneCancellationWinsAndTheRejectionCanBeReplayed(writes, first, second);
    }

    private (JsonObject Request, JsonObject Receipt) GivenWorkflowCreatedWithReceipt()
    {
        var create = WorkflowCommand(_project, "W", "first");
        var accepted = _store.Command(create, _planner);
        return (create, accepted);
    }

    private ICollaborationStore WhenReopeningTheStore() => BoardStorage.CreateCollaboration(new BoardDatabase(_path));

    private void ThenReceiptIsRecovered(ICollaborationStore reopened, (JsonObject Request, JsonObject Receipt) creation)
    {
        var (create, accepted) = creation;
        Assert.True((bool)accepted["accepted"]!);
        Assert.Equal(1L, (long)accepted["revision"]!);
        Assert.True(JsonNode.DeepEquals(accepted, reopened.Command(create, _planner)));
        var operation = Query("operation.get", new JsonObject { ["workflow_ref"] = create["workflow_ref"]!.DeepClone(), ["operation_id"] = "first" });
        Assert.True(JsonNode.DeepEquals(accepted, reopened.Query(operation, _planner)["receipt"]));
    }

    private static void ThenReplayRequiresWriteAccess(ICollaborationStore reopened, JsonObject create)
    {
        Assert.Equal("forbidden", Assert.Throws<CollaborationFault>(() =>
            reopened.Command(create, CollaborationAccess.Local("local-owner", false))).Code);
    }

    private void ThenChangingThePayloadCannotReplaceTheOriginal(ICollaborationStore reopened, JsonObject create)
    {
        create["payload"]!["title"] = "changed";
        Assert.Equal("operation_payload_conflict", Assert.Throws<CollaborationFault>(() => reopened.Command(create, _planner)).Code);
        Assert.Equal("Assess workflow", (string?)reopened.Overview(_project)["items"]![0]!["title"]);
    }

    private (JsonObject Claim, string Request, JsonObject Snapshot) GivenClaimableTask()
    {
        var create = WorkflowCommand(_project, "W", "create");
        _store.Command(create, _planner);
        JsonObject ForWorkflow(string example, int expected)
        {
            var command = CollaborationExamples.GivenPublishedRequest(example);
            command["workflow_ref"] = create["workflow_ref"]!.DeepClone();
            command["expected_revision"] = expected;
            return command;
        }
        Assert.True((bool)_store.Command(ForWorkflow("C07", 1), _planner)["accepted"]!);
        Assert.True((bool)_store.Command(ForWorkflow("C02", 2), _planner)["accepted"]!);
        var claim = ForWorkflow("C09", 3);
        var read = Query("workflow.context", new JsonObject { ["workflow_ref"] = create["workflow_ref"]!.DeepClone(), ["limit"] = 1 });
        var before = _store.Query(read, _planner);
        Assert.True((bool)before["tasks"]!["items"]![0]!["claimable"]!);
        return (claim, claim.ToJsonString(), before);
    }

    private void ThenTaskIsStillClaimableAndClaimIsUnknown(JsonObject claim, JsonObject before)
    {
        Assert.True(JsonNode.DeepEquals(before, ReadTaskContext(claim)));
        ThenWorkflowOperationIsUnknown(claim);
    }

    private JsonObject WhenSubmittingFreshCopy(string request) =>
        WhenSubmitting(JsonNode.Parse(request)!.AsObject());

    private void ThenFirstAssignmentIsRecorded(JsonObject claim, JsonObject result)
    {
        Assert.True((bool)result["accepted"]!);
        Assert.Equal(4L, (long)result["revision"]!);
        var task = ReadTaskContext(claim)["tasks"]!["items"]![0]!;
        Assert.Equal("in_progress", (string?)task["status"]);
        Assert.Equal(1L, (long)task["assignment"]!["ref"]!["generation"]!);
    }

    private JsonObject GivenPlanForDraftWorkflow()
    {
        var create = WorkflowCommand(_project, "W", "create");
        _store.Command(create, _planner);
        var plan = CollaborationExamples.GivenPublishedRequest("C07");
        plan["workflow_ref"] = create["workflow_ref"]!.DeepClone();
        return plan;
    }

    private void ThenOnlyTheOriginalWorkflowRemains(JsonObject plan)
    {
        Assert.Equal(1L, ExecuteSql("SELECT json_extract(state,'$.revision') FROM collaboration_workflows"));
        Assert.Equal(1L, ExecuteSql("SELECT COUNT(*) FROM collaboration_events"));
        Assert.Equal(0L, ExecuteSql("SELECT COUNT(*) FROM collaboration_documents"));
        ThenWorkflowOperationIsUnknown(plan);
    }

    private void ThenWorkflowOperationIsUnknown(JsonObject command)
    {
        Assert.Equal("unknown", (string?)_store.Query(WorkflowOperation(command), _planner)["outcome"]);
    }

    private static JsonObject WorkflowOperation(JsonObject command) =>
        Query("operation.get", new JsonObject
        {
            ["workflow_ref"] = command["workflow_ref"]!.DeepClone(),
            ["operation_id"] = command["operation_id"]!.DeepClone()
        });

    private void ThenPlanIsPublishedWithItsReceipt(JsonObject plan, JsonObject recovered)
    {
        var operation = WorkflowOperation(plan);
        Assert.True((bool)recovered["accepted"]!);
        Assert.Equal(2L, (long)recovered["revision"]!);
        Assert.True(JsonNode.DeepEquals(recovered, _store.Query(operation, _planner)["receipt"]));
    }

    private (JsonObject Command, JsonObject Selection, Guid Card, SqliteProductBacklog Backlog) GivenCardForNewWorkflow()
    {
        var card = Guid.NewGuid();
        SqliteProductBacklog.Initialize(_database);
        var backlog = new SqliteProductBacklog(_database);
        var create = new ProductBacklog.Domains.CreateBacklogItem(card, "Bug", "Original title", "", null, null, "expected", "actual", null);
        backlog.Execute(new ProductBacklog.Applications.BacklogOperation(_project, Guid.NewGuid(), 0, "local-owner", create), DateTimeOffset.UtcNow);
        var version = backlog.Get(_project).Items.Single().SourceVersion;
        var selection = new JsonObject { ["source"] = "native", ["item_id"] = card.ToString(), ["source_version"] = version };
        var command = new JsonObject
        {
            ["type"] = "workflow.create",
            ["expectedRevision"] = 0,
            ["title"] = "Fix",
            ["goal"] = "Explain defect",
            ["pbis"] = new JsonArray(selection.DeepClone())
        };
        return (command, selection, card, backlog);
    }

    private JsonObject GivenTheSameCardSelectedTwice()
    {
        var (command, selection, _, _) = GivenCardForNewWorkflow();
        command["pbis"]!.AsArray().Add(selection);
        return command;
    }

    private JsonObject WhenCreatingFromBothSelections(JsonObject command) =>
        _store.Plan(_project, "duplicate", "select-twice", command, _planner);

    private void ThenNoWorkflowWasCreatedAndTheDuplicateIsReported(JsonObject refusal)
    {
        Assert.False((bool)refusal["accepted"]!);
        Assert.Equal("duplicate_pbi", (string?)refusal["failure"]!["error"]);
        Assert.Empty(_store.Overview(_project)["items"]!.AsArray());
    }

    private (JsonObject Command, JsonObject Selection) GivenLinkedCardWithChangedTitle()
    {
        var (command, selection, card, backlog) = GivenCardForNewWorkflow();
        var receipt = _store.Plan(_project, "w", "create-with-card", command, _planner);
        Assert.True((bool)receipt["accepted"]!);
        var edit = new ProductBacklog.Domains.EditBacklogItem(card, "New title", "", null, "expected", "actual", null, false);
        backlog.Execute(new ProductBacklog.Applications.BacklogOperation(_project, Guid.NewGuid(), 1, "local-owner", edit), DateTimeOffset.UtcNow);
        return (command, selection);
    }

    private JsonObject WhenLinkingOldVersionToAnotherWorkflow(JsonObject command) =>
        _store.Plan(_project, "another", "stale", command, _planner);

    private void ThenStaleSelectionIsRejectedOnEveryAttempt(JsonObject stale, JsonObject command)
    {
        Assert.Equal("pbi_version_conflict", (string?)stale["failure"]!["error"]);
        Assert.True(JsonNode.DeepEquals(stale, _store.Plan(_project, "another", "stale", command, _planner)));
        Assert.Single(_store.Overview(_project)["items"]!.AsArray());
    }

    private JsonObject WhenUnlinkingTheSelectedVersion(JsonObject selection)
    {
        var unlink = new JsonObject { ["type"] = "workflow.unlink", ["expectedRevision"] = 1, ["pbis"] = new JsonArray(selection.DeepClone()) };
        return _store.Plan(_project, "w", "unlink", unlink, _planner);
    }

    private void ThenOriginalTitleRemainsInHistory(JsonObject result)
    {
        Assert.True((bool)result["accepted"]!);
        var workflow = _store.Overview(_project)["items"]![0]!;
        Assert.Empty(workflow["pbis"]!.AsArray());
        Assert.Equal("Original title", (string?)workflow["history"]![0]!["pbis"]![0]!["title"]);
        Assert.Equal("unlinked", (string?)workflow["history"]![1]!["action"]);
    }

    private (JsonObject, JsonObject) GivenTwoCancellationsAtTheSameRevision()
    {
        var created = _store.Command(WorkflowCommand(_project, "W", "init"), _planner);
        Assert.True((bool)created["accepted"]!);
        return (Cancellation("race-1"), Cancellation("race-2"));
    }

    private JsonObject Cancellation(string operation)
    {
        var command = WorkflowCommand(_project, "W", operation);
        command["command"] = "workflow.cancel";
        command["expected_revision"] = 1;
        command["payload"] = CollaborationExamples.GivenPublishedRequest("C05")["payload"]!.DeepClone();
        return command;
    }

    private Task<JsonObject[]> WhenCancellingTwiceConcurrently(JsonObject first, JsonObject second) =>
        Task.WhenAll(Task.Run(() => WhenSubmitting(first)), Task.Run(() => WhenSubmitting(second)));

    private void ThenOneCancellationWinsAndTheRejectionCanBeReplayed(JsonObject[] writes, JsonObject first, JsonObject second)
    {
        Assert.Single(writes, r => (bool)r["accepted"]!);
        var rejected = Assert.Single(writes, r => !(bool)r["accepted"]!);
        Assert.Equal("revision_conflict", (string?)rejected["failure"]!["error"]);
        var retry = (string?)rejected["operation_id"] == "race-1" ? first : second;
        Assert.True(JsonNode.DeepEquals(rejected, _store.Command(retry, _planner)));
        Assert.Equal("cancelled", (string?)_store.Overview(_project)["items"]![0]!["status"]);
    }

    private void GivenCannotSave(string missing)
    {
        var target = missing switch
        {
            "document" => "INSERT ON collaboration_documents",
            "workflow" => "UPDATE ON collaboration_workflows",
            "event" => "INSERT ON collaboration_events",
            "receipt" => "INSERT ON collaboration_receipts",
            _ => throw new ArgumentOutOfRangeException(nameof(missing))
        };
        ExecuteSql($"CREATE TRIGGER skip_change BEFORE {target} BEGIN SELECT RAISE(IGNORE); END");
    }

    private Exception? WhenTryingToCommit(JsonObject command) =>
        Record.Exception(() => _store.Command(command, _planner));

    private static void ThenStorageIsUnavailable(Exception? failure)
    {
        var fault = Assert.IsType<CollaborationFault>(failure);
        Assert.Equal("unavailable", fault.Category);
        Assert.Equal("storage_unavailable", fault.Code);
    }

    private void WhenWritesResume() => ExecuteSql("DROP TRIGGER skip_change");

    private object? ExecuteSql(string sql)
    {
        using var db = new SqliteConnection(new SqliteConnectionStringBuilder { DataSource = _path }.ToString());
        db.Open();
        using var command = db.CreateCommand();
        command.CommandText = sql;
        return command.ExecuteScalar();
    }

    private JsonObject WhenSubmitting(JsonObject request) => _store.Command(request, _planner);

    private static JsonObject ProjectCommand(Guid project, string name, string op, long expected) => new()
    {
        ["service_contract_version"] = "workflow-board/collaboration/2",
        ["schema_version"] = "2.0",
        ["project_ref"] = ProjectRef(project),
        ["command"] = name,
        ["operation_id"] = op,
        ["expected_revision"] = expected,
        ["payload"] = new JsonObject { ["name"] = "Component" }
    };

    private static JsonObject WorkflowCommand(Guid project, string workflow, string op)
    {
        var reference = ProjectRef(project);
        reference["workflow_id"] = workflow; reference["record_kind"] = "collaboration";
        return new JsonObject
        {
            ["service_contract_version"] = "workflow-board/collaboration/2",
            ["schema_version"] = "2.0",
            ["command"] = "workflow.create",
            ["workflow_ref"] = reference,
            ["operation_id"] = op,
            ["expected_revision"] = 0,
            ["payload"] = new JsonObject
            {
                ["title"] = "Assess workflow",
                ["goal"] = "Decide",
                ["scope"] = new JsonObject { ["included"] = "Review", ["excluded"] = "" },
                ["skill"] = new JsonObject { ["id"] = "design", ["version"] = null },
                ["external_work_refs"] = new JsonArray()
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
