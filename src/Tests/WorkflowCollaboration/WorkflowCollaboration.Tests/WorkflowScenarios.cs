using System.Text.Json.Nodes;
using WorkflowCollaboration.Domains;

namespace WorkflowCollaboration.Tests;

public sealed class WorkflowScenarios
{
    private readonly JsonObject _actor = new() { ["subject_id"] = "A", ["kind"] = "agent", ["binding_id"] = "grant-A" };
    private readonly HashSet<string> _rights = ["read", "plan", "execute", "manage", "decide", "change_scope"];
    private JsonObject? _state;
    private JsonObject Workflow => _state ?? throw new InvalidOperationException("Expected a workflow.");
    private JsonObject FirstTask => Workflow["tasks"]!["T1"]!.AsObject();
    private JsonNode? Assignment => FirstTask["assignment"]?["ref"]?.DeepClone();

    [Fact]
    public void CreationPreservesBothObservedAndUnresolvedExternalReferences()
    {
        var references = GivenOneObservedAndOneUnresolvedReference();

        WhenCreatingWithExternalReferences(references);

        ThenBothReferencesKeepTheirOriginalMeaning(references);
    }

    [Fact]
    public void FirstPlanBindsOnlyPendingDraftTasksAndKeepsCancelledWorkUnchanged()
    {
        var draft = GivenPendingAndCancelledTasksWithoutAPlan();

        var earlyStart = WhenStartingWithoutAPlan();
        ThenTaskHasNoBasisAndCannotStart();
        ThenRejected(earlyStart, "no_ready_task");

        var undeclaredBinding = WhenBindingWithoutDeclaringImpact();
        ThenRejected(undeclaredBinding, "undeclared_execution_change");
        ThenWorkflowIsUnchanged(draft);

        WhenFirstPlanBindsTheDraft();
        ThenOnlyThePendingTaskGainsAPlan(draft);

        WhenStartingWorkflow();
        var staleClaim = WhenClaimingOriginalDefinition();
        ThenRejected(staleClaim, "definition_conflict");

        WhenClaimingRevisedDefinition(2);
        ThenAssignmentUsesCurrentPlan();
    }

    [Fact]
    public void TaskOnlyAdditionMustUseCurrentPlanAndCannotChangeThePlanOrOtherTasks()
    {
        GivenClaimedTask();
        var before = GivenCurrentWorkflowSnapshot();

        var missingBasis = WhenAddingTaskWithoutBasis();
        ThenRejected(missingBasis, "invalid_plan_basis");

        var emptyChange = WhenSubmittingAnEmptyTaskChange();
        ThenRejected(emptyChange, "invalid_task_changes");
        ThenWorkflowIsUnchanged(before);

        var existingTask = WhenNewRequirementAlsoIncludesTheClaimedTask();
        ThenRejected(existingTask, "invalid_requirements");
        ThenWorkflowIsUnchanged(before);

        var existingPlan = WhenNewRequirementAlsoIncludesTheExistingPlan();
        ThenRejected(existingPlan, "invalid_requirements");
        ThenWorkflowIsUnchanged(before);

        WhenAddingTaskToCurrentPlan();
        ThenOnlyTheSecondTaskIsNew(before);
    }

    [Fact]
    public void PlanClaimAndCompletionRecordSpecificEvidenceWithoutAdvancingOtherFacts()
    {
        GivenDraftWorkflow();

        var earlyStart = WhenStartingWithoutAPlan();
        ThenWorkflowStatusIs("draft");
        ThenStartIsRefused(earlyStart);

        WhenPublishingPlan();
        ThenPublishedPlanMatchesContract();

        var assignment = WhenStartingAndClaimingFirstTask();
        WhenReportingProgress(assignment);
        ThenTaskStatusIs("in_progress");

        WhenRecordingDocumentCheckpointAndHandoff();
        ThenAssignmentIsUnchanged(assignment);

        WhenCompletingTaskDuringPause(assignment);
        ThenTaskStatusIs("completed");
        ThenNobodyHoldsTheTask();
        ThenWorkflowStatusIs("paused");

        WhenResumingAndCompletingWorkflow();
        ThenWorkflowStatusIs("completed");
        ThenDocumentAndCheckpointArePreserved();
        var lateClaim = WhenClaimingOriginalDefinition();
        ThenRejected(lateClaim, "terminal_workflow");
    }

