using System.Globalization;
using System.Text;
using System.Text.Json.Nodes;

namespace WorkflowCollaboration.Domains;

public sealed partial class CollaborationWorkflow
{
    private void ClaimTask()
    {
        var t = GetTask(Str(_payload, "task_id")!);
        Demand(Str(_workflow, "status") == "active" && Ready(_workflow, t), "task_not_ready", "conflict");
        var defRev = GetInt64(t["definition_revision"]);
        Demand(
            TryGetInt64(_payload["expected_definition_revision"], out var expectedDefRev) &&
            expectedDefRev == defRev,
            "definition_conflict",
            "conflict");

        var newGeneration = Increment(GetInt64(t["generation"]));
        t["generation"] = newGeneration;
        var id = Generated("assignment");

        var tasksMap = Obj(_workflow, "tasks")!;
        foreach (var kv in tasksMap)
        {
            var other = (JsonObject)kv.Value!;
            var otherAssignment = Obj(other, "assignment");
            var otherRef = otherAssignment is null ? null : Obj(otherAssignment, "ref");
            Demand(
                otherRef is null || !string.Equals(Str(otherRef, "assignment_id"), id, StringComparison.Ordinal),
                "duplicate_generated_id",
                "unavailable");
        }

        var assignment = new JsonObject
        {
            ["ref"] = new JsonObject
            {
                ["assignment_id"] = id,
                ["generation"] = newGeneration,
                ["definition_revision"] = defRev
            },
            ["actor"] = CloneObj(_actor),
            ["plan_basis"] = Clone(Obj(t, "definition")!["plan_basis"]),
            ["session"] = Clone(_payload["session"]),
            ["started_at"] = _time
        };
        t["assignment"] = assignment;
        t["status"] = "in_progress";

        var assignmentFact = CloneObj(assignment);
        assignmentFact["task_id"] = Str(t, "id");
        assignmentFact["status"] = "active";
        assignmentFact["ended_at"] = null;
        assignmentFact["ended_by"] = null;
        assignmentFact["workflow_revision"] = Increment(_beforeRevision);
        _freshAssignments.Add(assignmentFact);

        AddEffect("assignment", id, newGeneration);
        AddEffect("task", Str(t, "id")!, defRev);
    }

    private void UpdateTask()
    {
        var t = GetTask(Str(_payload, "task_id")!);
        Demand(!IsTerminal(Str(t, "status")), "terminal_task", "conflict");

        if (_commandName == "task.unblock")
        {
            Demand(Str(t, "status") == "blocked" && t["assignment"] is null, "illegal_transition", "conflict");
            t["status"] = "pending";
            t["unblock_resolution"] = Clone(_payload["resolution"]);
        }
        else if (_commandName == "task.cancel")
        {
            if (t["assignment"] is not null)
            {
                Demand(IsTruthy(_payload["assignment"]) && IsTruthy(_payload["handoff"]), "handoff_required");
                CurrentAssignment(t, Obj(_payload, "assignment"), allowManager: true);
                SaveHandoff(Str(t, "id")!, Obj(_payload, "handoff")!);
                CloseAssignment(t, "cancelled");
            }
            else
            {
                Demand(_payload.ContainsKey("assignment") && _payload["assignment"] is null, "assignment_expired", "conflict");
            }

            t["status"] = "cancelled";
            t["cancel_reason"] = Clone(_payload["reason"]);
        }
        else
        {
            var status = Str(_workflow, "status");
            Demand(status is "active" or "paused", "illegal_transition", "conflict");
            CurrentAssignment(t, Obj(_payload, "assignment"), allowManager: _commandName is "task.release" or "task.block");

            if (_commandName == "task.progress")
            {
                var evidenceArr = Arr(_payload, "evidence")!;
                SaveEvidence(evidenceArr);
                var evidenceIds = new JsonArray();
                foreach (var evNode in evidenceArr)
                {
                    evidenceIds.Add(Str((JsonObject)evNode!, "id"));
                }

                t["progress"] = new JsonObject
                {
                    ["summary"] = Clone(_payload["summary"]),
                    ["evidence_ids"] = evidenceIds,
                    ["actor"] = CloneObj(_actor),
                    ["at"] = _time
                };
            }
            else if (_commandName == "task.complete")
            {
                var decisionsMap = Obj(_workflow, "decisions")!;
                foreach (var kv in decisionsMap)
                {
                    Demand(!BlocksTask((JsonObject)kv.Value!, t), "decision_required", "conflict");
                }

                var taskDef = Obj(t, "definition")!;
                var completionCriteria = Arr(taskDef, "completion_criteria")!;
                var pResult = Obj(_payload, "result")!;
                var criteria = Arr(pResult, "criterion_results")!;

                var seenIndices = new HashSet<long>();
                bool criteriaValid = criteria.Count == completionCriteria.Count;
                if (criteriaValid)
                {
                    foreach (var critNode in criteria)
                    {
                        var crit = (JsonObject)critNode!;
                        if (!TryGetInt64(crit["criterion_index"], out var idx) ||
                            idx < 0 ||
                            idx >= completionCriteria.Count ||
                            !seenIndices.Add(idx) ||
                            Str(crit, "outcome") != "satisfied")
                        {
                            criteriaValid = false;
                            break;
                        }
                    }
                }

                Demand(criteriaValid, "incomplete_criteria", "conflict");

                var artifacts = Arr(pResult, "artifacts")!;
                foreach (var artNode in artifacts)
                {
                    CheckInput((JsonObject)artNode!);
                }

                SaveEvidence(Arr(pResult, "evidence")!);

                foreach (var critNode in criteria)
                {
                    var crit = (JsonObject)critNode!;
                    foreach (var evIdNode in Arr(crit, "evidence_ids")!)
                    {
                        var evId = StrVal(evIdNode);
                        Demand(evId is not null && _evidence.ContainsKey(evId), "invalid_evidence_reference");
                    }
                }

                Demand(
                    Arr(taskDef, "expected_artifacts")!.Count == 0 || artifacts.Count > 0,
                    "missing_required_artifacts");

                var taskResult = CloneObj(pResult);
                taskResult["definition_revision"] = GetInt64(t["definition_revision"]);
                taskResult["plan_basis"] = Clone(taskDef["plan_basis"]);
                taskResult["actor"] = CloneObj(_actor);
                taskResult["completed_at"] = _time;
                t["result"] = taskResult;

                CloseAssignment(t, "completed");
                t["status"] = "completed";
            }
            else
            {
                SaveHandoff(Str(t, "id")!, Obj(_payload, "handoff")!);
                CloseAssignment(t, _commandName == "task.block" ? "blocked" : "released");
                t["status"] = _commandName == "task.block" ? "blocked" : "pending";
                if (IsTruthy(_payload["reason"]))
                {
                    t["block_reason"] = Clone(_payload["reason"]);
                }
            }
        }

        AddEffect("task", Str(t, "id")!, GetInt64(t["definition_revision"]));
    }
}
