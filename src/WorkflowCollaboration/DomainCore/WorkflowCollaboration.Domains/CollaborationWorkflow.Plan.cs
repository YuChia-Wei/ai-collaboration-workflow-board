using System.Globalization;
using System.Text;
using System.Text.Json.Nodes;

namespace WorkflowCollaboration.Domains;

public sealed partial class CollaborationWorkflow
{
    private void RevisePlan()
    {
        var taskChanges = Arr(_payload, "task_changes")!;
        var unaffectedTaskIdsArr = Arr(_payload, "unaffected_task_ids")!;
        var decisionDispositionsArr = Arr(_payload, "decision_dispositions")!;
        var completionRequirementsArr = Arr(_payload, "completion_requirements")!;
        var requirementDispositionsArr = Arr(_payload, "requirement_dispositions")!;

        var changedIdList = new List<string>(taskChanges.Count);
        foreach (var changeNode in taskChanges)
        {
            changedIdList.Add(Str(Obj((JsonObject)changeNode!, "definition")!, "id")!);
        }

        var unaffectedIdList = new List<string>(unaffectedTaskIdsArr.Count);
        foreach (var idNode in unaffectedTaskIdsArr)
        {
            unaffectedIdList.Add(StrVal(idNode)!);
        }

        Demand(IdsUnique(changedIdList) && IdsUnique(unaffectedIdList), "invalid_task_changes");

        var changed = new HashSet<string>(changedIdList, StringComparer.Ordinal);
        var unaffected = new HashSet<string>(unaffectedIdList, StringComparer.Ordinal);

        foreach (var id in changed)
        {
            Demand(!unaffected.Contains(id), "invalid_task_changes");
        }

        var tasksMap = Obj(_workflow, "tasks")!;
        foreach (var kv in tasksMap)
        {
            var existingTask = (JsonObject)kv.Value!;
            if (!IsTerminal(Str(existingTask, "status")))
            {
                var tid = Str(existingTask, "id")!;
                Demand(changed.Contains(tid) || unaffected.Contains(tid), "missing_task_disposition");
            }
        }

        foreach (var id in unaffected)
        {
            Demand(
                tasksMap.TryGetPropertyValue(id, out var existingNode) &&
                existingNode is JsonObject existingTask &&
                !IsTerminal(Str(existingTask, "status")),
                "invalid_task_changes");
        }

        if (Str(_payload, "execution_impact") == "none")
        {
            Demand(
                taskChanges.Count == 0 &&
                decisionDispositionsArr.Count == 0 &&
                Equal(completionRequirementsArr, _workflow["completion_requirements"]) &&
                Equal(requirementDispositionsArr, _workflow["requirement_dispositions"]),
                "undeclared_execution_change");
        }

        var write = Obj(_payload, "plan");
        var previousPlan = Obj(_workflow, "plan");
        if (write is null)
        {
            Demand(taskChanges.Count > 0 && taskChanges.All(change => (string?)change!["kind"] == "add") &&
                decisionDispositionsArr.Count == 0 && Equal(requirementDispositionsArr, _workflow["requirement_dispositions"]),
                "invalid_task_changes");
            var existingRequirements = Arr(_workflow, "completion_requirements")!;
            foreach (var requirement in completionRequirementsArr.OfType<JsonObject>())
            {
                if (existingRequirements.Any(original => Equal(original, requirement))) continue;
                Demand(Arr(requirement, "document_refs")!.Count == 0 &&
                    Arr(requirement, "task_ids")!.All(taskId => changed.Contains(StrVal(taskId)!)),
                    "invalid_requirements");
            }
        }

        var plan = write is null ? previousPlan : AppendDocument(write, "plan");
        if (previousPlan is null && plan is not null && unaffectedIdList.Count > 0)
        {
            // The first plan gives pending draft tasks an execution basis without rewriting their history.
            Demand(Str(_payload, "execution_impact") == "declared", "undeclared_execution_change");
            foreach (var id in unaffectedIdList)
            {
                var prior = Obj(tasksMap, id)!;
                var definition = CloneObj(Obj(prior, "definition")!);
                Demand(definition["plan_basis"] is null && prior["assignment"] is null, "invalid_plan_basis");
                definition["plan_basis"] = CloneObj(plan);
                RecordDefinition(tasksMap, definition, prior);
            }
        }

        var requiredReconsideration = new HashSet<string>(StringComparer.Ordinal);
        var removedDecisions = new HashSet<string>(StringComparer.Ordinal);
        var decisionsMap = Obj(_workflow, "decisions")!;

        foreach (var changeNode in taskChanges)
        {
            var change = (JsonObject)changeNode!;
            var definition = CloneObj(Obj(change, "definition")!);
            var defId = Str(definition, "id")!;
            var prior = tasksMap.TryGetPropertyValue(defId, out var priorNode) ? priorNode as JsonObject : null;

            Demand(Equal(definition["plan_basis"], plan), "invalid_plan_basis");

            if (Str(change, "kind") == "add")
            {
                Demand(prior is null, "task_exists", "conflict");
            }
            else
            {
                Demand(prior is not null, "task_not_found", "not_found");
                Demand(!IsTerminal(Str(prior!, "status")), "terminal_task", "conflict");
                Demand(prior!["assignment"] is null, "active_assignment", "conflict");
                Demand(
                    TryGetInt64(change["expected_definition_revision"], out var expectedDefRev) &&
                    expectedDefRev == GetInt64(prior["definition_revision"]),
                    "definition_conflict",
                    "conflict");

                var priorDefinition = Obj(prior, "definition")!;
                var newDecisionIds = ToStringSet(Arr(definition, "decision_ids")!);
                foreach (var qidNode in Arr(priorDefinition, "decision_ids")!)
                {
                    var qid = StrVal(qidNode)!;
                    if (!newDecisionIds.Contains(qid))
                    {
                        removedDecisions.Add(qid);
                    }
                }

                var oldDocs = TaskDocs(priorDefinition);
                var newDocs = TaskDocs(definition);
                var priorId = Str(prior, "id")!;
                var priorDecisionIds = ToStringSet(Arr(priorDefinition, "decision_ids")!);

                foreach (var kv in decisionsMap)
                {
                    var q = (JsonObject)kv.Value!;
                    var qId = Str(q, "id")!;
                    var blocksTaskIds = Arr(Obj(q, "blocks")!, "task_ids")!;
                    if (ContainsString(blocksTaskIds, priorId) || priorDecisionIds.Contains(qId))
                    {
                        foreach (var basisNode in Arr(q, "basis")!)
                        {
                            var basis = (JsonObject)basisNode!;
                            if (oldDocs.Any(old => Equal(old, basis)) && !newDocs.Any(next => Equal(next, basis)))
                            {
                                requiredReconsideration.Add(qId);
                                break;
                            }
                        }
                    }
                }
            }

            foreach (var doc in TaskDocs(definition))
            {
                CheckDocument(doc);
            }

            foreach (var inputNode in Arr(definition, "inputs")!)
            {
                CheckInput((JsonObject)inputNode!);
            }

            foreach (var qidNode in Arr(definition, "decision_ids")!)
            {
                GetDecision(StrVal(qidNode)!);
            }

            RecordDefinition(tasksMap, definition, prior);
        }

        var dispositionIds = new List<string>(decisionDispositionsArr.Count);
        var dispositions = new Dictionary<string, JsonObject>(StringComparer.Ordinal);
        foreach (var dispNode in decisionDispositionsArr)
        {
            var disp = (JsonObject)dispNode!;
            var did = Str(disp, "decision_id")!;
            dispositionIds.Add(did);
            dispositions[did] = disp;
        }

        Demand(IdsUnique(dispositionIds), "invalid_decision_dispositions");

        foreach (var qid in requiredReconsideration)
        {
            Demand(dispositions.ContainsKey(qid), "decision_disposition_required", "conflict");
        }

        foreach (var qid in removedDecisions)
        {
            Demand(
                dispositions.TryGetValue(qid, out var disp) && Str(disp, "action") == "waive",
                "decision_disposition_required",
                "conflict");
        }

        foreach (var dispNode in decisionDispositionsArr)
        {
            var disposition = (JsonObject)dispNode!;
            var q = GetDecision(Str(disposition, "decision_id")!);
            Demand(
                TryGetInt64(disposition["expected_decision_revision"], out var expectedDecRev) &&
                expectedDecRev == GetInt64(q["revision"]),
                "decision_revision_conflict",
                "conflict");

            foreach (var basisNode in Arr(disposition, "basis")!)
            {
                CheckDocument((JsonObject)basisNode!);
            }

            var action = Str(disposition, "action")!;
            if (action != "reconsider")
            {
                Demand(CanDecide(_actor, _capabilities, q), "decision_actor_mismatch", "forbidden");
            }

            if (action == "carry_forward")
            {
                Demand(Str(q, "status") == "decided", "decision_required", "conflict");
            }

            var oldResolution = Obj(q, "resolution");
            q["revision"] = Increment(GetInt64(q["revision"]));
            q["basis"] = Clone(disposition["basis"]);
            var newStatus = action == "reconsider" ? "pending" : action == "waive" ? "waived" : "decided";
            q["status"] = newStatus;
            q["resolution"] = action == "reconsider"
                ? null
                : new JsonObject
                {
                    ["outcome"] = newStatus,
                    ["value"] = newStatus == "waived" ? null : Clone(oldResolution!["value"]),
                    ["reason"] = Clone(disposition["reason"]),
                    ["actor"] = CloneObj(_actor),
                    ["decided_at"] = _time
                };
            WriteDecision(q);
        }

        var reqIds = new List<string>(completionRequirementsArr.Count);
        foreach (var reqNode in completionRequirementsArr)
        {
            reqIds.Add(Str((JsonObject)reqNode!, "id")!);
        }

        var reqDispIds = new List<string>(requirementDispositionsArr.Count);
        foreach (var dispNode in requirementDispositionsArr)
        {
            reqDispIds.Add(Str((JsonObject)dispNode!, "requirement_id")!);
        }

        Demand(IdsUnique(reqIds) && IdsUnique(reqDispIds), "invalid_requirements");

        foreach (var original in Arr(_workflow, "completion_requirements")!)
        {
            Demand(completionRequirementsArr.Any(item => Equal(item, original)), "requirement_history_required", "conflict");
        }

        if (!Equal(requirementDispositionsArr, _workflow["requirement_dispositions"]))
        {
            RequireCapability(_capabilities, "change_scope");
        }

        foreach (var reqNode in completionRequirementsArr)
        {
            var requirement = (JsonObject)reqNode!;
            var reqTaskIds = Arr(requirement, "task_ids")!;
            var reqDocRefs = Arr(requirement, "document_refs")!;
            Demand(reqTaskIds.Count + reqDocRefs.Count > 0, "invalid_requirements");
            foreach (var tidNode in reqTaskIds)
            {
                GetTask(StrVal(tidNode)!);
            }

            foreach (var docRefNode in reqDocRefs)
            {
                CheckDocument((JsonObject)docRefNode!);
            }
        }

        foreach (var dispNode in requirementDispositionsArr)
        {
            var disposition = (JsonObject)dispNode!;
            var reqId = Str(disposition, "requirement_id");
            Demand(
                completionRequirementsArr.Any(item => string.Equals(Str((JsonObject)item!, "id"), reqId, StringComparison.Ordinal)),
                "invalid_requirements");
            if (Str(disposition, "kind") == "follow_up")
            {
                Demand(IsTruthy(disposition["follow_up_ref"]), "missing_follow_up");
            }
        }

        _workflow["completion_requirements"] = Clone(completionRequirementsArr);
        _workflow["requirement_dispositions"] = Clone(requirementDispositionsArr);
        if (write is not null) _workflow["plan"] = Clone(plan);
        Demand(tasksMap.Count == 0 || completionRequirementsArr.Count > 0, "invalid_requirements");
    }

    private void RecordDefinition(JsonObject tasksMap, JsonObject definition, JsonObject? prior)
    {
        var defId = Str(definition, "id")!;
        var revision = Increment(prior is null ? 0L : GetInt64(prior["definition_revision"]));
        tasksMap[defId] = new JsonObject
        {
            ["id"] = defId,
            ["definition"] = CloneObj(definition),
            ["definition_revision"] = revision,
            ["status"] = prior is null ? "pending" : Str(prior, "status"),
            ["generation"] = prior is null ? 0L : GetInt64(prior["generation"]),
            ["assignment"] = null,
            ["result"] = null,
            ["progress"] = prior is null ? null : Clone(prior["progress"])
        };

        _freshTaskDefinitions.Add(new JsonObject
        {
            ["task_id"] = defId,
            ["definition_revision"] = revision,
            ["definition"] = CloneObj(definition),
            ["created_at"] = _time,
            ["actor"] = CloneObj(_actor)
        });
        AddEffect("task", defId, revision);
    }
}