    [Fact]
    public void PlanningManagementAndExecutionRequireSeparateGrants()
    {
        var planner = GivenOnlyGrant("plan");
        var manager = GivenOnlyGrant("manage");
        var executor = GivenOnlyGrant("execute");

        var unauthorizedCreation = WhenTryingToCreateWorkflow(manager);
        ThenRejected(unauthorizedCreation, "forbidden");
        ThenNoWorkflowExists();

        WhenCreatingAndPlanning(planner);
        var unauthorizedStart = WhenTryingToStart(planner);
        ThenRejected(unauthorizedStart, "forbidden");
        ThenWorkflowStatusIs("draft");

        WhenStartingWorkflow(manager);
        var unauthorizedClaim = WhenClaimingOriginalDefinition(manager);
        ThenRejected(unauthorizedClaim, "forbidden");
        ThenNobodyHoldsTheTask();

        WhenClaimingTask(executor);
        ThenTaskIsAssigned();
    }

    [Theory]
    [InlineData("C11", "pending")]
    [InlineData("C12", "blocked")]
    public void ManagerMayEndAnothersAssignmentButAReadOnlyHolderCannot(string command, string expectedStatus)
    {
        var original = GivenClaimedTask();

        var refusal = WhenReadOnlyHolderTriesToEndAssignment(command, original);
        ThenRejected(refusal, "forbidden");
        ThenAssignmentIsUnchanged(original);

        WhenAnotherManagerEndsAssignment(command, original);
        ThenNobodyHoldsTheTask();
        ThenTaskStatusIs(expectedStatus);
    }

    [Fact]
    public void HandingOffAndBlockingInvalidateThePreviousAssignmentGeneration()
    {
        var first = GivenClaimedTask();

        var wrongActor = WhenAnotherActorReportsProgress(first);
        ThenRejected(wrongActor, "assignment_actor_mismatch");

        WhenReleasingTask(first);
        ThenTaskStatusIs("pending");

        WhenClaimingTask();
        ThenAssignmentGenerationIs(2);

        var expiredProgress = WhenReportingExpiredProgress(first);
        ThenRejected(expiredProgress, "assignment_expired");

        WhenBlockingTask();
        ThenTaskStatusIs("blocked");

        WhenRemovingBlock();
        ThenTaskStatusIs("pending");
        ThenNobodyHoldsTheTask();

        WhenCancellingTask();
        ThenTaskStatusIs("cancelled");

        var completion = WhenAttemptingCompletion();
        ThenRejected(completion, "incomplete_tasks");

        WhenCancellingWorkflow();
        ThenWorkflowStatusIs("cancelled");
    }

    [Fact]
    public void OnlyTheRequiredDeciderCanRemoveAPendingBlock()
    {
        GivenTaskWaitingForHumanDecision();
        var human = GivenRequiredDecider();

        var prematureClaim = WhenClaimingOriginalDefinition();
        ThenRejected(prematureClaim, "task_not_ready");

        var agentDecision = WhenAgentTriesToDecide();
        ThenRejected(agentDecision, "decision_actor_mismatch");
        ThenDecisionStatusIs("pending");

        var unauthorizedDecision = WhenHumanHasOnlyPlanningRights(human);
        ThenRejected(unauthorizedDecision, "forbidden");
        ThenDecisionStatusIs("pending");

        WhenAuthorizedHumanDecides(human);
        ThenDecisionStatusIs("decided");

        WhenClaimingTask();
        ThenTaskStatusIs("in_progress");
    }

