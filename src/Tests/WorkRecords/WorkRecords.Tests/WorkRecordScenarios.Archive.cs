using System.Security.Cryptography;
using System.Text.Json.Nodes;
using WorkRecords.Domains;
using WorkRecords.Applications;
using Xunit;

namespace WorkRecords.Tests;

public sealed partial class WorkRecordScenarios
{
    [Fact]
    public void LP_03_06_FailedEvidenceCanCompleteAnInvestigationWithARequiredReport()
    {
        GivenInvestigationRequiringAReport();

        var missing = WhenCompletingWithoutEvidence();
        ThenEvidenceIsRequired(missing);

        WhenAttachingFailedCallAndEndingInvestigation();
        var closure = WhenClosingWithoutReport();
        ThenCommandIsRejected(closure);

        WhenRecordingHandoffAndFinalReport();
        var removal = WhenRemovingFinalReport();
        ThenCommandIsRejected(removal);

        WhenClosingWithReport();
        ThenInvestigationIsCompleteWithFailedEvidenceIntact();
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
        var archive = GivenApprovedInspectionArchive();
        var target = GivenEmptyDestination();
        var tampered = GivenTamperedCopy(archive, forgery);

        var attempts = WhenCheckingAndRestoring(tampered, target);
        ThenBothChecksRejectBeforePublishing(attempts, target, archive.Approval);

        WhenRestoringOriginal(target, archive.Package);
        ThenAllFiveRevisionsAreRecovered(target);
    }

    [Fact]
    public void FT_X04_BooleanIsNotARevisionEvenWhenItsNumericEquivalentWouldMatch()
    {
        var invalid = GivenLogWithBooleanRevision();

        var failure = WhenRecordingLog(invalid);

        ThenLogIsRejectedWithoutEventOrReceipt(invalid, failure);
    }

    [Fact]
    public void FT_X05_RestoredArchiveKeepsBytesAndReceiptsAndCanContinueIndependently()
    {
        var (archive, receipt) = GivenArchiveWithEvidence();
        var target = GivenEmptyDestination();

        var unconfirmed = WhenRestoringWithoutConfirmation(target, archive);
        ThenCommandIsRejected(unconfirmed);

        WhenRestoringOriginal(target, archive);
        ThenBytesAndReceiptArePreserved(target, receipt);

        WhenContinuingInRestoredProduct(target);
        ThenRestoreCannotOverwriteNewWorkOrChangeTheSource(target, archive);
    }

    private void GivenInvestigationRequiringAReport()
    {
        Write(local, 0, "create_workflow", LocalCreate);
        Write(local, 1, "add_step", """{"id":"audit","order":0,"title":"查驗未交貨","owner_skill":"ops"}""");
        Write(local, 2, "update_step", """{"id":"audit","status":"active"}""");
        Write(local, 3, "update_workflow", """{"status":"active","required_documents":["report"]}""");
    }

    private Exception? WhenCompletingWithoutEvidence() =>
        Record.Exception(() => Write(local, 4, "update_step", """{"id":"audit","status":"completed","result":"供應方無回覆"}"""));

    private static void ThenEvidenceIsRequired(Exception? error)
    {
        Assert.Equal("missing_required_evidence", Assert.IsType<WorkRecordFault>(error).Message);
    }

    private void WhenAttachingFailedCallAndEndingInvestigation()
    {
        Write(local, 4, "evidence", """{"id":"call","command":"詢問供應方","result":"逾時","source_commit":"r1","outcome":"failed","environment":{"round":1}}""");
        Write(local, 5, "update_step", """{"id":"audit","status":"completed","result":"供應方無回覆","evidence_ids":["call"]}""");
    }

    private Exception? WhenClosingWithoutReport() =>
        Record.Exception(() => Write(local, 6, "update_workflow", """{"status":"completed"}"""));

    private void WhenRecordingHandoffAndFinalReport()
    {
        Write(local, 6, "handoff", """{"next_step":"保存逾時報告","next_owner":"ops","blockers":[],"failures":["沒有回覆"],"limitations":[]}""");
        Write(local, 7, "document", """{"action":"create","id":"report","content":"無法確認到貨","required":true,"final":true}""");
    }

