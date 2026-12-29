using System.Text.Json.Nodes;
using Delivery.Domains;
using Microsoft.Data.Sqlite;
using ProductBacklog.Domains;
using ProductRegistry.Applications;
using SourceObservation.Domains;
using WorkRecords.Applications;
using Xunit;

namespace WorkflowBoard.Desktop.Tests;

public sealed class FeatureScenarios : IDisposable
{
    private readonly string _directory = Path.Combine(Environment.GetEnvironmentVariable("BOARD_TEST_SCRATCH")
        ?? Path.GetTempPath(), "board-features-" + Guid.NewGuid().ToString("N"));
    private readonly Guid _product = Guid.NewGuid();
    private readonly Guid _card = Guid.NewGuid();
    private DesktopWorkspace _space;
    private const string Flow = "appointments";
    private const string At = "2026-12-02T01:00:00.000Z";

    public FeatureScenarios() => _space = DesktopWorkspace.Open(_directory);

    public void Dispose()
    {
        _space.Dispose();
        using var pool = new SqliteConnection(new SqliteConnectionStringBuilder { DataSource = _space.DatabasePath }.ToString());
        SqliteConnection.ClearPool(pool);
        Directory.Delete(_directory, recursive: true);
    }

    [Fact]
    public async Task StaleSourceRejectsTheWholeSelectionAndOriginalVersionsSurviveReopenAndUnlink()
    {
        await GivenProductWithNativeCard();
        var native = new WorkSource("週日排班", _card.ToString(), "1");
        var external = new WorkSource("調整門診", "sunday", "v2", "clinic");
        await GivenObservation("v1", "舊公告");
        var stale = WorkflowOperations.Links(Flow, 0, [native, external with { Version = "v1" }], "核對週日預約", "比對排班與公告");
        await GivenObservation("v2", external.Title);

        var rejection = await stale.SubmitAsync(_space, _product);
        Assert.False(rejection.Accepted);
        Assert.Equal("pbi_version_conflict", rejection.Error);
        Assert.Empty(_space.Storage.Collaboration.Overview(_product)["items"]!.AsArray());

        var creation = WorkflowOperations.Links(Flow, 0, [native, external], "核對週日預約", "比對排班與公告");
        var operation = Guid.NewGuid();
        await WhenSubmittingTwiceWithRestart(creation, operation);
        await GivenObservation("v3", "最新公告");
        var link = Assert.Single(_space.Storage.Collaboration.Overview(_product)["items"]!.AsArray());
        Assert.Equal(1, (int)link!["revision"]!);
        Assert.Equal("v2", (string?)link["pbis"]![1]!["source_version"]);

        await WhenAccepted(WorkflowOperations.Links(Flow, 1, [native, external], remove: true));
        var updated = Assert.Single(_space.Storage.Collaboration.Overview(_product)["items"]!.AsArray());
        Assert.Empty(updated!["pbis"]!.AsArray());
        Assert.Equal("調整門診", (string?)updated["history"]![0]!["pbis"]![1]!["title"]);
        Assert.Equal("unlinked", (string?)updated["history"]![1]!["action"]);
        Assert.Empty(await _space.PendingAsync());
    }

