using System.Text.Json.Nodes;

namespace WorkflowCollaboration.Tests;

public sealed partial class SqliteCollaborationTests
{
    [Fact]
    public void PendingDecisionLimitPreservesAReadableTaskAndResolutionFreesCapacity()
    {
        var plan = GivenPlannedTask();
        var blockers = GivenThirtyTwoBlockingDecisions(plan);
        var excess = GivenAnotherBlockingDecision(plan, 33, expected: 34);

        var refusal = WhenSubmitting(excess);
        ThenTaskKeepsItsBlockingDecisions(excess, refusal, blockers);

        WhenReviewerResolvesFirstDecision(plan);
        WhenOpeningAnotherBlockingDecision(plan);
        ThenNewDecisionHasReplacedFirstBlocker(plan);
    }

    [Fact]
    public void RevisionCountsEachPendingBlockerOnceAndWaiverFreesItsSlot()
    {
        var plan = GivenPlannedTask();
        var before = GivenFullTaskAndOneClosureOnlyDecision(plan);

        var failed = WhenReplacingTaskWithBothDecisions(plan);
        ThenRejectedRevisionLeavesTaskUnchanged(plan, failed, before);

        WhenReferencingAnExistingBlocker(plan);
        ThenFirstDecisionOnlyCountsOnce(plan);

        WhenReviewerWaivesFirstDecision(plan);
        WhenRepeatingReplacementAfterWaiver(plan);
        ThenNewDecisionHasReplacedFirstBlocker(plan);
    }

    private JsonObject GivenPlannedTask()
    {
        var create = WorkflowCommand(_project, "W", "create");
        _store.Command(create, _planner);
        var reference = create["workflow_ref"]!;
        var plan = CollaborationExamples.GivenPublishedRequest("C07");
        plan["workflow_ref"] = reference.DeepClone();
        Assert.True((bool)_store.Command(plan, _planner)["accepted"]!);
        return plan;
    }

    private JsonObject ReadTaskContext(JsonObject plan)
    {
        var reference = plan["workflow_ref"]!;
        var read = Query("workflow.context", new JsonObject { ["workflow_ref"] = reference.DeepClone(), ["limit"] = 1 });
        return _store.Query(read, _planner);
    }

    private JsonArray GivenThirtyTwoBlockingDecisions(JsonObject plan)
    {
        for (var number = 1; number <= 32; number++)
        {
            var receipt = _store.Command(GivenAnotherBlockingDecision(plan, number, number + 1), _planner);
            Assert.True((bool)receipt["accepted"]!);
        }
        var before = ReadTaskContext(plan);
        var blockers = before["tasks"]!["items"]![0]!["blocking_decision_ids"]!.AsArray();
        Assert.Equal(32, blockers.Count);
        return blockers;
    }

    private static JsonObject GivenAnotherBlockingDecision(JsonObject plan, int number, int expected)
    {
        var reference = plan["workflow_ref"]!;
        var command = CollaborationExamples.GivenPublishedRequest("C16");
        command["workflow_ref"] = reference.DeepClone();
        command["operation_id"] = $"open-{number}-{expected}";
        command["payload"]!["decision_id"] = "Q" + number;
        command["expected_revision"] = expected;
        return command;
    }

    private void ThenTaskKeepsItsBlockingDecisions(JsonObject excess, JsonObject refusal, JsonArray blockers)
    {
        Assert.False((bool)refusal["accepted"]!);
        Assert.Equal("limit_exceeded", (string?)refusal["failure"]!["error"]);
        Assert.True(JsonNode.DeepEquals(refusal, _store.Command(excess, _planner)));
        var retained = ReadTaskContext(excess);
        Assert.Equal(34L, (long)retained["revision"]!);
        Assert.Equal(32, (int)retained["decisions"]!["total"]!);
        Assert.True(JsonNode.DeepEquals(blockers, retained["tasks"]!["items"]![0]!["blocking_decision_ids"]));
    }

    private void WhenReviewerResolvesFirstDecision(JsonObject plan)
    {
        var reference = plan["workflow_ref"]!;
        var resolve = CollaborationExamples.GivenPublishedRequest("C17");
        resolve["workflow_ref"] = reference.DeepClone();
        resolve["expected_revision"] = 34;
        var decider = _planner with
        {
            Actor = new JsonObject
            { ["subject_id"] = "reviewer", ["kind"] = "human", ["binding_id"] = "interactive" }
        };
        Assert.True((bool)_store.Command(resolve, decider)["accepted"]!);
    }