    private Exception? WhenRemovingFinalReport() =>
        Record.Exception(() => Write(local, 8, "document", """{"action":"archive","id":"report"}"""));

    private void WhenClosingWithReport()
    {
        Write(local, 8, "update_workflow", """{"status":"completed"}""");
    }

    private void ThenInvestigationIsCompleteWithFailedEvidenceIntact()
    {
        var w = store.Get(local, "inspection")!;
        Assert.Equal("completed", (string?)w["status"]);
        Assert.Equal("failed", (string?)w["evidence"]!["call"]!["outcome"]);
        Assert.Equal("供應方無回覆", (string?)w["steps"]!["audit"]!["result"]);
        Assert.Empty(store.Context(local, "inspection").Arr("missing_required_documents"));
        Assert.True((bool)PortableRecords.Preflight(store.Export(local))["valid"]!);
    }

    private (JsonObject Package, JsonObject Approval) GivenApprovedInspectionArchive()
    {
        Write(local, 0, "create_workflow", LocalCreate);
        Write(local, 1, "evidence", """{"id":"scan","command":"scan","result":"1 file","outcome":"failed","source_commit":"r1","environment":{"os":"test"},"blob_base64":"AAEC"}""");
        Write(local, 2, "add_step", """{"id":"audit","order":1,"title":"核對","owner_skill":"audit"}""");
        Write(local, 3, "document", """{"action":"create","id":"plan","name":"計劃","kind":"plan","content":"核對","final":true}""");
        var approval = Command(local, 4, "approve", """{"document_id":"plan"}""");
        store.Execute(local, approval, "independent", ["approve"]);
        var original = store.Export(local);
        return (original, approval);
    }

    private RecordScope GivenEmptyDestination() => local with { ProductId = NewProduct() };

    private static JsonObject GivenTamperedCopy((JsonObject Package, JsonObject Approval) archive, string forgery)
    {
        var (original, approval) = archive;
        var package = original.Copy();
        var p = package.Obj("payload");
        var workflow = p.Arr("workflows").Single()!.AsObject();
        var evt = p.Arr("events").Last()!.AsObject();
        var operation = p.Arr("operations").Single(o => o!.AsObject().Text("id") == approval.Text("operation_id"))!.AsObject();
        var receipt = Obj(operation.Text("result"));
        var grant = p.Arr("role_mapping").Single(r => r!.AsObject().Text("principal") == "writer")!.AsObject();
        switch (forgery)
        {
            case "package-hash": package["manifest"]!["payload_sha256"] = new string('0', 64); break;
            case "unsafe-external-effects": package["manifest"]!["external_effects_enabled"] = true; break;
            case "snapshot": workflow["title"] = "偽造"; break;
            case "snapshot-status": workflow["status"] = "invented"; break;
            case "snapshot-invalid-status-type": workflow["status"] = 1; break;
            case "snapshot-revision-bool": workflow["revision"] = true; break;
            case "snapshot-missing-documents": workflow["required_documents"] = null; break;
            case "snapshot-step-status": workflow["steps"]!["audit"]!["status"] = "invented"; break;
            case "receipt-accepted": receipt["accepted"] = false; break;
            case "receipt-identity": receipt["operation_id"] = "other"; break;
            case "receipt-principal": receipt["principal"] = "other"; break;
            case "receipt-hash": receipt["payload_hash"] = new string('0', 64); break;
            case "receipt-revision-bool": receipt["revision"] = true; break;
            case "operation-hash": operation["payload_hash"] = new string('0', 64); break;
            case "event-namespace": evt["command"]!["namespace"] = "other"; break;
            case "event-workflow": evt["command"]!["workflow_id"] = "other"; break;
            case "event-operation": evt["command"]!["operation_id"] = "other"; break;
            case "event-revision": evt["after_revision"] = 7; break;
            case "event-client": evt["client"] = "other"; break;
            case "approval-author":
                // Make the receipt, grant and snapshot agree with a self-approval. Replay must still refuse it.
                grant.Arr("roles").Add("approve");
                evt["principal"] = "writer";
                operation["principal"] = "writer";
                receipt["principal"] = "writer";
                workflow["approvals"]![0]!["principal"] = "writer";
                break;
            case "blob": p.Obj("blobs")[p.Obj("blobs").Single().Key] = "AwQ="; break;
            case "role": grant["roles"] = new JsonArray("read"); break;
            default: throw new ArgumentException("Unknown test case", nameof(forgery));
        }
        operation["result"] = receipt.ToJsonString();
        if (forgery != "package-hash") package["manifest"]!["payload_sha256"] = RecordJson.Hash(p);
        return package;
    }

