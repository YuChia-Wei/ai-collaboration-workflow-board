using System.Text.Json.Nodes;
using WorkflowCollaboration.Domains;

namespace WorkflowCollaboration.Tests;

public sealed partial class SqliteCollaborationTests
{
    [Fact]
    public void PlanningOverviewExposesOnlyTheLatestDocumentReferenceAndPurpose()
    {
        GivenWorkflowWithTwoDocumentRevisions();

        var summary = WhenReadingPlanningOverview();

        ThenOnlyTheLatestReferenceAndPurposeAreExposed(summary);
        ThenThatReferenceReadsTheCurrentDocument(summary);
    }

    [Fact]
    public void PagedDiscoveryAndPointReadsKeepTheOriginalProductAndSnapshot()
    {
        var workflow = GivenTwoWorkflowsInTheProduct();
        var search = GivenSearchForOneMatchPerPage();

        var first = WhenReadingPage(search);
        ThenFirstPageContainsA(first);
        ThenContinuationContainsB(search, first);

        WhenPublishingPlan(workflow);
        ThenPageHasExpired(search);
        ThenCurrentTaskAndPlanCanStillBeRead(workflow);
    }

    [Fact]
    public void ContextPageRejectsAnotherWorkflowOrSectionAndExpiresOnTheNextChange()
    {
        var workflow = GivenTwoWorkflowsInTheProduct();
        GivenTwentyFiveTasksAtRevisionTwenty(workflow);

        var next = WhenRequestingFirstTwentyTasks(workflow);
        ThenLastPageContainsTheFiveRemainingTasks(next);
        ThenPageIsBoundToItsOwnerStoreSectionAndWorkflow(next, workflow);

        WhenStartingWorkflowAtRevisionTwenty(workflow);
        ThenPageHasExpired(next);
    }

    [Fact]
    public void ContextPageRejectsASingleHandoffThatCannotFitWithItsEnvelope()
    {
        var workflow = GivenTwoHandoffsWithTheSecondNearTheFactLimit();

        var next = WhenRequestingFirstHandoff(workflow);

        ThenNextHandoffCannotFitOnAPage(next);
    }

    private void GivenWorkflowWithTwoDocumentRevisions()
    {
        var create = WorkflowCommand(_project, "W", "create");
        _store.Command(create, _planner);
        var append = CollaborationExamples.GivenPublishedRequest("C08");
        append["workflow_ref"] = create["workflow_ref"]!.DeepClone();
        Assert.True((bool)_store.Command(append, _planner)["accepted"]!);
        append["operation_id"] = "second";
        append["expected_revision"] = 2;
        append["payload"]!["document"]!["expected_document_revision"] = 1;
        append["payload"]!["document"]!["content"] = "abc";
        Assert.True((bool)_store.Command(append, _planner)["accepted"]!);
    }

    private JsonNode WhenReadingPlanningOverview() => _store.Overview(_project)["items"]![0]!;

    private static void ThenOnlyTheLatestReferenceAndPurposeAreExposed(JsonNode summary)
    {
        var expected = JsonNode.Parse("""
            {"result":{"purpose":"result","ref":{"document_id":"result","revision":2,
              "content_hash":"sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"}}}
            """);
        Assert.True(JsonNode.DeepEquals(expected, summary["document_heads"]));
        Assert.Null(summary["facts"]);
        Assert.Null(summary["documents"]);
    }

    private void ThenThatReferenceReadsTheCurrentDocument(JsonNode summary)
    {
        var read = Query("document.read", new JsonObject
        {
            ["workflow_ref"] = summary["workflow_ref"]!.DeepClone(),
            ["document_ref"] = summary["document_heads"]!["result"]!["ref"]!.DeepClone()
        });
        Assert.Equal("abc", (string?)_store.Query(read, _planner)["content"]);
    }

    private JsonObject GivenTwoWorkflowsInTheProduct()
    {
        var a = WorkflowCommand(_project, "A", "create-a");
        var b = WorkflowCommand(_project, "B", "create-b");
        _store.Command(a, _planner);
        _store.Command(b, _planner);
        return a;
    }

    private JsonObject GivenSearchForOneMatchPerPage()
    {
        var find = Query("workflow.find", ProjectRef(_project));
        var filter = find["payload"]!.AsObject();
        filter["q"] = "assess";
        filter["limit"] = 1;
        filter["cursor"] = null;
        return find;
    }