    [Fact]
    public void AnIssuerCannotRecycleAHistoricalAssignmentAfterRelease()
    {
        var claim = GivenReleasedAssignment("assigned-1");

        var error = WhenReusingAssignmentId(claim, "assigned-1");

        ThenRejected(error, "duplicate_generated_id", category: "unavailable");
        ThenNobodyHoldsTheTask();
    }

    [Fact]
    public void CycleInAReplacementPlanPreservesTheOriginalPlanAndBothDefinitions()
    {
        GivenDraftWorkflow();
        var before = GivenStoredWorkflow();

        var error = WhenTwoTasksDependOnEachOther();

        ThenRejected(error, "dependency_cycle");
        ThenStoredWorkflowIsUnchanged(before);
    }

    private JsonNode GivenCurrentWorkflowSnapshot() => Workflow.DeepClone();

    private string GivenStoredWorkflow() => Workflow.ToJsonString();

    private void GivenDraftWorkflow() => Send("C01");

    private static JsonArray GivenOneObservedAndOneUnresolvedReference() => JsonNode.Parse("""
        [
          { "original": "PBI416 週日排班", "provider": "clinic", "scope": "appointments", "work_id": "416",
            "url": "https://example.invalid/416", "observed_at": "2026-12-01T00:00:00.000Z",
            "source_version": "v1", "availability": "available" },
          { "original": "PBI417 待確認", "provider": "clinic", "scope": null, "work_id": "417",
            "url": null, "observed_at": null, "source_version": null, "availability": "unresolved" }
        ]
        """)!.AsArray();

    private void WhenCreatingWithExternalReferences(JsonArray references) =>
        Send("C01", payload => payload["external_work_refs"] = references.DeepClone());

    private void ThenBothReferencesKeepTheirOriginalMeaning(JsonArray references)
    {
        ThenWorkflowStatusIs("draft");
        Assert.True(JsonNode.DeepEquals(references, Workflow["external_work_refs"]));
    }

    private JsonNode GivenPendingAndCancelledTasksWithoutAPlan()
    {
        GivenDraftWorkflow();
        Send("C07", payload =>
        {
            payload["plan"] = null;
            var changes = payload["task_changes"]!.AsArray();
            changes[0]!["definition"]!["plan_basis"] = null;
            var obsolete = changes[0]!.DeepClone();
            obsolete["definition"]!["id"] = "T0";
            obsolete["definition"]!["title"] = "已撤回的分析";
            changes.Add(obsolete);
        });
        Send("C15", payload => payload["task_id"] = "T0");
        return GivenCurrentWorkflowSnapshot();
    }

    private void GivenStartedWorkflow()
    {
        GivenDraftWorkflow();
        Send("C07");
        Send("C02");
    }

    private JsonNode GivenClaimedTask()
    {
        GivenStartedWorkflow();
        Send("C09");
        return Assignment!;
    }

    private static void KeepFirstTask(JsonObject payload)
    {
        payload["task_changes"] = new JsonArray();
        payload["unaffected_task_ids"] = new JsonArray("T1");
    }

    private static void AddSecondTask(JsonObject payload)
    {
        payload["plan"] = null;
        payload["task_changes"]![0]!["definition"]!["id"] = "T2";
        payload["unaffected_task_ids"] = new JsonArray("T1");
        payload["completion_requirements"]!.AsArray().Add(new JsonObject
        {
            ["id"] = "REQ-2", ["description"] = "補充分析",
            ["task_ids"] = new JsonArray("T2"), ["document_refs"] = new JsonArray()
        });
    }

    private Exception? WhenBindingWithoutDeclaringImpact() => Record.Exception(() =>
        Send("C07", payload => { KeepFirstTask(payload); payload["execution_impact"] = "none"; }));

    private void WhenFirstPlanBindsTheDraft() => Send("C07", KeepFirstTask);
    private void WhenClaimingRevisedDefinition(int revision) => Send("C09", p => p["expected_definition_revision"] = revision);