    [Fact]
    public async Task APlanCanBeExecutedAndTheWorkerAndResultReadBackAfterReopening()
    {
        await GivenProductWithNativeCard();
        await WhenAccepted(WorkflowOperations.Links(Flow, 0, [], "核對門診", "核對星期日的預約"));
        await WhenAccepted(WorkflowOperations.FirstPlan(Flow, 1, "核對星期日的預約", ["核對時段"], "沒有重複預約"));
        await WhenAccepted(WorkflowOperations.Action(Flow, 2, "workflow.start", "開始", new()));

        var ready = Assert.Single(WorkflowOperations.Detail(_space.Storage.Collaboration, _product, Flow, 3).Tasks);
        Assert.True((bool)ready["claimable"]!);
        await WhenAccepted(WorkflowOperations.Claim(Flow, 3, ready));
        var assigned = Assert.Single(WorkflowOperations.Detail(_space.Storage.Collaboration, _product, Flow, 4).Tasks);
        await WhenAccepted(WorkflowOperations.Progress(Flow, 4, assigned, "已核對上午", false));
        await WhenAccepted(WorkflowOperations.Progress(Flow, 5, assigned, "沒有重複時段", true));
        await WhenAccepted(WorkflowOperations.Action(Flow, 6, "workflow.complete", "完成",
            new() { ["summary"] = "門診排班確認完畢", ["document_refs"] = new JsonArray() }));
        Reopen();

        var detail = WorkflowOperations.Detail(_space.Storage.Collaboration, _product, Flow, 7);
        Assert.Equal("completed", (string?)detail.Header["status"]);
        var report = WorkflowOperations.TaskDetail(_space.Storage.Collaboration, _product, Flow, 7, Assert.Single(detail.Tasks));
        Assert.Equal("已核對上午", (string?)report["progress"]!["summary"]);
        Assert.Equal("human", (string?)report["result"]!["actor"]!["kind"]);
        Assert.Equal("沒有重複時段", (string?)report["result"]!["summary"]);
        Assert.Empty(await _space.PendingAsync());
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public async Task CheckingAnInterruptedWorkflowNeverCreatesItAndRetryUsesTheOriginalSelection(bool committed)
    {
        await GivenProductWithNativeCard();
        var command = WorkflowOperations.Links(Flow, 0, [new("週日排班", _card.ToString(), "1")], "門診", "核對班表");
        RunSql("""
            CREATE TRIGGER interrupt_workflow BEFORE INSERT ON collaboration_receipts
            BEGIN SELECT RAISE(ABORT, 'interrupted receipt'); END;
            """);
        await Assert.ThrowsAsync<SqliteException>(() => command.SubmitAsync(_space, _product));
        RunSql("DROP TRIGGER interrupt_workflow");
        var pending = Assert.Single(await _space.PendingAsync());
        Assert.Empty(_space.Storage.Collaboration.Overview(_product)["items"]!.AsArray());
        if (committed)
        {
            // Simulate a completed database commit whose result never reached the window.
            var result = WorkflowOperations.Execute(_space.Storage.Collaboration, pending, command.Kind, command.Body, submit: true);
            Assert.True(result.Accepted, result.Error);
        }
        Reopen();

        var check = await _space.RecoverAsync(pending);
        if (committed)
            Assert.True(check.Accepted, check.Error);
        else
        {
            Assert.Null(check.Accepted);
            Assert.Empty(_space.Storage.Collaboration.Overview(_product)["items"]!.AsArray());
            var retry = await _space.RecoverAsync(pending, retry: true);
            Assert.True(retry.Accepted, retry.Error);
        }
        var saved = Assert.Single(_space.Storage.Collaboration.Overview(_product)["items"]!.AsArray());
        Assert.Equal(_card.ToString(), (string?)Assert.Single(saved!["pbis"]!.AsArray())!["item_id"]);
        Assert.Single(saved["history"]!.AsArray());
        Assert.Empty(await _space.PendingAsync());
    }

    private void RunSql(string sql)
    {
        using var connection = new SqliteConnection(new SqliteConnectionStringBuilder { DataSource = _space.DatabasePath }.ToString());
        connection.Open();
        using var command = connection.CreateCommand();
        command.CommandText = sql;
        command.ExecuteNonQuery();
    }

    [Fact]
    public async Task DeploymentNeedsIndependentReadBackAndDoesNotConfirmAnotherEnvironment()
    {
        await GivenProductWithNativeCard();
        var scope = new[] { new SelectOutcome(_card, "週日排班", true, "full") };
        await WhenAccepted(FeatureCommand.Delivery(0, new SetEnvironment("qa", "QA", "", false)));
        await WhenAccepted(FeatureCommand.Delivery(1, new SetEnvironment("prod", "正式", "", false)));
        await WhenAccepted(FeatureCommand.Delivery(2, new DraftHandoff("h1", "v1.0", "門診", scope)));
        await WhenAccepted(FeatureCommand.Delivery(3, new RecordHandoff("h1", "v1.0", "門診", "交付紀錄", "回條", At)));

        await WhenSubmittingTwiceWithRestart(FeatureCommand.Delivery(4, new RecordAttempt(
            "a1", "qa", "v1.0", "deploy", null, "succeeded", "發布紀錄", At, scope, "h1")), Guid.NewGuid());
        var pending = _space.Storage.Delivery.GetItem(_product, _card, null, "qa");
        Assert.True(pending.Delivered);
        Assert.True(pending.AwaitingObservation);
        Assert.False(pending.Deployed);

        await WhenAccepted(FeatureCommand.Delivery(5, new ObserveEnvironment("o1", "qa", "v1.0", "版本查詢", At)));
        Assert.True(_space.Storage.Delivery.GetItem(_product, _card, null, "qa").Deployed);
        Assert.False(_space.Storage.Delivery.GetItem(_product, _card, null, "prod").Deployed);
        Assert.Single(_space.Storage.Delivery.Get(_product).Attempts);
        Assert.Equal(1, (await _space.ReadAsync(_product)).Backlog.Revision);
        Assert.Empty(await _space.PendingAsync());
    }

    [Fact]
    public async Task ManualNotesWithMatchingWorkflowIdHaveIndependentRevisionAndTrustedSource()
    {
        await GivenProductWithNativeCard();
        await WhenAccepted(WorkflowOperations.Links(Flow, 0, [], "排班", "排班核對"));
        var scope = new RecordScope(_product, true, "personal");
        var create = FeatureCommand.Record(Flow, 0, "create_workflow", new()
        {
            ["title"] = "交接紀錄", ["goal"] = "補完週日排班", ["authorized_scope"] = "門診",
            ["workflow_kind"] = "manual", ["owner_skill"] = "值班", ["next_step"] = "核對", ["next_owner"] = "值班"
        }, "新增紀錄");
        await WhenSubmittingTwiceWithRestart(create, Guid.NewGuid());

        await WhenAccepted(FeatureCommand.Record(Flow, 1, "log", new() { ["text"] = "資料已就緒" }, "日誌"));
        var rejected = await FeatureCommand.Record(Flow, 1, "log", new() { ["text"] = "舊內容" }, "日誌")
            .SubmitAsync(_space, _product);
        Assert.False(rejected.Accepted);
        Assert.Equal("revision_conflict", rejected.Error);
        var record = _space.Storage.Records.Get(scope, Flow)!;
        Assert.Equal("資料已就緒", (string?)Assert.Single(record["logs"]!.AsArray())!["text"]);
        Assert.All(_space.Storage.Records.Events(scope, 0), e => Assert.Equal("local desktop owner", (string?)e!["identity_source"]));
        Assert.Equal(1, (int)_space.Storage.Collaboration.Overview(_product)["items"]![0]!["revision"]!);
        Assert.Empty(await _space.PendingAsync());
    }

    private async Task GivenProductWithNativeCard()
    {
        Assert.True((await _space.ChangeProductAsync(new(_product, Guid.NewGuid(), 0, "預約服務", RegistrationAction.Create))).Accepted);
        Assert.True((await _space.ExecuteAsync(_product, Guid.NewGuid(), 0,
            new CreateBacklogItem(_card, "Bug", "週日排班", ExpectedBehavior: "正常排班", ActualBehavior: "重複排班"))).Accepted);
    }

    private Task GivenObservation(string version, string title) => WhenAccepted(
        FeatureCommand.Observation(_space.Storage.Catalog.Read(_product),
            new ObservedPbi("clinic", "sunday", 7, title, version, At, "open", null)));

    private async Task WhenAccepted(FeatureCommand command)
    {
        var result = await command.SubmitAsync(_space, _product);
        Assert.True(result.Accepted, $"{command.Kind} {result.Error}");
    }

    private async Task WhenSubmittingTwiceWithRestart(FeatureCommand command, Guid operation)
    {
        Task<RecoveryResult> Submit() => _space.ExecuteExtraAsync(_product, operation, command.Kind, command.Description, command.Body);
        var first = await Submit();
        Assert.True(first.Accepted, first.Error);
        Reopen();
        var replay = await Submit();
        Assert.True(replay.Accepted, replay.Error);
        Assert.Equal(first.Revision, replay.Revision);
    }

    private void Reopen()
    {
        _space.Dispose();
        _space = DesktopWorkspace.Open(_directory);
    }
}
