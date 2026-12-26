using System.Security.Cryptography;
using System.Text;
using System.Text.Json.Nodes;
using Microsoft.Data.Sqlite;
using ProductRegistry.Applications;
using WorkRecords.Applications;
using WorkRecords.Domains;
using ProductRegistry.Sqlite;
using SqliteSupport;
using WorkRecords.Sqlite;
using Xunit;

namespace WorkRecords.Tests;

public sealed partial class WorkRecordScenarios : IDisposable
{
    private readonly string path;
    private readonly SqliteWorkRecords store;
    private readonly RecordScope human;
    private readonly RecordScope local;
    private readonly ProductRegistryService registry;
    private static readonly string[] Writer = ["read", "write", "export"];

    public WorkRecordScenarios()
    {
        var root = Environment.GetEnvironmentVariable("BOARD_TEST_SCRATCH") ?? Path.GetTempPath();
        Directory.CreateDirectory(root);
        path = Path.Combine(root, "board-records-" + Guid.NewGuid().ToString("N") + ".sqlite");
        var db = new BoardDatabase(path);
        SqliteProductRegistry.Initialize(db);
        SqliteWorkRecords.Initialize(db);
        store = new SqliteWorkRecords(db);
        registry = new ProductRegistryService(new SqliteProductRegistry(db));
        var id = NewProduct();
        human = new(id, true, "personal");
        local = new(id, false, "demo");
    }

    private Guid NewProduct()
    {
        var product = Guid.NewGuid();
        registry.Change(new(product, Guid.NewGuid(), 0, "巡檢", RegistrationAction.Create));
        return product;
    }

    public void Dispose()
    {
        using var connection = new SqliteConnection(new SqliteConnectionStringBuilder { DataSource = path }.ToString());
        SqliteConnection.ClearPool(connection);
        foreach (var suffix in new[] { "", "-shm", "-wal" }) File.Delete(path + suffix);
    }

    private static JsonObject Obj(string s) => JsonNode.Parse(s)!.AsObject();
    private static JsonObject Command(RecordScope scope, int expected, string type, string payload)
    {
        var c = new JsonObject
        {
            ["workflow_id"] = "inspection",
            ["operation_id"] = Guid.NewGuid().ToString(),
            ["expected_revision"] = expected,
            ["type"] = type,
            ["payload"] = Obj(payload)
        };
        if (scope.Human) c["service_contract_version"] = "framework-board/1";
        else c["namespace"] = scope.Namespace;
        return c;
    }
    private const string HumanCreate = """{"title":"月末巡檢","goal":"核對庫存","authorized_scope":"倉庫","workflow_kind":"audit","owner_skill":"ops","next_step":"排定工作","next_owner":"ops"}""";
    private const string LocalCreate = """{"title":"月末巡檢","goal":"核對庫存","authorized_scope":"倉庫","source":{"repo":"local","branch":"main","commit":"r1"},"policy_version":"1","template_version":"1","next_step":"排定工作","next_owner":"ops"}""";
    private JsonObject Write(RecordScope scope, int rev, string type, string payload) =>
        store.Execute(scope, Command(scope, rev, type, payload), "writer", Writer);

    [Fact]
    public void FT_H01_H07_HumanCreationKeepsItsFieldsAndReplaysTheOriginalReceiptAfterALaterWrite()
    {
        var inspection = GivenHumanInspectionWithInventoryNumber();

        var receipt = WhenCreatingHumanInspection(inspection);
        ThenInspectionIsPendingWithTheSuppliedFields();

        WhenAddingTicketCountTask();
        ThenCreationReplaysTheOriginalReceipt(inspection, receipt);

        var failure = WhenChangingTheGoalOnReplay(inspection);
        ThenOnlyTheTwoHumanEventsRemain(failure);
    }

    [Fact]
    public void FT_H10_OnlyExplicitlyCreatedIdentifiersResolveAndUnsafeSourceIsRejected()
    {
        GivenHumanInspection();

        var missing = WhenArchivingUnknownDocument();
        ThenNoImplicitDocumentOrTaskExists(missing);

        WhenCreatingDocumentWithTheSameName();
        ThenItsContentIsReadable();

        var failure = WhenSubmittingUnsafeSource();
        ThenSourceIsRejectedWithoutAnotherEvent(failure);
    }