    private Exception? WhenAddingTaskWithoutBasis() => Record.Exception(() => Send("C07", payload =>
    {
        AddSecondTask(payload);
        payload["task_changes"]![0]!["definition"]!["plan_basis"] = null;
    }));

    private Exception? WhenSubmittingAnEmptyTaskChange() => Record.Exception(() => Send("C07", payload =>
    {
        AddSecondTask(payload);
        payload["task_changes"] = new JsonArray();
    }));

    private Exception? WhenNewRequirementAlsoIncludesTheClaimedTask() => Record.Exception(() => Send("C07", payload =>
    {
        AddSecondTask(payload);
        payload["completion_requirements"]![1]!["task_ids"]!.AsArray().Add("T1");
    }));

    private Exception? WhenNewRequirementAlsoIncludesTheExistingPlan() => Record.Exception(() => Send("C07", payload =>
    {
        AddSecondTask(payload);
        payload["completion_requirements"]![1]!["document_refs"]!.AsArray().Add(Workflow["plan"]!.DeepClone());
    }));

    private void WhenAddingTaskToCurrentPlan() => Send("C07", AddSecondTask);

    private Exception? WhenTwoTasksDependOnEachOther() => Record.Exception(() => Send("C07", plan =>
    {
        var changes = plan["task_changes"]!.AsArray();
        var other = changes[0]!.DeepClone();
        other["definition"]!["id"] = "T2";
        other["definition"]!["dependencies"] = new JsonArray("T1");
        changes[0]!["definition"]!["dependencies"] = new JsonArray("T2");
        changes.Add(other);
    }));

    private static HashSet<string> GivenOnlyGrant(string grant) => ["read", grant];
    private Exception? WhenTryingToCreateWorkflow(HashSet<string> rights) => Record.Exception(() => Send("C01", rights: rights));

    private void WhenCreatingAndPlanning(HashSet<string> rights)
    {
        Send("C01", rights: rights);
        Send("C07", rights: rights);
    }

    private void WhenPublishingPlan() => Send("C07");
    private void WhenStartingWorkflow(HashSet<string>? rights = null) => Send("C02", rights: rights);
    private Exception? WhenStartingWithoutAPlan() => Record.Exception(() => WhenStartingWorkflow());
    private Exception? WhenTryingToStart(HashSet<string> rights) => Record.Exception(() => WhenStartingWorkflow(rights));
    private void WhenClaimingTask(HashSet<string>? rights = null) => Send("C09", rights: rights);
    private Exception? WhenClaimingOriginalDefinition(HashSet<string>? rights = null) => Record.Exception(() => WhenClaimingTask(rights));

    private JsonNode WhenStartingAndClaimingFirstTask()
    {
        WhenStartingWorkflow();
        WhenClaimingTask();
        return Assignment!;
    }

    private void WhenReportingProgress(JsonNode assignment) => Send("C10", p => p["assignment"] = assignment.DeepClone());

    private void WhenRecordingDocumentCheckpointAndHandoff()
    {
        Send("C08");
        Send("C19");
        Send("C18");
    }

    private void WhenCompletingTaskDuringPause(JsonNode assignment)
    {
        Send("C03");
        Send("C14", p => p["assignment"] = assignment.DeepClone());
    }

    private void WhenResumingAndCompletingWorkflow()
    {
        Send("C04");
        Send("C06");
    }

    private Exception? WhenReadOnlyHolderTriesToEndAssignment(string command, JsonNode original) =>
        Record.Exception(() => Send(command, p => p["assignment"] = original.DeepClone(), rights: ["read"]));

    private void WhenAnotherManagerEndsAssignment(string command, JsonNode original)
    {
        var manager = new JsonObject { ["subject_id"] = "B", ["kind"] = "human", ["binding_id"] = "grant-B" };
        Send(command, p => p["assignment"] = original.DeepClone(), manager, ["read", "manage"]);
    }

