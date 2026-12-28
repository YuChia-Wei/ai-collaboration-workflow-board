using System.Text;
using Microsoft.Data.Sqlite;
using SqliteSupport;
using WorkRecords.Sqlite;
using System.Text.Json.Nodes;
using WorkRecords.Domains;
using WorkRecords.Applications;
using Xunit;

namespace WorkRecords.Tests;

public sealed partial class WorkRecordScenarios
{
    [Fact]
    public void AppendingAfterTheLast32BitEventPreservesSequenceAndReplayWithinTheNamespace()
    {
        var entry = GivenLocalInspectionAtSequence(int.MaxValue);

        var receipt = WhenRecordingTheLog(entry);
        var replay = WhenRecordingTheLog(entry);

        ThenOneNewEventHasSequence(receipt, replay, 2_147_483_648L);
    }

    private JsonObject GivenLocalInspectionAtSequence(long last)
    {
        Write(local, 0, "create_workflow", LocalCreate);
        using var db = new BoardDatabase(path).Open();
        using var update = db.CreateCommand();
        update.CommandText = "UPDATE record_events SET seq=$last, body=json_set(body, '$.seq', $last)";
        update.Parameters.AddWithValue("$last", last);
        Assert.Equal(1, update.ExecuteNonQuery());
        return Command(local, 1, "log", """{"text":"盤點完成"}""");
    }

    private JsonObject WhenRecordingTheLog(JsonObject entry) => store.Execute(local, entry, "writer", Writer);

    private void ThenOneNewEventHasSequence(JsonObject receipt, JsonObject replay, long expected)
    {
        Assert.Equal(expected, (long)receipt["event_seq"]!);
        Assert.True(JsonNode.DeepEquals(receipt, replay));
        var saved = Assert.Single(store.Events(local, expected - 1))!;
        Assert.Equal(expected, (long)saved["seq"]!);
        Assert.Equal(2, (int)saved["after_revision"]!);
    }

    [Fact]
    public void FT_L16_FaultAtReceiptInsertionLeavesNoAttachmentOrEvent()
    {
        var evidence = GivenLocalEvidenceThatCannotSaveItsReceipt();

        var error = WhenRecordingEvidence(evidence);

        ThenNoAttachmentEventOrReceiptIsPublished(evidence, error);
    }

    [Fact]
    public void FT_H08_ZeroAffectedWorkflowRowsCannotPublishDocumentOrReceipt()
    {
        var draft = GivenDocumentWithSkippedWorkflowUpdate();

        var error = WhenSavingDocument(draft);

        ThenNoDocumentOrReceiptIsPublished(draft, error);
    }

    [Fact]
    public void FT_H06_H09_OwnerScopedOriginalBytesRemainOutsideTheAggregateMetadata()
    {
        var original = GivenLargeFinalDocument();

        WhenPublishingNineSupplements(original.Text);
        var otherOwner = WhenAnotherOwnerStartsTheSameInspection();

        ThenOnlyOriginalOwnerCanReadTheVersions(original, otherOwner);
        ThenMetadataRemainsSmall();
    }

    [Fact]
    public void FT_H08_FailureAtReceiptInsertionRollsBackMetadataOriginalBytesAndEvent()
    {
        var report = GivenReportThatCannotSaveItsReceipt();

        var error = WhenSavingDocument(report);

        ThenMetadataOriginalAndEventAreRolledBack(report, error);
    }

    [Fact]
    public void LP_02_ConcurrentWritersAndReplayUseIndependentSQLiteConnections()
    {
        var entries = GivenTwoLogsAtTheSameRevision();

        WhenRecordingBothLogsConcurrently(entries);

        ThenOnlyTheWinningLogCanBeReplayed(entries);
    }

    [Theory]
    [InlineData("unknown outcome", "invalid_evidence_outcome")]
    [InlineData("missing environment", "invalid_evidence_environment")]
    [InlineData("empty site", "invalid_evidence_environment")]
    [InlineData("unreadable attachment", "invalid_blob")]
    public void FT_L09_L13_RejectedEvidenceLeavesNoMetadataBlobOrReceipt(string problem, string code)
    {
        var evidence = GivenInspectionWithInvalidEvidence(problem);

        var error = WhenRecordingEvidence(evidence);

        ThenInvalidEvidenceLeavesNoTrace(evidence, error, code);
    }