    [Fact]
    public void FT_H02_H03_StartingDependentTaskAndCompletingItsPredecessorAreAtomic()
    {
        GivenReviewDependsOnPhotography();

        var early = WhenStartingReviewBeforePhotography();
        ThenCommandIsRejected(early);

        var incomplete = WhenHandingOffWithoutPhotographyResults();
        ThenMissingResultLeavesBothTasksUnchanged(incomplete);

        WhenHandingOverThreePhotos();
        ThenPhotographyIsCompleteAndReviewHasStarted();
    }

    [Fact]
    public void FT_H09_ImmutableFinalAndOptionalTombstoneSurviveRestart()
    {
        GivenFinalCountDocument();

        var revision = WhenEditingFinalDocumentDirectly();
        ThenCommandIsRejected(revision);

        WhenRecordingCorrectionAndArchiving();
        ThenRestartPreservesTombstoneOriginalAndCorrection();
    }

    [Fact]
    public void LP_05_ReviewerMustBeIndependentOfAllEarlierDocumentAuthorship()
    {
        var approval = GivenPlanWrittenByTheRequester();

        var selfReview = WhenAuthorApprovesOwnPlan(approval);
        ThenApprovalIsForbidden(selfReview);

        WhenIndependentReviewerApproves(approval);
        var replay = WhenReplayingWithReadAccessOnly(approval);
        ThenApprovalIsForbidden(replay);

        WhenAuthorAddsASupplement();
        ThenIndependentApprovalStillBelongsToFirstRevision();
    }

    [Fact]
    public void FT_H04_H05_DeferredTaskBlocksClosureAndRequiredDocumentsSurviveCompletion()
    {
        GivenInventoryTaskWaitingForDelivery();

        var closure = WhenClosingBeforeGoodsArrive();
        ThenCommandIsRejected(closure);

        WhenGoodsArriveAndRequiredReportIsWritten();
        var removal = WhenArchivingRequiredReport();
        ThenCommandIsRejected(removal);

        WhenCompletingInventoryAndRecordingHandoff();
        ThenCompletedInspectionKeepsReportHandoffAndLog();
    }

    private JsonObject GivenHumanInspectionWithInventoryNumber()
    {
        var command = Command(human, 0, "create_workflow", HumanCreate);
        command.Obj("payload")["extensions"] = new JsonObject { ["domain_field"] = "盤點-18" };
        return command;
    }

    private JsonObject WhenCreatingHumanInspection(JsonObject command) => store.Execute(human, command, "writer", Writer);

    private void ThenInspectionIsPendingWithTheSuppliedFields()
    {
        var created = store.Get(human, "inspection")!;
        Assert.Equal("human", created.Text("execution_kind"));
        Assert.Equal("pending", created.Text("status"));
        Assert.Equal("盤點-18", created.Obj("extensions").Text("domain_field"));
        Assert.Null(created["model"]);
        Assert.Null(created["source"]!["repo"]);
    }

    private void WhenAddingTicketCountTask()
    {
        Write(human, 1, "add_task", """{"id":"one","title":"點票","owner_skill":"ops"}""");
    }

    private void ThenCreationReplaysTheOriginalReceipt(JsonObject command, JsonObject receipt)
    {
        Assert.True(JsonNode.DeepEquals(receipt, store.Execute(human, command, "writer", Writer)));
    }

    private Exception? WhenChangingTheGoalOnReplay(JsonObject command)
    {
        command.Obj("payload")["goal"] = "另一項盤點";
        return Record.Exception(() => WhenCreatingHumanInspection(command));
    }

    private void ThenOnlyTheTwoHumanEventsRemain(Exception? failure)
    {
        Assert.Equal(409, Assert.IsType<WorkRecordFault>(failure).Status);
        Assert.Equal(2, store.Events(human, 0).Count);
        Assert.Empty(store.Events(local, 0));
    }

    private void GivenHumanInspection() => Write(human, 0, "create_workflow", HumanCreate);

    private Exception? WhenArchivingUnknownDocument() =>
        Record.Exception(() => Write(human, 1, "document", """{"id":"toString","action":"archive"}"""));

    private void ThenNoImplicitDocumentOrTaskExists(Exception? missing)
    {
        Assert.Equal("document_not_found", Assert.IsType<WorkRecordFault>(missing).Message);
        foreach (var id in new[] { "__proto__", "constructor", "prototype" })
        {
            var c = Command(human, 1, "transition", """{"status":"in_progress"}""");
            c.Obj("payload")["task_id"] = id;
            Assert.Equal("task_not_found", Assert.Throws<WorkRecordFault>(() => store.Execute(human, c, "writer", Writer)).Message);
        }
    }