    private (Exception? Check, Exception? Restore) WhenCheckingAndRestoring(JsonObject package, RecordScope target)
    {
        var check = Record.Exception(() => PortableRecords.Preflight(package));
        var restore = Record.Exception(() => store.Restore(target, package, true));
        return (check, restore);
    }

    private void ThenBothChecksRejectBeforePublishing((Exception? Check, Exception? Restore) attempts, RecordScope target, JsonObject approval)
    {
        Assert.Equal(422, Assert.IsType<WorkRecordFault>(attempts.Check).Status);
        Assert.Equal(422, Assert.IsType<WorkRecordFault>(attempts.Restore).Status);
        Assert.Empty(store.List(target));
        Assert.Empty(store.Events(target, 0));
        Assert.Null(store.Receipt(target, approval.Text("operation_id")));
    }

    private void WhenRestoringOriginal(RecordScope target, JsonObject original) => store.Restore(target, original, true);

    private void ThenAllFiveRevisionsAreRecovered(RecordScope target)
    {
        Assert.Equal(5, store.Get(target, "inspection")!.Int("revision"));
    }

    private JsonObject GivenLogWithBooleanRevision()
    {
        Write(local, 0, "create_workflow", LocalCreate);
        var invalid = Command(local, 1, "log", """{"text":"未寫入"}""");
        invalid["expected_revision"] = true;
        return invalid;
    }

    private Exception? WhenRecordingLog(JsonObject invalid) =>
        Record.Exception(() => store.Execute(local, invalid, "writer", Writer));

    private void ThenLogIsRejectedWithoutEventOrReceipt(JsonObject invalid, Exception? failure)
    {
        Assert.IsType<WorkRecordFault>(failure);
        Assert.Single(store.Events(local, 0));
        Assert.Null(store.Receipt(local, invalid.Text("operation_id")));
    }

    private (JsonObject Archive, JsonObject Receipt) GivenArchiveWithEvidence()
    {
        Write(local, 0, "create_workflow", LocalCreate);
        var committed = Write(local, 1, "evidence", """{"id":"scan","command":"scan","result":"1 file","outcome":"failed","source_commit":"r1","environment":{"os":"test"},"blob_base64":"AAEC"}""");
        var package = store.Export(local);
        return (package, committed);
    }

    private Exception? WhenRestoringWithoutConfirmation(RecordScope target, JsonObject package) =>
        Record.Exception(() => store.Restore(target, package, false));

    private void ThenBytesAndReceiptArePreserved(RecordScope target, JsonObject committed)
    {
        Assert.Equal(new byte[] { 0, 1, 2 }, store.Blob(target, Convert.ToHexStringLower(SHA256.HashData(new byte[] { 0, 1, 2 }))));
        Assert.True(JsonNode.DeepEquals(committed, store.Receipt(target, committed.Text("operation_id"))));
    }

    private void WhenContinuingInRestoredProduct(RecordScope target)
    {
        Write(target, 2, "log", """{"text":"新位置續作"}""");
    }

    private void ThenRestoreCannotOverwriteNewWorkOrChangeTheSource(RecordScope target, JsonObject package)
    {
        Assert.Equal(409, Assert.Throws<WorkRecordFault>(() => store.Restore(target, package, true)).Status);
        Assert.Equal(3, (int)store.Get(target, "inspection")!["revision"]!);
        Assert.Equal(2, (int)store.Get(local, "inspection")!["revision"]!);
    }
}