    private JsonObject GivenLocalEvidenceThatCannotSaveItsReceipt()
    {
        Write(local, 0, "create_workflow", LocalCreate);
        GivenReceiptInsertionFails();
        var command = Command(local, 1, "evidence", """{"id":"one","command":"read","result":"found","outcome":"passed","source_commit":"r1","environment":{"site":"test"},"blob_base64":"AAEC"}""");
        return command;
    }

    private void GivenReceiptInsertionFails()
    {
        using var db = new SqliteConnection(new SqliteConnectionStringBuilder { DataSource = path }.ToString());
        db.Open();
        using var failure = db.CreateCommand();
        failure.CommandText = "CREATE TRIGGER stop_local_receipt BEFORE INSERT ON record_operations BEGIN SELECT RAISE(ABORT,'stop'); END";
        failure.ExecuteNonQuery();
    }

    private Exception? WhenRecordingEvidence(JsonObject evidence) =>
        Record.Exception(() => store.Execute(local, evidence, "writer", Writer));

    private void ThenNoAttachmentEventOrReceiptIsPublished(JsonObject command, Exception? error)
    {
        Assert.IsType<SqliteException>(error);
        Assert.Null(store.Receipt(local, command.Text("operation_id")));
        Assert.Single(store.Events(local, 0));
        Assert.Empty(store.Get(local, "inspection")!.Obj("evidence"));
        Assert.Equal(0L, CountStoredRows("record_blobs"));
    }

    private long CountStoredRows(string table)
    {
        using var db = new SqliteConnection(new SqliteConnectionStringBuilder { DataSource = path }.ToString());
        db.Open();
        using var count = db.CreateCommand();
        count.CommandText = "SELECT count(*) FROM " + table;
        return (long)count.ExecuteScalar()!;
    }

    private JsonObject GivenDocumentWithSkippedWorkflowUpdate()
    {
        Write(human, 0, "create_workflow", HumanCreate);
        using var db = new SqliteConnection(new SqliteConnectionStringBuilder { DataSource = path }.ToString());
        db.Open();
        using var trigger = db.CreateCommand();
        trigger.CommandText = "CREATE TRIGGER ignore_workflow BEFORE UPDATE ON record_workflows BEGIN SELECT RAISE(IGNORE); END";
        trigger.ExecuteNonQuery();
        var cmd = Command(human, 1, "document", """{"id":"draft","action":"create","content":"未提交"}""");
        return cmd;
    }

    private Exception? WhenSavingDocument(JsonObject command) =>
        Record.Exception(() => store.Execute(human, command, "writer", Writer));

    private void ThenNoDocumentOrReceiptIsPublished(JsonObject cmd, Exception? error)
    {
        Assert.Equal(409, Assert.IsType<WorkRecordFault>(error).Status);
        Assert.Null(store.Receipt(human, cmd.Text("operation_id")));
        Assert.Null(store.Document(human, "inspection", "draft", 1));
        Assert.Single(store.Events(human, 0));
        Assert.Equal(0L, CountStoredRows("record_documents"));
    }

    private (string Text, JsonObject Command) GivenLargeFinalDocument()
    {
        Write(human, 0, "create_workflow", HumanCreate);
        var text = new string('a', 240000);
        var version = Command(human, 1, "document", "{}");
        version["payload"] = new JsonObject { ["id"] = "large", ["action"] = "create", ["final"] = true, ["content"] = text };
        store.Execute(human, version, "writer", Writer);
        return (text, version);
    }

    private void WhenPublishingNineSupplements(string text)
    {
        for (var i = 0; i < 9; i++)
        {
            var change = Command(human, i + 2, "document", "{}");
            change["payload"] = new JsonObject { ["id"] = "large", ["action"] = "revise", ["relation"] = "addendum", ["content"] = text + i };
            store.Execute(human, change, "writer", Writer);
        }
    }

    private RecordScope WhenAnotherOwnerStartsTheSameInspection()
    {
        var other = human with { Owner = "second-owner" };
        Write(other, 0, "create_workflow", HumanCreate);
        return other;
    }