    private void WhenCreatingDocumentWithTheSameName()
    {
        Write(human, 1, "document", """{"id":"toString","action":"create","content":"核對此名稱"}""");
    }

    private void ThenItsContentIsReadable()
    {
        Assert.Equal("核對此名稱", store.Document(human, "inspection", "toString", 1)!.Text("content"));
    }

    private Exception? WhenSubmittingUnsafeSource() =>
        Record.Exception(() => Write(human, 2, "update_workflow", """{"source":{"repo":"javascript:void(0)"}}"""));

    private void ThenSourceIsRejectedWithoutAnotherEvent(Exception? failure)
    {
        Assert.Equal("invalid_source", Assert.IsType<WorkRecordFault>(failure).Message);
        Assert.Equal(2, store.Events(human, 0).Count);
    }

    private void GivenReviewDependsOnPhotography()
    {
        Write(human, 0, "create_workflow", HumanCreate);
        Write(human, 1, "add_task", """{"id":"one","title":"拍照","owner_skill":"ops"}""");
        Write(human, 2, "add_task", """{"id":"two","title":"覆核","owner_skill":"review","dependencies":["one"]}""");
    }

    private Exception? WhenStartingReviewBeforePhotography() =>
        Record.Exception(() => Write(human, 3, "transition", """{"task_id":"two","status":"in_progress"}"""));

    private static void ThenCommandIsRejected(Exception? failure) => Assert.IsType<WorkRecordFault>(failure);

    private Exception? WhenHandingOffWithoutPhotographyResults()
    {
        Write(human, 3, "transition", """{"task_id":"one","status":"in_progress"}""");
        return Record.Exception(() => Write(human, 4, "transition",
            """{"task_id":"one","status":"completed","finding_status":"addressed","next_task_id":"two"}"""));
    }

    private void ThenMissingResultLeavesBothTasksUnchanged(Exception? error)
    {
        var failure = Assert.IsType<WorkRecordFault>(error);
        Assert.Equal("missing_task_result", failure.Message);
        Assert.Equal(4, store.Events(human, 0).Count);
        var steps = store.Get(human, "inspection")!["steps"]!;
        Assert.Equal("in_progress", (string?)steps["one"]!["status"]);
        Assert.Equal("pending", (string?)steps["two"]!["status"]);
    }

    private void WhenHandingOverThreePhotos()
    {
        Write(human, 4, "transition", """{"task_id":"one","status":"completed","result_summary":"取得 3 張照片","finding_status":"no_findings","next_task_id":"two"}""");
    }

    private void ThenPhotographyIsCompleteAndReviewHasStarted()
    {
        var w = store.Get(human, "inspection")!;
        Assert.Equal("completed", (string?)w["steps"]!["one"]!["status"]);
        Assert.Empty(w["steps"]!["one"]!["evidence_ids"]!.AsArray());
        Assert.Equal("in_progress", (string?)w["steps"]!["two"]!["status"]);
        Assert.Equal(5, (int)w["revision"]!);
    }

    private void GivenFinalCountDocument()
    {
        Write(human, 0, "create_workflow", HumanCreate);
        Write(human, 1, "document", """{"id":"plan","action":"create","content":"實際\r\n數量","final":true}""");
    }

    private Exception? WhenEditingFinalDocumentDirectly() =>
        Record.Exception(() => Write(human, 2, "document", """{"id":"plan","action":"revise","content":"更正"}"""));

    private void WhenRecordingCorrectionAndArchiving()
    {
        Write(human, 2, "document", """{"id":"plan","action":"revise","content":"更正","relation":"erratum"}""");
        Write(human, 3, "document", """{"id":"plan","action":"archive"}""");
    }

    private void ThenRestartPreservesTombstoneOriginalAndCorrection()
    {
        var restored = new SqliteWorkRecords(new BoardDatabase(path));
        var doc = restored.Get(human, "inspection")!["documents"]!["plan"]!;
        Assert.True((bool)doc["deleted"]!);
        Assert.Null(doc["revisions"]![0]!["content"]);
        Assert.Equal("實際\r\n數量", (string?)restored.Document(human, "inspection", "plan", 1)!["content"]);
        Assert.Equal(Convert.ToHexStringLower(SHA256.HashData(Encoding.UTF8.GetBytes("實際\r\n數量"))), (string?)doc["revisions"]![0]!["hash"]);
        Assert.Equal("erratum", (string?)doc["revisions"]![1]!["relation"]);
    }

