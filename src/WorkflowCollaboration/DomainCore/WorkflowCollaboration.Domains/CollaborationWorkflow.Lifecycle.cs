using System.Globalization;
using System.Text;
using System.Text.Json.Nodes;

namespace WorkflowCollaboration.Domains;

public sealed partial class CollaborationWorkflow
{
    private void Start()
    {
        Demand(Str(_workflow, "status") == "draft", "illegal_transition", "conflict");
        var tasksMap = Obj(_workflow, "tasks")!;
        Demand(
            _workflow["plan"] is not null && tasksMap.Any(kv => Ready(_workflow, (JsonObject)kv.Value!)),
            "no_ready_task",
            "conflict");
        _workflow["status"] = "active";
    }

    private void Pause()
    {
        Demand(Str(_workflow, "status") == "active", "illegal_transition", "conflict");
        _workflow["status"] = "paused";
        _workflow["pause_reason"] = Clone(_payload["reason"]);
    }

    private void Resume()
    {
        Demand(Str(_workflow, "status") == "paused", "illegal_transition", "conflict");
        _workflow["status"] = "active";
        _workflow.Remove("pause_reason");
    }

    private void Cancel()
    {
        var tasksMap = Obj(_workflow, "tasks")!;
        foreach (var kv in tasksMap)
        {
            var t = (JsonObject)kv.Value!;
            if (!IsTerminal(Str(t, "status")))
            {
                if (t["assignment"] is not null)
                {
                    CloseAssignment(t, "cancelled");
                }

                t["status"] = "cancelled";
                t["cancel_reason"] = Clone(_payload["reason"]);
                AddEffect("task", Str(t, "id")!, GetInt64(t["definition_revision"]));
            }
        }

        _workflow["status"] = "cancelled";
        _workflow["result"] = new JsonObject
        {
            ["reason"] = Clone(_payload["reason"]),
            ["remaining"] = Clone(_payload["remaining"]),
            ["actor"] = CloneObj(_actor),
            ["completed_at"] = _time
        };
    }

    private void Complete()
    {
        var status = Str(_workflow, "status");
        Demand(status is "active" or "paused", "illegal_transition", "conflict");
        var tasksMap = Obj(_workflow, "tasks")!;
        var allTasks = tasksMap.Select(kv => (JsonObject)kv.Value!).ToList();
        Demand(
            allTasks.Any(t => Str(t, "status") == "completed") &&
            allTasks.All(t => IsTerminal(Str(t, "status")) && t["assignment"] is null),
            "incomplete_tasks",
            "conflict");

        var completionRequirements = Arr(_workflow, "completion_requirements")!;
        var requirementDispositions = Arr(_workflow, "requirement_dispositions")!;
        Demand(completionRequirements.Count > 0, "incomplete_requirements", "conflict");

        foreach (var reqNode in completionRequirements)
        {
            var requirement = (JsonObject)reqNode!;
            var reqId = Str(requirement, "id");
            if (requirementDispositions.Any(item => string.Equals(Str((JsonObject)item!, "requirement_id"), reqId, StringComparison.Ordinal)))
            {
                continue;
            }

            foreach (var tidNode in Arr(requirement, "task_ids")!)
            {
                Demand(Str(GetTask(StrVal(tidNode)!), "status") == "completed", "incomplete_requirements", "conflict");
            }

            foreach (var docRefNode in Arr(requirement, "document_refs")!)
            {
                CheckDocument((JsonObject)docRefNode!);
            }
        }

        var decisionsMap = Obj(_workflow, "decisions")!;
        foreach (var kv in decisionsMap)
        {
            var q = (JsonObject)kv.Value!;
            if (IsPendingDecision(q))
            {
                var qId = Str(q, "id")!;
                var blocks = Obj(q, "blocks")!;
                bool blocksClosure = Bool(blocks, "workflow_closure") ||
                    Arr(blocks, "task_ids")!.Count > 0 ||
                    allTasks.Any(t => ContainsString(Arr(Obj(t, "definition")!, "decision_ids")!, qId));
                Demand(!blocksClosure, "decision_required", "conflict");
            }
        }

        foreach (var docRefNode in Arr(_payload, "document_refs")!)
        {
            CheckDocument((JsonObject)docRefNode!);
        }

        _workflow["status"] = "completed";
        var workflowResult = CloneObj(_payload);
        workflowResult["actor"] = CloneObj(_actor);
        workflowResult["completed_at"] = _time;
        _workflow["result"] = workflowResult;
    }
}