    private JsonObject WhenReadingPage(JsonObject search) => _store.Query(search, _planner);

    private static void ThenFirstPageContainsA(JsonObject first)
    {
        Assert.True((bool)first["has_more"]!);
        Assert.Equal("A", (string?)first["items"]![0]!["workflow_ref"]!["workflow_id"]);
    }

    private void ThenContinuationContainsB(JsonObject find, JsonObject first)
    {
        var filter = find["payload"]!.AsObject();
        filter["cursor"] = first["cursor"]!.DeepClone();
        Assert.Equal("B", (string?)_store.Query(find, _planner)["items"]![0]!["workflow_ref"]!["workflow_id"]);
    }

    private void WhenPublishingPlan(JsonObject a)
    {
        var plan = CollaborationExamples.GivenPublishedRequest("C07");
        plan["workflow_ref"] = a["workflow_ref"]!.DeepClone();
        plan["expected_revision"] = 1;
        Assert.True((bool)_store.Command(plan, _planner)["accepted"]!);
    }

    private void ThenPageHasExpired(JsonObject next)
    {
        Assert.Equal("snapshot_expired", Assert.Throws<CollaborationFault>(() => _store.Query(next, _planner)).Code);
    }

    private void ThenCurrentTaskAndPlanCanStillBeRead(JsonObject a)
    {
        var context = _store.Query(Query("workflow.context", new JsonObject { ["workflow_ref"] = a["workflow_ref"]!.DeepClone(), ["limit"] = 1 }), _planner);
        Assert.Equal("分析", (string?)context["tasks"]!["items"]![0]!["title"]);
        Assert.True((bool)context["tasks"]!["items"]![0]!["ready"]!);
        Assert.False((bool)context["tasks"]!["items"]![0]!["claimable"]!);
        var doc = Query("document.read", new JsonObject
        {
            ["workflow_ref"] = a["workflow_ref"]!.DeepClone(),
            ["document_ref"] = context["workflow"]!["plan"]!.DeepClone()
        });
        Assert.Equal("# 工作計畫\n", (string?)_store.Query(doc, _planner)["content"]);
        doc["payload"]!["document_ref"]!["content_hash"] = "sha256:" + new string('0', 64);
        Assert.Equal("document_hash_mismatch", Assert.Throws<CollaborationFault>(() => _store.Query(doc, _planner)).Code);
    }

    private void GivenTwentyFiveTasksAtRevisionTwenty(JsonObject a)
    {
        var plan = CollaborationExamples.GivenPublishedRequest("C07");
        plan["workflow_ref"] = a["workflow_ref"]!.DeepClone();
        var tasks = plan["payload"]!["task_changes"]!.AsArray();
        for (var number = 2; number <= 25; number++)
        {
            var additional = tasks[0]!.DeepClone();
            additional["definition"]!["id"] = "T" + number;
            tasks.Add(additional);
        }
        Assert.True((bool)_store.Command(plan, _planner)["accepted"]!);
        // FT-Q04 starts with a valid cursor for 25 tasks at workflow revision 20.
        for (var revision = 2; revision < 20; revision++)
        {
            var checkpoint = CollaborationExamples.GivenPublishedRequest("C19");
            checkpoint["workflow_ref"] = a["workflow_ref"]!.DeepClone();
            checkpoint["operation_id"] = "checkpoint-" + revision;
            checkpoint["expected_revision"] = revision;
            Assert.True((bool)_store.Command(checkpoint, _planner)["accepted"]!);
        }
    }

    private JsonObject WhenRequestingFirstTwentyTasks(JsonObject a)
    {
        var context = Query("workflow.context", new JsonObject { ["workflow_ref"] = a["workflow_ref"]!.DeepClone(), ["limit"] = 20 });
        var snapshot = _store.Query(context, _planner);
        Assert.Equal(20L, (long)snapshot["revision"]!);
        var first = snapshot["tasks"]!;
        Assert.Equal(25, (int)first["total"]!);
        Assert.Equal(20, first["items"]!.AsArray().Count);
        Assert.Equal("T1", (string?)first["items"]![0]!["id"]);
        Assert.True((bool)first["has_more"]!);
        var next = Query("context.page", new JsonObject
        {
            ["workflow_ref"] = a["workflow_ref"]!.DeepClone(),
            ["section"] = "tasks",
            ["cursor"] = first["cursor"]!.DeepClone()
        });
        return next;
    }

