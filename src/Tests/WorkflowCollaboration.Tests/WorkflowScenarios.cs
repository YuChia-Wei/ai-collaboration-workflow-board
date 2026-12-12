using System.Text.Json.Nodes;
using WorkflowCollaboration.Domains;

namespace WorkflowCollaboration.Tests;

public sealed class WorkflowScenarios
{
    private readonly JsonObject _actor = new() { ["subject_id"] = "A", ["kind"] = "agent", ["binding_id"] = "grant-A" };
    private readonly HashSet<string> _rights = ["read","plan","execute","manage","decide","change_scope"];
    private JsonObject? _state;
    private JsonNode? Task => _state!["tasks"]!["T1"];
    private JsonNode? Assignment => Task?["assignment"]?["ref"]?.DeepClone();

    [Fact]
    public void FirstPlanBindsAnExistingDraftTaskAndKeepsItsUnboundHistory()
    {
        Send("C01");
        Send("C07", p =>
        {
            p["plan"] = null;
            p["task_changes"]![0]!["definition"]!["plan_basis"] = null;
        });
        Assert.Null(_state!["plan"]);
        Assert.Null(Task!["definition"]!["plan_basis"]);
        Assert.Empty(_state["facts"]!["documents"]!.AsArray());
        Assert.False(CollaborationWorkflow.Ready(_state,Task.AsObject()));
        Assert.Equal("no_ready_task",Assert.Throws<CollaborationFault>(() => Send("C02")).Code);
        static void Bind(JsonObject p)
        {
            p["task_changes"] = new JsonArray();
            p["unaffected_task_ids"] = new JsonArray("T1");
        }
        Assert.Equal("undeclared_execution_change",Assert.Throws<CollaborationFault>(() =>
            Send("C07", p => { Bind(p); p["execution_impact"] = "none"; })).Code);
        Assert.Null(_state["plan"]);
        Send("C07", Bind);
        Assert.True(CollaborationWorkflow.Ready(_state,Task.AsObject()));
        Assert.Equal(2L,(long)Task["definition_revision"]!);
        Assert.True(JsonNode.DeepEquals(_state["plan"],Task["definition"]!["plan_basis"]));
        var history = _state["facts"]!["task_definitions"]!.AsArray();
        Assert.Equal(2,history.Count);
        Assert.Null(history[0]!["definition"]!["plan_basis"]);
        Assert.True(JsonNode.DeepEquals(history[1]!["definition"],Task["definition"]));
        Send("C02");
        Assert.Equal("definition_conflict",Assert.Throws<CollaborationFault>(() => Send("C09")).Code);
        Send("C09", p => p["expected_definition_revision"] = 2);
        Assert.True(JsonNode.DeepEquals(_state["plan"],Task["assignment"]!["plan_basis"]));
    }

    [Fact]
    public void TaskOnlyAdditionMustUseCurrentPlanAndCannotChangeThePlanOrOtherTasks()
    {
        Send("C01"); Send("C07"); Send("C02"); Send("C09");
        var before = _state!.DeepClone();
        static void Add(JsonObject p)
        {
            p["plan"] = null;
            p["task_changes"]![0]!["definition"]!["id"] = "T2";
            p["unaffected_task_ids"] = new JsonArray("T1");
        }
        Assert.Equal("invalid_plan_basis",Assert.Throws<CollaborationFault>(() =>
            Send("C07", p => { Add(p); p["task_changes"]![0]!["definition"]!["plan_basis"] = null; })).Code);
        Assert.Equal("invalid_task_changes",Assert.Throws<CollaborationFault>(() =>
            Send("C07", p => { Add(p); p["task_changes"] = new JsonArray(); })).Code);
        Assert.True(JsonNode.DeepEquals(before,_state));
        Send("C07", Add);
        Assert.True(JsonNode.DeepEquals(before["plan"],_state["plan"]));
        Assert.True(JsonNode.DeepEquals(before["facts"]!["documents"],_state["facts"]!["documents"]));
        Assert.True(JsonNode.DeepEquals(before["tasks"]!["T1"],Task));
        Assert.True(JsonNode.DeepEquals(before["plan"],_state["tasks"]!["T2"]!["definition"]!["plan_basis"]));
    }

