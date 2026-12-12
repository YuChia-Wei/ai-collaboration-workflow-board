using System.Security.Cryptography;
using System.Text;
using System.Text.Json.Nodes;
using Microsoft.Data.Sqlite;
using ProductRegistry.Applications;
using WorkRecords.Applications;
using WorkRecords.Domains;
using WorkflowBoard.Sqlite;
using Xunit;

namespace WorkRecords.Tests;

public sealed class WorkRecordScenarios : IDisposable
{
    private readonly string path;
    private readonly SqliteWorkRecords store;
    private readonly RecordScope human;
    private readonly RecordScope local;
    private readonly ProductRegistryService registry;
    private static readonly string[] Writer = ["read","write","export"];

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
        human = new(id,true,"personal");
        local = new(id,false,"demo");
    }

    private Guid NewProduct()
    {
        var product=Guid.NewGuid();
        registry.Change(new(product,Guid.NewGuid(),0,"巡檢",RegistrationAction.Create));
        return product;
    }

    public void Dispose()
    {
        using var connection = new SqliteConnection(new SqliteConnectionStringBuilder {DataSource=path}.ToString());
        SqliteConnection.ClearPool(connection);
        foreach (var suffix in new[]{"","-shm","-wal"}) File.Delete(path+suffix);
    }

    private static JsonObject Obj(string s) => JsonNode.Parse(s)!.AsObject();
    private static JsonObject Command(RecordScope scope,int expected,string type,string payload)
    {
        var c = new JsonObject { ["workflow_id"]="inspection", ["operation_id"]=Guid.NewGuid().ToString(), ["expected_revision"]=expected,
            ["type"]=type, ["payload"]=Obj(payload) };
        if (scope.Human) c["service_contract_version"]="framework-board/1";
        else c["namespace"]=scope.Namespace;
        return c;
    }
    private const string HumanCreate = """{"title":"月末巡檢","goal":"核對庫存","authorized_scope":"倉庫","workflow_kind":"audit","owner_skill":"ops","next_step":"排定工作","next_owner":"ops"}""";
    private const string LocalCreate = """{"title":"月末巡檢","goal":"核對庫存","authorized_scope":"倉庫","source":{"repo":"local","branch":"main","commit":"r1"},"policy_version":"1","template_version":"1","next_step":"排定工作","next_owner":"ops"}""";
    private JsonObject Write(RecordScope scope,int rev,string type,string payload) =>
        store.Execute(scope,Command(scope,rev,type,payload),"writer",Writer);

    [Fact]
    public void FT_H01_H07_HumanCreationKeepsItsFieldsAndReplaysTheOriginalReceiptAfterALaterWrite()
    {
        var command=Command(human,0,"create_workflow",HumanCreate);
        command.Obj("payload")["extensions"]=new JsonObject{["domain_field"]="盤點-18"};
        var receipt=store.Execute(human,command,"writer",Writer);
        var created=store.Get(human,"inspection")!;
        Assert.Equal("human",created.Text("execution_kind"));
        Assert.Equal("pending",created.Text("status"));
        Assert.Equal("盤點-18",created.Obj("extensions").Text("domain_field"));
        Assert.Null(created["model"]);
        Assert.Null(created["source"]!["repo"]);
        Write(human,1,"add_task","""{"id":"one","title":"點票","owner_skill":"ops"}""");
        Assert.True(JsonNode.DeepEquals(receipt,store.Execute(human,command,"writer",Writer)));
        command.Obj("payload")["goal"]="另一項盤點";
        Assert.Equal(409,Assert.Throws<WorkRecordFault>(()=>store.Execute(human,command,"writer",Writer)).Status);
        Assert.Equal(2,store.Events(human,0).Count);
        Assert.Empty(store.Events(local,0));
    }

    [Fact]
    public void FT_H10_OnlyExplicitlyCreatedIdentifiersResolveAndUnsafeSourceIsRejected()
    {
        Write(human,0,"create_workflow",HumanCreate);
        Assert.Equal("document_not_found",Assert.Throws<WorkRecordFault>(()=>
            Write(human,1,"document","""{"id":"toString","action":"archive"}""")).Message);
        foreach(var id in new[]{"__proto__","constructor","prototype"})
        {
            var c=Command(human,1,"transition","""{"status":"in_progress"}""");
            c.Obj("payload")["task_id"]=id;
            Assert.Equal("task_not_found",Assert.Throws<WorkRecordFault>(()=>store.Execute(human,c,"writer",Writer)).Message);
        }
        Write(human,1,"document","""{"id":"toString","action":"create","content":"核對此名稱"}""");
        Assert.Equal("核對此名稱",store.Document(human,"inspection","toString",1)!.Text("content"));
        Assert.Equal("invalid_source",Assert.Throws<WorkRecordFault>(()=>
            Write(human,2,"update_workflow","""{"source":{"repo":"javascript:void(0)"}}""")).Message);
        Assert.Equal(2,store.Events(human,0).Count);
    }

    [Fact]
    public void FT_L16_FaultAtReceiptInsertionLeavesNoAttachmentOrEvent()
    {
        Write(local,0,"create_workflow",LocalCreate);
        using var db=new SqliteConnection(new SqliteConnectionStringBuilder {DataSource=path}.ToString());
        db.Open();
        using var failure=db.CreateCommand();
        failure.CommandText="CREATE TRIGGER stop_local_receipt BEFORE INSERT ON record_operations BEGIN SELECT RAISE(ABORT,'stop'); END";
        failure.ExecuteNonQuery();
        var command=Command(local,1,"evidence","""{"id":"one","command":"read","result":"found","outcome":"passed","source_commit":"r1","environment":{"site":"test"},"blob_base64":"AAEC"}""");
        Assert.Throws<SqliteException>(()=>store.Execute(local,command,"writer",Writer));
        Assert.Null(store.Receipt(local,command.Text("operation_id")));
        Assert.Single(store.Events(local,0));
        Assert.Empty(store.Get(local,"inspection")!.Obj("evidence"));
        failure.CommandText="SELECT count(*) FROM record_blobs";
        Assert.Equal(0L,(long)failure.ExecuteScalar()!);
    }

    [Fact]
    public void FT_H08_ZeroAffectedWorkflowRowsCannotPublishDocumentOrReceipt()
    {
        Write(human,0,"create_workflow",HumanCreate);
        using var db=new SqliteConnection(new SqliteConnectionStringBuilder {DataSource=path}.ToString());
        db.Open();
        using var trigger=db.CreateCommand();
        trigger.CommandText="CREATE TRIGGER ignore_workflow BEFORE UPDATE ON record_workflows BEGIN SELECT RAISE(IGNORE); END";
        trigger.ExecuteNonQuery();
        var cmd=Command(human,1,"document","""{"id":"draft","action":"create","content":"未提交"}""");
        Assert.Equal(409,Assert.Throws<WorkRecordFault>(()=>store.Execute(human,cmd,"writer",Writer)).Status);
        Assert.Null(store.Receipt(human,cmd.Text("operation_id")));
        Assert.Null(store.Document(human,"inspection","draft",1));
        Assert.Single(store.Events(human,0));
        trigger.CommandText="SELECT count(*) FROM record_documents";
        Assert.Equal(0L,(long)trigger.ExecuteScalar()!);
    }

    [Fact]
    public void FT_H02_H03_StartingDependentTaskAndCompletingItsPredecessorAreAtomic()
    {
        Write(human,0,"create_workflow",HumanCreate);
        Write(human,1,"add_task","""{"id":"one","title":"拍照","owner_skill":"ops"}""");
        Write(human,2,"add_task","""{"id":"two","title":"覆核","owner_skill":"review","dependencies":["one"]}""");
        Assert.Throws<WorkRecordFault>(() => Write(human,3,"transition","""{"task_id":"two","status":"in_progress"}"""));
        Write(human,3,"transition","""{"task_id":"one","status":"in_progress"}""");
        var failure = Assert.Throws<WorkRecordFault>(() => Write(human,4,"transition",
            """{"task_id":"one","status":"completed","finding_status":"addressed","next_task_id":"two"}"""));
        Assert.Equal("missing_task_result",failure.Message);
        Assert.Equal(4,store.Events(human,0).Count);
        Write(human,4,"transition","""{"task_id":"one","status":"completed","result_summary":"取得 3 張照片","finding_status":"no_findings","next_task_id":"two"}""");
        var w=store.Get(human,"inspection")!;
        Assert.Equal("completed",(string?)w["steps"]!["one"]!["status"]);
        Assert.Empty(w["steps"]!["one"]!["evidence_ids"]!.AsArray());
        Assert.Equal("in_progress",(string?)w["steps"]!["two"]!["status"]);
        Assert.Equal(5,(int)w["revision"]!);
    }

    [Fact]
    public void FT_H09_ImmutableFinalAndOptionalTombstoneSurviveRestart()
    {
        Write(human,0,"create_workflow",HumanCreate);
        Write(human,1,"document","""{"id":"plan","action":"create","content":"實際\r\n數量","final":true}""");
        Assert.Throws<WorkRecordFault>(() => Write(human,2,"document","""{"id":"plan","action":"revise","content":"更正"}"""));
        Write(human,2,"document","""{"id":"plan","action":"revise","content":"更正","relation":"erratum"}""");
        Write(human,3,"document","""{"id":"plan","action":"archive"}""");
        var restored=new SqliteWorkRecords(new BoardDatabase(path));
        var doc=restored.Get(human,"inspection")!["documents"]!["plan"]!;
        Assert.True((bool)doc["deleted"]!);
        Assert.Null(doc["revisions"]![0]!["content"]);
        Assert.Equal("實際\r\n數量",(string?)restored.Document(human,"inspection","plan",1)!["content"]);
        Assert.Equal(Convert.ToHexStringLower(SHA256.HashData(Encoding.UTF8.GetBytes("實際\r\n數量"))),(string?)doc["revisions"]![0]!["hash"]);
        Assert.Equal("erratum",(string?)doc["revisions"]![1]!["relation"]);
    }

    [Fact]
    public void LP_05_ReviewerMustBeIndependentOfAllEarlierDocumentAuthorship()
    {
        Write(local,0,"create_workflow",LocalCreate);
        Write(local,1,"document","""{"id":"plan","action":"create","content":"check","final":true}""");
        var approve=Command(local,2,"approve","""{"document_id":"plan"}""");
        Assert.Equal(403,Assert.Throws<WorkRecordFault>(()=>store.Execute(local,approve,"writer",["approve"])).Status);
        store.Execute(local,approve,"independent",["approve"]);
        Assert.Equal(403,Assert.Throws<WorkRecordFault>(()=>store.Execute(local,approve,"independent",["read"])).Status);
        Write(local,3,"document","""{"id":"plan","action":"revise","content":"extra","relation":"addendum"}""");
        var context=store.Context(local,"inspection");
        Assert.Equal("independent",(string?)context["workflow"]!["approvals"]![0]!["principal"]);
        Assert.Equal(1,(int)context["workflow"]!["approvals"]![0]!["revision"]!);
        Assert.Empty(store.Events(human,0));
    }

    [Fact]
    public void FT_H04_H05_DeferredTaskBlocksClosureAndRequiredDocumentsSurviveCompletion()
    {
        Write(human,0,"create_workflow",HumanCreate);
        Write(human,1,"update_workflow","""{"title":"更名後的盤點工作"}""");
        Write(human,2,"add_task","""{"id":"scan","title":"盤點","owner_skill":"ops"}""");
        Write(human,3,"transition","""{"task_id":"scan","status":"deferred","deferred_reason":"未到貨","resume_condition":"貨物到倉","workflow_status":"deferred"}""");
        Assert.Throws<WorkRecordFault>(()=>Write(human,4,"transition","""{"workflow_status":"completed","workflow_result":"盤點結束","workflow_finding_status":"addressed"}"""));
        Write(human,4,"evidence","""{"id":"inbound","command":"倉庫紀錄","result":"已到貨","outcome":"not_run","environment":{}}""");
        Write(human,5,"handoff","""{"next_step":"確認數量","next_owner":"ops","blockers":[],"failures":[],"limitations":[]}""");
        Write(human,6,"transition","""{"next_task_id":"scan"}""");
        Write(human,7,"document","""{"id":"report","action":"create","content":"盤點完成","required":true}""");
        Assert.Throws<WorkRecordFault>(()=>Write(human,8,"document","""{"id":"report","action":"archive"}"""));
        Write(human,8,"transition","""{"task_id":"scan","status":"completed","result_summary":"確認三件","finding_status":"addressed","evidence_ids":["inbound"],"workflow_status":"completed","workflow_result":"盤點結束","workflow_finding_status":"addressed"}""");
        Write(human,9,"log","""{"text":"覆核結果已交給營運"}""");
        var w=store.Get(human,"inspection")!;
        Assert.Equal("completed",(string?)w["current_phase"]);
        Assert.Equal("確認數量",(string?)w["handoffs"]![0]!["next_step"]);
        Assert.Equal("更名後的盤點工作",(string?)w["title"]);
        Assert.Equal("覆核結果已交給營運",(string?)w["logs"]![0]!["text"]);
    }

    [Fact]
    public void FT_H06_H09_OwnerScopedOriginalBytesRemainOutsideTheAggregateMetadata()
    {
        Write(human,0,"create_workflow",HumanCreate);
        var text=new string('a',240000);
        var version=Command(human,1,"document","{}");
        version["payload"]=new JsonObject {["id"]="large",["action"]="create",["final"]=true,["content"]=text};
        store.Execute(human,version,"writer",Writer);
        for (var i=0;i<9;i++)
        {
            var change=Command(human,i+2,"document","{}");
            change["payload"]=new JsonObject {["id"]="large",["action"]="revise",["relation"]="addendum",["content"]=text+i};
            store.Execute(human,change,"writer",Writer);
        }
        var other=human with {Owner="second-owner"};
        Write(other,0,"create_workflow",HumanCreate);
        Assert.Null(store.Document(other,"inspection","large",1));
        Assert.Null(store.Receipt(other,version.Text("operation_id")));
        Assert.Equal(text,(string?)store.Document(human,"inspection","large",1)!["content"]);
        Assert.Equal(text+"8",(string?)store.Document(human,"inspection","large",10)!["content"]);
        Assert.True(Encoding.UTF8.GetByteCount(store.Get(human,"inspection")!.ToJsonString())<10000);
    }

    [Fact]
    public void FT_H08_FailureAtReceiptInsertionRollsBackMetadataOriginalBytesAndEvent()
    {
        Write(human,0,"create_workflow",HumanCreate);
        using var db=new SqliteConnection(new SqliteConnectionStringBuilder {DataSource=path}.ToString());
        db.Open();
        using var fault=db.CreateCommand();
        fault.CommandText="CREATE TRIGGER refuse_receipt BEFORE INSERT ON record_operations BEGIN SELECT RAISE(ABORT,'test-injected fault'); END";
        fault.ExecuteNonQuery();
        var change=Command(human,1,"document","""{"id":"report","action":"create","content":"未提交"}""");
        Assert.Throws<SqliteException>(()=>store.Execute(human,change,"writer",Writer));
        Assert.Null(store.Document(human,"inspection","report",1));
        Assert.Null(store.Receipt(human,change.Text("operation_id")));
        Assert.Single(store.Events(human,0));
        Assert.Equal(1,store.Get(human,"inspection")!.Int("revision"));
        fault.CommandText="SELECT count(*) FROM record_documents";
        Assert.Equal(0L,(long)fault.ExecuteScalar()!);
    }

    [Fact]
    public void LP_03_06_FailedEvidenceCanCompleteAnInvestigationWithARequiredReport()
    {
        Write(local,0,"create_workflow",LocalCreate);
        Write(local,1,"add_step","""{"id":"audit","order":0,"title":"查驗未交貨","owner_skill":"ops"}""");
        Write(local,2,"update_step","""{"id":"audit","status":"active"}""");
        Write(local,3,"update_workflow","""{"status":"active","required_documents":["report"]}""");
        var missing=Assert.Throws<WorkRecordFault>(()=>Write(local,4,"update_step","""{"id":"audit","status":"completed","result":"供應方無回覆"}"""));
        Assert.Equal("missing_required_evidence",missing.Message);
        Write(local,4,"evidence","""{"id":"call","command":"詢問供應方","result":"逾時","source_commit":"r1","outcome":"failed","environment":{"round":1}}""");
        Write(local,5,"update_step","""{"id":"audit","status":"completed","result":"供應方無回覆","evidence_ids":["call"]}""");
        Assert.Throws<WorkRecordFault>(()=>Write(local,6,"update_workflow","""{"status":"completed"}"""));
        Write(local,6,"handoff","""{"next_step":"保存逾時報告","next_owner":"ops","blockers":[],"failures":["沒有回覆"],"limitations":[]}""");
        Write(local,7,"document","""{"action":"create","id":"report","content":"無法確認到貨","required":true,"final":true}""");
        Assert.Throws<WorkRecordFault>(()=>Write(local,8,"document","""{"action":"archive","id":"report"}"""));
        Write(local,8,"update_workflow","""{"status":"completed"}""");
        var w=store.Get(local,"inspection")!;
        Assert.Equal("completed",(string?)w["status"]);
        Assert.Equal("failed",(string?)w["evidence"]!["call"]!["outcome"]);
        Assert.Equal("供應方無回覆",(string?)w["steps"]!["audit"]!["result"]);
        Assert.Empty(store.Context(local,"inspection").Arr("missing_required_documents"));
        Assert.True((bool)PortableRecords.Preflight(store.Export(local))["valid"]!);
    }

    [Fact]
    public void LP_02_ConcurrentWritersAndReplayUseIndependentSQLiteConnections()
    {
        Write(local,0,"create_workflow",LocalCreate);
        var commands=new[]{Command(local,1,"log","""{"text":"盤點 A"}"""),Command(local,1,"log","""{"text":"盤點 B"}""")};
        Parallel.ForEach(commands,c =>
        {
            try { new SqliteWorkRecords(new BoardDatabase(path)).Execute(local,c,"writer",Writer); }
            catch (WorkRecordFault e) when (e.Status==409) { }
        });
        Assert.Equal(2,store.Events(local,0).Count);
        var winner=Assert.Single(commands,c=>store.Receipt(local,(string)c["operation_id"]!) is not null);
        var confirmed=store.Execute(local,winner,"writer",Writer);
        Assert.Equal(2,(int)confirmed["revision"]!);
        winner["payload"]!["text"]="changed";
        Assert.Equal(409,Assert.Throws<WorkRecordFault>(()=>store.Execute(local,winner,"writer",Writer)).Status);
        Assert.Single(store.Get(local,"inspection")!["logs"]!.AsArray());
    }

    [Theory]
    [InlineData("""{"outcome":"not_run","environment":{"site":"local"},"blob_base64":""}""","invalid_evidence_outcome")]
    [InlineData("""{"outcome":"passed","environment":{},"blob_base64":""}""","invalid_evidence_environment")]
    [InlineData("""{"outcome":"interrupted","environment":{"site":null},"blob_base64":""}""","invalid_evidence_environment")]
    [InlineData("""{"outcome":"blocked","environment":{"site":"local"},"blob_base64":"a!"}""","invalid_blob")]
    public void FT_L09_L13_RejectedEvidenceLeavesNoMetadataBlobOrReceipt(string extra,string code)
    {
        Write(local,0,"create_workflow",LocalCreate);
        var c=Command(local,1,"evidence","""{"id":"inspection","command":"清點","source_commit":"r1","result":"完成"}""");
        c.Obj("payload").Merge(Obj(extra));
        Assert.Equal(code,Assert.Throws<WorkRecordFault>(()=>store.Execute(local,c,"writer",Writer)).Message);
        Assert.Empty(store.Export(local).Obj("payload").Obj("blobs"));
        Assert.Empty(store.Get(local,"inspection")!.Obj("evidence"));
        Assert.Null(store.Receipt(local,c.Text("operation_id")));
    }

    [Theory]
    [InlineData("package-hash")]
    [InlineData("unsafe-external-effects")]
    [InlineData("snapshot")]
    [InlineData("snapshot-status")]
    [InlineData("snapshot-invalid-status-type")]
    [InlineData("snapshot-revision-bool")]
    [InlineData("snapshot-missing-documents")]
    [InlineData("snapshot-step-status")]
    [InlineData("receipt-accepted")]
    [InlineData("receipt-identity")]
    [InlineData("receipt-principal")]
    [InlineData("receipt-hash")]
    [InlineData("receipt-revision-bool")]
    [InlineData("operation-hash")]
    [InlineData("event-namespace")]
    [InlineData("event-workflow")]
    [InlineData("event-operation")]
    [InlineData("event-revision")]
    [InlineData("event-client")]
    [InlineData("approval-author")]
    [InlineData("blob")]
    [InlineData("role")]
    public void FT_X02_X03_X04_TamperingIsRejectedBeforePublishingAnyTarget(string forgery)
    {
        Write(local,0,"create_workflow",LocalCreate);
        Write(local,1,"evidence","""{"id":"scan","command":"scan","result":"1 file","outcome":"failed","source_commit":"r1","environment":{"os":"test"},"blob_base64":"AAEC"}""");
        Write(local,2,"add_step","""{"id":"audit","order":1,"title":"核對","owner_skill":"audit"}""");
        Write(local,3,"document","""{"action":"create","id":"plan","name":"計劃","kind":"plan","content":"核對","final":true}""");
        var approval=Command(local,4,"approve","""{"document_id":"plan"}""");
        store.Execute(local,approval,"independent",["approve"]);
        var original=store.Export(local);
        var package=original.Copy();
        var p=package.Obj("payload");
        var workflow=p.Arr("workflows").Single()!.AsObject();
        var evt=p.Arr("events").Last()!.AsObject();
        var operation=p.Arr("operations").Single(o=>o!.AsObject().Text("id")==approval.Text("operation_id"))!.AsObject();
        var receipt=Obj(operation.Text("result"));
        var grant=p.Arr("role_mapping").Single(r=>r!.AsObject().Text("principal")=="writer")!.AsObject();
        switch(forgery)
        {
            case "package-hash": package["manifest"]!["payload_sha256"]=new string('0',64); break;
            case "unsafe-external-effects": package["manifest"]!["external_effects_enabled"]=true; break;
            case "snapshot": workflow["title"]="偽造"; break;
            case "snapshot-status": workflow["status"]="invented"; break;
            case "snapshot-invalid-status-type": workflow["status"]=1; break;
            case "snapshot-revision-bool": workflow["revision"]=true; break;
            case "snapshot-missing-documents": workflow["required_documents"]=null; break;
            case "snapshot-step-status": workflow["steps"]!["audit"]!["status"]="invented"; break;
            case "receipt-accepted": receipt["accepted"]=false; break;
            case "receipt-identity": receipt["operation_id"]="other"; break;
            case "receipt-principal": receipt["principal"]="other"; break;
            case "receipt-hash": receipt["payload_hash"]=new string('0',64); break;
            case "receipt-revision-bool": receipt["revision"]=true; break;
            case "operation-hash": operation["payload_hash"]=new string('0',64); break;
            case "event-namespace": evt["command"]!["namespace"]="other"; break;
            case "event-workflow": evt["command"]!["workflow_id"]="other"; break;
            case "event-operation": evt["command"]!["operation_id"]="other"; break;
            case "event-revision": evt["after_revision"]=7; break;
            case "event-client": evt["client"]="other"; break;
            case "approval-author":
                // Make the receipt, grant and snapshot agree with a self-approval. Replay must still refuse it.
                grant.Arr("roles").Add("approve");
                evt["principal"]="writer";
                operation["principal"]="writer";
                receipt["principal"]="writer";
                workflow["approvals"]![0]!["principal"]="writer";
                break;
            case "blob": p.Obj("blobs")[p.Obj("blobs").Single().Key]="AwQ="; break;
            case "role": grant["roles"]=new JsonArray("read"); break;
            default: throw new ArgumentException("Unknown test case",nameof(forgery));
        }
        operation["result"]=receipt.ToJsonString();
        if (forgery!="package-hash") package["manifest"]!["payload_sha256"]=RecordJson.Hash(p);
        var target=local with {ProductId=NewProduct()};
        Assert.Equal(422,Assert.Throws<WorkRecordFault>(()=>PortableRecords.Preflight(package)).Status);
        Assert.Equal(422,Assert.Throws<WorkRecordFault>(()=>store.Restore(target,package,true)).Status);
        Assert.Empty(store.List(target));
        Assert.Empty(store.Events(target,0));
        Assert.Null(store.Receipt(target,approval.Text("operation_id")));
        // A valid restore must still be allowed on this exact destination.
        store.Restore(target,original,true);
        Assert.Equal(5,store.Get(target,"inspection")!.Int("revision"));
    }

    [Fact]
    public void FT_X04_BooleanIsNotARevisionEvenWhenItsNumericEquivalentWouldMatch()
    {
        Write(local,0,"create_workflow",LocalCreate);
        var invalid=Command(local,1,"log","""{"text":"未寫入"}""");
        invalid["expected_revision"]=true;
        Assert.Throws<WorkRecordFault>(()=>store.Execute(local,invalid,"writer",Writer));
        Assert.Single(store.Events(local,0));
        Assert.Null(store.Receipt(local,invalid.Text("operation_id")));
    }

    [Fact]
    public void FT_X05_RestoredArchiveKeepsBytesAndReceiptsAndCanContinueIndependently()
    {
        Write(local,0,"create_workflow",LocalCreate);
        var committed=Write(local,1,"evidence","""{"id":"scan","command":"scan","result":"1 file","outcome":"failed","source_commit":"r1","environment":{"os":"test"},"blob_base64":"AAEC"}""");
        var package=store.Export(local);
        var target=local with {ProductId=NewProduct()};
        Assert.Throws<WorkRecordFault>(()=>store.Restore(target,package,false));
        store.Restore(target,package,true);
        Assert.Equal(new byte[]{0,1,2},store.Blob(target,Convert.ToHexStringLower(SHA256.HashData(new byte[]{0,1,2}))));
        Assert.True(JsonNode.DeepEquals(committed,store.Receipt(target,committed.Text("operation_id"))));
        Write(target,2,"log","""{"text":"新位置續作"}""");
        Assert.Equal(409,Assert.Throws<WorkRecordFault>(()=>store.Restore(target,package,true)).Status);
        Assert.Equal(3,(int)store.Get(target,"inspection")!["revision"]!);
        Assert.Equal(2,(int)store.Get(local,"inspection")!["revision"]!);
    }
}