    private void ThenLastPageContainsTheFiveRemainingTasks(JsonObject next)
    {
        var page = _store.Query(next, _planner);
        Assert.Equal(20L, (long)page["revision"]!);
        var last = page["page"]!;
        Assert.Equal(new[] { "T21", "T22", "T23", "T24", "T25" },
            last["items"]!.AsArray().Select(task => (string)task!["id"]!));
        Assert.False((bool)last["has_more"]!);
        Assert.Null(last["cursor"]);
    }

    private void ThenPageIsBoundToItsOwnerStoreSectionAndWorkflow(JsonObject next, JsonObject a)
    {
        var b = WorkflowCommand(_project, "B", "create-b");
        var otherOwner = _planner with { Owner = "another-owner" };
        Assert.Equal("forbidden", Assert.Throws<CollaborationFault>(() => _store.Query(next, otherOwner)).Code);
        next["payload"]!["workflow_ref"]!["store_id"] = "another-store";
        Assert.Equal("store_mismatch", Assert.Throws<CollaborationFault>(() => _store.Query(next, _planner)).Code);
        next["payload"]!["workflow_ref"]!["store_id"] = "local";
        next["payload"]!["section"] = "decisions";
        Assert.Equal("invalid_cursor", Assert.Throws<CollaborationFault>(() => _store.Query(next, _planner)).Code);
        next["payload"]!["section"] = "tasks";
        next["payload"]!["workflow_ref"] = b["workflow_ref"]!.DeepClone();
        Assert.Equal("invalid_cursor", Assert.Throws<CollaborationFault>(() => _store.Query(next, _planner)).Code);
        next["payload"]!["workflow_ref"] = a["workflow_ref"]!.DeepClone();
    }

    private void WhenStartingWorkflowAtRevisionTwenty(JsonObject a)
    {
        var start = CollaborationExamples.GivenPublishedRequest("C02");
        start["workflow_ref"] = a["workflow_ref"]!.DeepClone();
        start["expected_revision"] = 20;
        Assert.True((bool)_store.Command(start, _planner)["accepted"]!);
    }

    private JsonObject GivenTwoHandoffsWithTheSecondNearTheFactLimit()
    {
        var create = WorkflowCommand(_project, "W", "create");
        _store.Command(create, _planner);
        var item = CollaborationExamples.GivenPublishedRequest("C18");
        item["workflow_ref"] = create["workflow_ref"]!.DeepClone();
        var handoff = item["payload"]!["handoff"]!;
        handoff["artifact_refs"] = new JsonArray();
        Assert.True((bool)_store.Command(item, _planner)["accepted"]!);

        // 63,402 ASCII bytes plus metadata fits the fact budget, but not the page envelope.
        item["operation_id"] = "large-handoff";
        item["expected_revision"] = 2;
        handoff["completed"] = new string('c', 400);
        handoff["remaining"] = "r";
        handoff["next_step"] = "n";
        for (var i = 0; i < 32; i++) handoff["blockers"]!.AsArray().Add(new string('b', 1000));
        for (var i = 0; i < 31; i++) handoff["limitations"]!.AsArray().Add(new string('l', 1000));
        Assert.True((bool)_store.Command(item, _planner)["accepted"]!);
        return create;
    }

    private JsonObject WhenRequestingFirstHandoff(JsonObject create)
    {
        var read = Query("workflow.context", new JsonObject { ["workflow_ref"] = create["workflow_ref"]!.DeepClone(), ["limit"] = 1 });
        var first = _store.Query(read, _planner)["handoffs"]!;
        Assert.True((bool)first["has_more"]!);
        var next = Query("context.page", new JsonObject
        {
            ["workflow_ref"] = create["workflow_ref"]!.DeepClone(),
            ["section"] = "handoffs",
            ["cursor"] = first["cursor"]!.DeepClone()
        });
        return next;
    }

    private void ThenNextHandoffCannotFitOnAPage(JsonObject next)
    {
        Assert.Equal("limit_exceeded", Assert.Throws<CollaborationFault>(() => _store.Query(next, _planner)).Code);
    }
}