    private void WhenOpeningAnotherBlockingDecision(JsonObject plan)
    {
        Assert.True((bool)_store.Command(GivenAnotherBlockingDecision(plan, 33, 35), _planner)["accepted"]!);
    }

    private void ThenNewDecisionHasReplacedFirstBlocker(JsonObject plan)
    {
        var after = ReadTaskContext(plan);
        Assert.Equal(33, (int)after["decisions"]!["total"]!);
        var current = after["tasks"]!["items"]![0]!["blocking_decision_ids"]!.AsArray();
        Assert.Equal(32, current.Count);
        Assert.DoesNotContain(current, id => (string?)id == "Q1");
        Assert.Contains(current, id => (string?)id == "Q33");
    }

    private JsonObject GivenFullTaskAndOneClosureOnlyDecision(JsonObject plan)
    {
        var reference = plan["workflow_ref"]!;
        // Q1..Q32 point at T1. Q33 initially affects workflow closure only.
        for (var number = 1; number <= 33; number++)
        {
            var open = CollaborationExamples.GivenPublishedRequest("C16");
            open["workflow_ref"] = reference.DeepClone();
            open["operation_id"] = "open-" + number;
            open["expected_revision"] = number + 1;
            open["payload"]!["decision_id"] = "Q" + number;
            open["payload"]!["basis"] = new JsonArray();
            if (number == 33)
                open["payload"]!["blocks"] = new JsonObject { ["task_ids"] = new JsonArray(), ["workflow_closure"] = true };
            Assert.True((bool)_store.Command(open, _planner)["accepted"]!);
        }
        var before = ReadTaskContext(plan);
        Assert.Equal(35L, (long)before["revision"]!);
        return before;
    }

    private JsonObject WhenReplacingTaskWithBothDecisions(JsonObject plan) =>
        _store.Command(ReplaceTask(plan, "too-many", 35, 1, new JsonArray("Q1", "Q33")), _planner);

    private void ThenRejectedRevisionLeavesTaskUnchanged(JsonObject plan, JsonObject failed, JsonObject before)
    {
        Assert.Equal("limit_exceeded", (string?)failed["failure"]!["error"]);
        Assert.True(JsonNode.DeepEquals(before, ReadTaskContext(plan)));
    }

    private void WhenReferencingAnExistingBlocker(JsonObject plan)
    {
        Assert.True((bool)_store.Command(ReplaceTask(plan, "same-blocker", 35, 1, new JsonArray("Q1")), _planner)["accepted"]!);
    }

    private void ThenFirstDecisionOnlyCountsOnce(JsonObject plan)
    {
        var both = ReadTaskContext(plan)["tasks"]!["items"]![0]!["blocking_decision_ids"]!.AsArray();
        Assert.Equal(32, both.Count);
        Assert.Single(both, id => (string?)id == "Q1");
        Assert.DoesNotContain(both, id => (string?)id == "Q33");
    }

    private void WhenReviewerWaivesFirstDecision(JsonObject plan)
    {
        var reference = plan["workflow_ref"]!;
        var waive = CollaborationExamples.GivenPublishedRequest("C17");
        waive["workflow_ref"] = reference.DeepClone();
        waive["expected_revision"] = 36;
        waive["payload"]!["basis"] = new JsonArray();
        waive["payload"]!["outcome"] = "waived";
        waive["payload"]!["value"] = null;
        var human = _planner with
        {
            Actor = new JsonObject
            { ["subject_id"] = "reviewer", ["kind"] = "human", ["binding_id"] = "interactive" }
        };
        Assert.True((bool)_store.Command(waive, human)["accepted"]!);
    }

    private void WhenRepeatingReplacementAfterWaiver(JsonObject plan)
    {
        Assert.True((bool)_store.Command(ReplaceTask(plan, "after-waiver", 37, 2, new JsonArray("Q1", "Q33")), _planner)["accepted"]!);
    }

    private static JsonObject ReplaceTask(JsonObject plan, string operationId, int expectedRevision, int planRevision, JsonArray decisions)
    {
        var command = plan.DeepClone().AsObject();
        command["operation_id"] = operationId;
        command["expected_revision"] = expectedRevision;
        command["payload"]!["plan"]!["expected_document_revision"] = planRevision;
        var change = command["payload"]!["task_changes"]![0]!;
        change["kind"] = "replace";
        change["expected_definition_revision"] = planRevision;
        change["definition"]!["plan_basis"]!["revision"] = planRevision + 1;
        change["definition"]!["decision_ids"] = decisions;
        return command;
    }
}