    [Fact]
    public void PlanClaimAndCompletionRecordSpecificEvidenceWithoutAdvancingOtherFacts()
    {
        Send("C01");
        Assert.Equal("draft",(string?)_state!["status"]);
        Assert.Throws<CollaborationFault>(() => Send("C02"));
        Send("C07");
        Assert.Equal("sha256:ddba9bf9f8afcbc5a8271ff38d21fe3ec34114e00bfd1f249bb6f99d902deee2",(string?)_state["plan"]!["content_hash"]);
        Send("C02");
        Send("C09");
        var assignment = Assignment!;
        Send("C10", p => p["assignment"] = assignment.DeepClone());
        Assert.Equal("in_progress",(string?)Task!["status"]);
        Send("C08");
        Send("C19");
        Send("C18");
        Assert.True(JsonNode.DeepEquals(assignment,Assignment));
        Send("C03");
        Send("C14", p => p["assignment"] = assignment.DeepClone());
        Assert.Equal("completed",(string?)Task["status"]);
        Assert.Null(Assignment);
        Assert.Equal("paused",(string?)_state["status"]);
        Send("C04");
        Send("C06");
        Assert.Equal("completed",(string?)_state["status"]);
        Assert.Equal("分析結果\n",(string?)_state["facts"]!["documents"]![1]!["content"]);
        Assert.Equal("接手任務",(string?)_state["facts"]!["checkpoints"]![0]!["next_step"]);
        Assert.Equal("terminal_workflow",Assert.Throws<CollaborationFault>(() => Send("C09")).Code);
    }

    [Fact]
    public void PlanningManagementAndExecutionRequireSeparateGrants()
    {
        HashSet<string> plan = ["read", "plan"];
        HashSet<string> manage = ["read", "manage"];
        HashSet<string> execute = ["read", "execute"];

        Assert.Equal("forbidden", Assert.Throws<CollaborationFault>(() => Send("C01", rights: manage)).Code);
        Assert.Null(_state);
        Send("C01", rights: plan);
        Send("C07", rights: plan);
        Assert.Equal("forbidden", Assert.Throws<CollaborationFault>(() => Send("C02", rights: plan)).Code);
        Assert.Equal("draft", (string?)_state!["status"]);
        Send("C02", rights: manage);

        Assert.Equal("forbidden", Assert.Throws<CollaborationFault>(() => Send("C09", rights: manage)).Code);
        Assert.Null(Assignment);
        Send("C09", rights: execute);
        Assert.NotNull(Assignment);
    }

    [Theory]
    [InlineData("C11", "pending")]
    [InlineData("C12", "blocked")]
    public void ManagerMayEndAnothersAssignmentButAReadOnlyHolderCannot(string command, string expectedStatus)
    {
        Send("C01"); Send("C07"); Send("C02"); Send("C09");
        var original = Assignment!;
        var manager = new JsonObject { ["subject_id"] = "B", ["kind"] = "human", ["binding_id"] = "grant-B" };
        void SupplyAssignment(JsonObject payload) => payload["assignment"] = original.DeepClone();

        var denied = Assert.Throws<CollaborationFault>(() => Send(command, SupplyAssignment, rights: ["read"]));
        Assert.Equal("forbidden", denied.Code);
        Assert.True(JsonNode.DeepEquals(original, Assignment));

        Send(command, SupplyAssignment, manager, ["read", "manage"]);
        Assert.Null(Assignment);
        Assert.Equal(expectedStatus, (string?)Task!["status"]);
    }