    private JsonObject GivenPlanWrittenByTheRequester()
    {
        Write(local, 0, "create_workflow", LocalCreate);
        Write(local, 1, "document", """{"id":"plan","action":"create","content":"check","final":true}""");
        var approve = Command(local, 2, "approve", """{"document_id":"plan"}""");
        return approve;
    }

    private Exception? WhenAuthorApprovesOwnPlan(JsonObject approve) =>
        Record.Exception(() => store.Execute(local, approve, "writer", ["approve"]));

    private static void ThenApprovalIsForbidden(Exception? error) => Assert.Equal(403, Assert.IsType<WorkRecordFault>(error).Status);

    private void WhenIndependentReviewerApproves(JsonObject approve)
    {
        store.Execute(local, approve, "independent", ["approve"]);
    }

    private Exception? WhenReplayingWithReadAccessOnly(JsonObject approve) =>
        Record.Exception(() => store.Execute(local, approve, "independent", ["read"]));

    private void WhenAuthorAddsASupplement()
    {
        Write(local, 3, "document", """{"id":"plan","action":"revise","content":"extra","relation":"addendum"}""");
    }

    private void ThenIndependentApprovalStillBelongsToFirstRevision()
    {
        var context = store.Context(local, "inspection");
        Assert.Equal("independent", (string?)context["workflow"]!["approvals"]![0]!["principal"]);
        Assert.Equal(1, (int)context["workflow"]!["approvals"]![0]!["revision"]!);
        Assert.Empty(store.Events(human, 0));
    }

    private void GivenInventoryTaskWaitingForDelivery()
    {
        Write(human, 0, "create_workflow", HumanCreate);
        Write(human, 1, "update_workflow", """{"title":"更名後的盤點工作"}""");
        Write(human, 2, "add_task", """{"id":"scan","title":"盤點","owner_skill":"ops"}""");
        Write(human, 3, "transition", """{"task_id":"scan","status":"deferred","deferred_reason":"未到貨","resume_condition":"貨物到倉","workflow_status":"deferred"}""");
    }

    private Exception? WhenClosingBeforeGoodsArrive() =>
        Record.Exception(() => Write(human, 4, "transition", """{"workflow_status":"completed","workflow_result":"盤點結束","workflow_finding_status":"addressed"}"""));

    private void WhenGoodsArriveAndRequiredReportIsWritten()
    {
        Write(human, 4, "evidence", """{"id":"inbound","command":"倉庫紀錄","result":"已到貨","outcome":"not_run","environment":{}}""");
        Write(human, 5, "handoff", """{"next_step":"確認數量","next_owner":"ops","blockers":[],"failures":[],"limitations":[]}""");
        Write(human, 6, "transition", """{"next_task_id":"scan"}""");
        Write(human, 7, "document", """{"id":"report","action":"create","content":"盤點完成","required":true}""");
    }

    private Exception? WhenArchivingRequiredReport() =>
        Record.Exception(() => Write(human, 8, "document", """{"id":"report","action":"archive"}"""));

    private void WhenCompletingInventoryAndRecordingHandoff()
    {
        Write(human, 8, "transition", """{"task_id":"scan","status":"completed","result_summary":"確認三件","finding_status":"addressed","evidence_ids":["inbound"],"workflow_status":"completed","workflow_result":"盤點結束","workflow_finding_status":"addressed"}""");
        Write(human, 9, "log", """{"text":"覆核結果已交給營運"}""");
    }

    private void ThenCompletedInspectionKeepsReportHandoffAndLog()
    {
        var w = store.Get(human, "inspection")!;
        Assert.Equal("completed", (string?)w["current_phase"]);
        Assert.Equal("確認數量", (string?)w["handoffs"]![0]!["next_step"]);
        Assert.Equal("更名後的盤點工作", (string?)w["title"]);
        Assert.Equal("覆核結果已交給營運", (string?)w["logs"]![0]!["text"]);
        Assert.Equal("盤點完成", store.Document(human, "inspection", "report", 1)!.Text("content"));
    }
}