    private Exception? WhenAnotherActorReportsProgress(JsonNode first)
    {
        var other = _actor.DeepClone().AsObject();
        other["subject_id"] = "B";
        return Record.Exception(() => Send("C10", p => p["assignment"] = first.DeepClone(), other));
    }

    private void WhenReleasingTask(JsonNode original) => Send("C11", p => p["assignment"] = original.DeepClone());
    private Exception? WhenReportingExpiredProgress(JsonNode first) => Record.Exception(() => WhenReportingProgress(first));
    private void WhenBlockingTask() => Send("C12", p => p["assignment"] = Assignment);
    private void WhenRemovingBlock() => Send("C13");
    private void WhenCancellingTask() => Send("C15");
    private Exception? WhenAttemptingCompletion() => Record.Exception(() => Send("C06"));
    private void WhenCancellingWorkflow() => Send("C05");

    private void GivenTaskWaitingForHumanDecision()
    {
        GivenStartedWorkflow();
        Send("C16");
    }

    private static JsonObject GivenRequiredDecider() =>
        new() { ["subject_id"] = "H", ["kind"] = "human", ["binding_id"] = "interactive-H" };

    private Exception? WhenAgentTriesToDecide() => Record.Exception(() => Send("C17"));

    private Exception? WhenHumanHasOnlyPlanningRights(JsonObject human) =>
        Record.Exception(() => Send("C17", actor: human, rights: ["read", "plan"]));

    private void WhenAuthorizedHumanDecides(JsonObject human) => Send("C17", actor: human, rights: ["read", "decide"]);

    private JsonObject GivenReleasedAssignment(string assignmentId)
    {
        GivenStartedWorkflow();
        var claim = CollaborationExamples.GivenPublishedRequest("C09");
        claim["expected_revision"] = Workflow["revision"]!.DeepClone();
        _state = CollaborationWorkflow.Apply(_state, claim, _actor, _rights, "2026-12-12T00:00:00.000Z", _ => assignmentId).State;
        Send("C11", p => p["assignment"] = Assignment);
        return claim;
    }

    private Exception? WhenReusingAssignmentId(JsonObject claim, string assignmentId)
    {
        claim["expected_revision"] = Workflow["revision"]!.DeepClone();
        return Record.Exception(() =>
            CollaborationWorkflow.Apply(_state, claim, _actor, _rights, "2026-12-12T00:01:00.000Z", _ => assignmentId));
    }

    private void ThenTaskHasNoBasisAndCannotStart()
    {
        ThenPlanIsStillMissing();
        Assert.Null(FirstTask["definition"]!["plan_basis"]);
        Assert.Empty(Workflow["facts"]!["documents"]!.AsArray());
        Assert.False(CollaborationWorkflow.Ready(Workflow, FirstTask));
    }

    private void ThenPlanIsStillMissing() => Assert.Null(Workflow["plan"]);

    private void ThenOnlyThePendingTaskGainsAPlan(JsonNode draft)
    {
        ThenPublishedPlanMatchesContract();
        Assert.True(CollaborationWorkflow.Ready(Workflow, FirstTask));
        Assert.Equal(2L, (long)FirstTask["definition_revision"]!);
        var expected = draft["tasks"]!["T1"]!["definition"]!.DeepClone();
        expected["plan_basis"] = Workflow["plan"]!.DeepClone();
        Assert.True(JsonNode.DeepEquals(expected, FirstTask["definition"]));
        var cancelled = Workflow["tasks"]!["T0"]!;
        Assert.Equal("cancelled", (string?)cancelled["status"]);
        Assert.True(JsonNode.DeepEquals(draft["tasks"]!["T0"], cancelled));
        var history = Workflow["facts"]!["task_definitions"]!.AsArray();
        Assert.Equal(3, history.Count);
        var originalHistory = draft["facts"]!["task_definitions"]!;
        Assert.True(JsonNode.DeepEquals(originalHistory[0], history[0]));
        Assert.True(JsonNode.DeepEquals(originalHistory[1], history[1]));
        Assert.True(JsonNode.DeepEquals(expected, history[2]!["definition"]));
    }