    [Fact]
    public void HandingOffAndBlockingInvalidateThePreviousAssignmentGeneration()
    {
        Send("C01"); Send("C07"); Send("C02"); Send("C09");
        var first = Assignment!;
        var other = _actor.DeepClone().AsObject();
        other["subject_id"] = "B";
        Assert.Equal("assignment_actor_mismatch", Assert.Throws<CollaborationFault>(() =>
            Send("C10", p => p["assignment"] = first.DeepClone(), other)).Code);
        Send("C11", p => p["assignment"] = first.DeepClone());
        Assert.Equal("pending",(string?)Task!["status"]);
        Send("C09");
        Assert.Equal(2L,(long)Assignment!["generation"]!);
        Assert.Equal("assignment_expired", Assert.Throws<CollaborationFault>(() => Send("C10", p => p["assignment"] = first.DeepClone())).Code);
        Send("C12", p => p["assignment"] = Assignment);
        Assert.Equal("blocked",(string?)Task["status"]);
        Send("C13");
        Assert.Equal("pending",(string?)Task["status"]);
        Assert.Null(Assignment);
        Send("C15");
        Assert.Equal("cancelled",(string?)Task["status"]);
        Assert.Equal("incomplete_tasks",Assert.Throws<CollaborationFault>(() => Send("C06")).Code);
        Send("C05");
        Assert.Equal("cancelled",(string?)_state!["status"]);
    }

    [Fact]
    public void OnlyTheRequiredDeciderCanRemoveAPendingBlock()
    {
        Send("C01"); Send("C07"); Send("C02"); Send("C16");
        Assert.Equal("task_not_ready",Assert.Throws<CollaborationFault>(() => Send("C09")).Code);
        Assert.Equal("decision_actor_mismatch",Assert.Throws<CollaborationFault>(() => Send("C17")).Code);
        Assert.Equal("pending",(string?)_state!["decisions"]!["Q1"]!["status"]);
        var human = new JsonObject { ["subject_id"] = "H", ["kind"] = "human", ["binding_id"] = "interactive-H" };
        Assert.Equal("forbidden", Assert.Throws<CollaborationFault>(() =>
            Send("C17", actor: human, rights: ["read", "plan"])).Code);
        Assert.Equal("pending", (string?)_state["decisions"]!["Q1"]!["status"]);
        Send("C17", actor: human, rights: ["read", "decide"]);
        Assert.Equal("decided",(string?)_state["decisions"]!["Q1"]!["status"]);
        Send("C09");
        Assert.Equal("in_progress",(string?)Task!["status"]);
    }

    [Fact]
    public void AnIssuerCannotRecycleAHistoricalAssignmentAfterRelease()
    {
        Send("C01"); Send("C07"); Send("C02");
        var claim = CollaborationWireTests.Example("C09");
        claim["expected_revision"] = _state!["revision"]!.DeepClone();
        _state = CollaborationWorkflow.Apply(_state,claim,_actor,_rights,"2026-12-12T00:00:00.000Z",_=>"assigned-1").State;
        Send("C11", p => p["assignment"] = Assignment);
        claim["expected_revision"] = _state["revision"]!.DeepClone();
        var fault = Assert.Throws<CollaborationFault>(() =>
            CollaborationWorkflow.Apply(_state,claim,_actor,_rights,"2026-12-12T00:01:00.000Z",_=>"assigned-1"));
        Assert.Equal("duplicate_generated_id",fault.Code);
        Assert.Equal("unavailable",fault.Category);
        Assert.Null(Assignment);
    }

    [Fact]
    public void CycleInAReplacementPlanPreservesTheOriginalPlanAndBothDefinitions()
    {
        Send("C01");
        var before = _state!.ToJsonString();
        var error = Assert.Throws<CollaborationFault>(() => Send("C07", plan =>
        {
            var changes = plan["task_changes"]!.AsArray();
            var other = changes[0]!.DeepClone();
            other["definition"]!["id"] = "T2";
            other["definition"]!["dependencies"] = new JsonArray("T1");
            changes[0]!["definition"]!["dependencies"] = new JsonArray("T2");
            changes.Add(other);
        }));
        Assert.Equal("dependency_cycle",error.Code);
        Assert.Equal(before,_state.ToJsonString());
    }

    private void Send(string example, Action<JsonObject>? configure = null, JsonObject? actor = null,
        HashSet<string>? rights = null)
    {
        var command = CollaborationWireTests.Example(example);
        command["expected_revision"] = _state?["revision"]?.DeepClone() ?? JsonValue.Create(0L);
        configure?.Invoke(command["payload"]!.AsObject());
        _state = CollaborationWorkflow.Apply(_state,command,actor ?? _actor,rights ?? _rights,"2026-12-12T00:00:00.000Z").State;
    }
}