    private void ThenOnlyOriginalOwnerCanReadTheVersions((string Text, JsonObject Command) original, RecordScope other)
    {
        var (text, version) = original;
        Assert.Null(store.Document(other, "inspection", "large", 1));
        Assert.Null(store.Receipt(other, version.Text("operation_id")));
        Assert.Equal(text, (string?)store.Document(human, "inspection", "large", 1)!["content"]);
        Assert.Equal(text + "8", (string?)store.Document(human, "inspection", "large", 10)!["content"]);
    }

    private void ThenMetadataRemainsSmall()
    {
        Assert.True(Encoding.UTF8.GetByteCount(store.Get(human, "inspection")!.ToJsonString()) < 10000);
    }

    private JsonObject GivenReportThatCannotSaveItsReceipt()
    {
        Write(human, 0, "create_workflow", HumanCreate);
        GivenReceiptInsertionFails();
        var change = Command(human, 1, "document", """{"id":"report","action":"create","content":"未提交"}""");
        return change;
    }

    private void ThenMetadataOriginalAndEventAreRolledBack(JsonObject change, Exception? error)
    {
        Assert.IsType<SqliteException>(error);
        Assert.Null(store.Document(human, "inspection", "report", 1));
        Assert.Null(store.Receipt(human, change.Text("operation_id")));
        Assert.Single(store.Events(human, 0));
        Assert.Equal(1, store.Get(human, "inspection")!.Int("revision"));
        Assert.Equal(0L, CountStoredRows("record_documents"));
    }

    private JsonObject[] GivenTwoLogsAtTheSameRevision()
    {
        Write(local, 0, "create_workflow", LocalCreate);
        var commands = new[] { Command(local, 1, "log", """{"text":"盤點 A"}"""), Command(local, 1, "log", """{"text":"盤點 B"}""") };
        return commands;
    }

    private void WhenRecordingBothLogsConcurrently(JsonObject[] commands)
    {
        Parallel.ForEach(commands, c =>
        {
            try { new SqliteWorkRecords(new BoardDatabase(path)).Execute(local, c, "writer", Writer); }
            catch (WorkRecordFault e) when (e.Status == 409) { }
        });
    }

    private void ThenOnlyTheWinningLogCanBeReplayed(JsonObject[] commands)
    {
        Assert.Equal(2, store.Events(local, 0).Count);
        var winner = Assert.Single(commands, c => store.Receipt(local, (string)c["operation_id"]!) is not null);
        var confirmed = store.Execute(local, winner, "writer", Writer);
        Assert.Equal(2, (int)confirmed["revision"]!);
        winner["payload"]!["text"] = "changed";
        Assert.Equal(409, Assert.Throws<WorkRecordFault>(() => store.Execute(local, winner, "writer", Writer)).Status);
        Assert.Single(store.Get(local, "inspection")!["logs"]!.AsArray());
    }

    private JsonObject GivenInspectionWithInvalidEvidence(string problem)
    {
        var extra = problem switch
        {
            "unknown outcome" => """{"outcome":"not_run","environment":{"site":"local"},"blob_base64":""}""",
            "missing environment" => """{"outcome":"passed","environment":{},"blob_base64":""}""",
            "empty site" => """{"outcome":"interrupted","environment":{"site":null},"blob_base64":""}""",
            "unreadable attachment" => """{"outcome":"blocked","environment":{"site":"local"},"blob_base64":"a!"}""",
            _ => throw new ArgumentOutOfRangeException(nameof(problem))
        };
        Write(local, 0, "create_workflow", LocalCreate);
        var c = Command(local, 1, "evidence", """{"id":"inspection","command":"清點","source_commit":"r1","result":"完成"}""");
        c.Obj("payload").Merge(Obj(extra));
        return c;
    }

    private void ThenInvalidEvidenceLeavesNoTrace(JsonObject c, Exception? error, string code)
    {
        Assert.Equal(code, Assert.IsType<WorkRecordFault>(error).Message);
        Assert.Empty(store.Export(local).Obj("payload").Obj("blobs"));
        Assert.Empty(store.Get(local, "inspection")!.Obj("evidence"));
        Assert.Null(store.Receipt(local, c.Text("operation_id")));
    }
}
