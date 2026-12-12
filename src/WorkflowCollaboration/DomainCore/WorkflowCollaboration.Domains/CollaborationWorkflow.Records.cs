using System.Globalization;
using System.Text;
using System.Text.Json.Nodes;

namespace WorkflowCollaboration.Domains;

public sealed partial class CollaborationWorkflow
{
    private void AppendSupportingDocument()
    {
        AppendDocument(Obj(_payload, "document")!, Str(_payload, "purpose")!);
    }

    private void OpenDecision()
    {
        var decisionsMap = Obj(_workflow, "decisions")!;
        var decisionId = Str(_payload, "decision_id")!;
        Demand(!decisionsMap.ContainsKey(decisionId), "decision_exists", "conflict");

        var blocks = Obj(_payload, "blocks")!;
        foreach (var tidNode in Arr(blocks, "task_ids")!)
        {
            GetTask(StrVal(tidNode)!);
        }

        foreach (var basisNode in Arr(_payload, "basis")!)
        {
            CheckDocument((JsonObject)basisNode!);
        }

        var created = new JsonObject
        {
            ["id"] = decisionId,
            ["revision"] = 1L,
            ["question"] = Clone(_payload["question"]),
            ["options"] = Clone(_payload["options"]),
            ["required_decider"] = Clone(_payload["required_decider"]),
            ["blocks"] = Clone(blocks),
            ["basis"] = Clone(_payload["basis"]),
            ["status"] = "pending",
            ["resolution"] = null
        };
        decisionsMap[decisionId] = created;
        WriteDecision(created);
    }

    private void ResolveDecision()
    {
        var q = GetDecision(Str(_payload, "decision_id")!);
        Demand(
            TryGetInt64(_payload["expected_decision_revision"], out var expectedDecRev) &&
            expectedDecRev == GetInt64(q["revision"]) &&
            Equal(q["basis"], _payload["basis"]),
            "decision_revision_conflict",
            "conflict");
        Demand(CanDecide(_actor, _capabilities, q), "decision_actor_mismatch", "forbidden");
        Demand(Str(q, "status") == "pending", "decision_already_resolved", "conflict");

        q["revision"] = Increment(GetInt64(q["revision"]));
        var resolvedStatus = Str(_payload, "outcome") == "waived" ? "waived" : "decided";
        q["status"] = resolvedStatus;
        q["resolution"] = new JsonObject
        {
            ["outcome"] = resolvedStatus,
            ["value"] = Clone(_payload["value"]),
            ["reason"] = Clone(_payload["reason"]),
            ["actor"] = CloneObj(_actor),
            ["decided_at"] = _time
        };
        WriteDecision(q);
    }

    private void RecordHandoff()
    {
        var taskId = Str(_payload, "task_id");
        if (_payload["task_id"] is not null)
        {
            GetTask(taskId!);
        }

        SaveHandoff(taskId, Obj(_payload, "handoff")!);
    }

    private void AppendCheckpoint()
    {
        foreach (var docRefNode in Arr(_payload, "document_refs")!)
        {
            CheckDocument((JsonObject)docRefNode!);
        }

        var id = Generated("checkpoint");
        var checkpoint = new JsonObject { ["id"] = id };
        foreach (var kv in _payload)
        {
            checkpoint[kv.Key] = Clone(kv.Value);
        }

        checkpoint["actor"] = CloneObj(_actor);
        checkpoint["created_at"] = _time;
        checkpoint["workflow_revision"] = Increment(_beforeRevision);
        _freshCheckpoints.Add(checkpoint);
        AddEffect("checkpoint", id, 1);
    }
}