    private void ThenAssignmentUsesCurrentPlan() =>
        Assert.True(JsonNode.DeepEquals(Workflow["plan"], FirstTask["assignment"]!["plan_basis"]));

    private void ThenOnlyTheSecondTaskIsNew(JsonNode before)
    {
        Assert.True(JsonNode.DeepEquals(before["plan"], Workflow["plan"]));
        Assert.True(JsonNode.DeepEquals(before["facts"]!["documents"], Workflow["facts"]!["documents"]));
        Assert.True(JsonNode.DeepEquals(before["tasks"]!["T1"], FirstTask));
        Assert.True(JsonNode.DeepEquals(before["plan"], Workflow["tasks"]!["T2"]!["definition"]!["plan_basis"]));
        var requirements = Workflow["completion_requirements"]!.AsArray();
        Assert.Equal(2, requirements.Count);
        Assert.True(JsonNode.DeepEquals(before["completion_requirements"]![0], requirements[0]));
        Assert.True(JsonNode.DeepEquals(new JsonArray("T2"), requirements[1]!["task_ids"]));
    }

    private static void ThenStartIsRefused(Exception? error) => Assert.IsType<CollaborationFault>(error);

    private static void ThenRejected(Exception? error, string code, string? category = null)
    {
        var fault = Assert.IsType<CollaborationFault>(error);
        Assert.Equal(code, fault.Code);
        if (category is not null) Assert.Equal(category, fault.Category);
    }

    private void ThenWorkflowIsUnchanged(JsonNode before) => Assert.True(JsonNode.DeepEquals(before, Workflow));
    private void ThenStoredWorkflowIsUnchanged(string before) => Assert.Equal(before, Workflow.ToJsonString());
    private void ThenNoWorkflowExists() => Assert.Null(_state);
    private void ThenNobodyHoldsTheTask() => Assert.Null(Assignment);
    private void ThenTaskIsAssigned() => Assert.NotNull(Assignment);
    private void ThenTaskStatusIs(string status) => Assert.Equal(status, (string?)FirstTask["status"]);
    private void ThenWorkflowStatusIs(string status) => Assert.Equal(status, (string?)Workflow["status"]);
    private void ThenDecisionStatusIs(string status) => Assert.Equal(status, (string?)Workflow["decisions"]!["Q1"]!["status"]);
    private void ThenAssignmentGenerationIs(long generation) => Assert.Equal(generation, (long)Assignment!["generation"]!);
    private void ThenAssignmentIsUnchanged(JsonNode assignment) => Assert.True(JsonNode.DeepEquals(assignment, Assignment));

    private void ThenPublishedPlanMatchesContract() =>
        Assert.Equal("sha256:ddba9bf9f8afcbc5a8271ff38d21fe3ec34114e00bfd1f249bb6f99d902deee2", (string?)Workflow["plan"]!["content_hash"]);

    private void ThenDocumentAndCheckpointArePreserved()
    {
        Assert.Equal("分析結果\n", (string?)Workflow["facts"]!["documents"]![1]!["content"]);
        Assert.Equal("接手任務", (string?)Workflow["facts"]!["checkpoints"]![0]!["next_step"]);
    }

    private void Send(string example, Action<JsonObject>? configure = null, JsonObject? actor = null,
        HashSet<string>? rights = null)
    {
        var command = CollaborationExamples.GivenPublishedRequest(example);
        command["expected_revision"] = _state?["revision"]?.DeepClone() ?? JsonValue.Create(0L);
        configure?.Invoke(command["payload"]!.AsObject());
        _state = CollaborationWorkflow.Apply(_state, command, actor ?? _actor, rights ?? _rights, "2026-12-12T00:00:00.000Z").State;
    }
}
