using System.Globalization;
using System.Text;
using System.Text.Json.Nodes;

namespace WorkflowCollaboration.Domains;

public sealed partial class CollaborationWorkflow
{
    private JsonObject GetTask(string id)
    {
        var tasks = _workflow is null ? null : Obj(_workflow, "tasks");
        Demand(tasks is not null && tasks.TryGetPropertyValue(id, out var node) && node is JsonObject, "task_not_found", "not_found");
        return (JsonObject)tasks![id]!;
    }

    private JsonObject GetDecision(string id)
    {
        var decisions = _workflow is null ? null : Obj(_workflow, "decisions");
        Demand(decisions is not null && decisions.TryGetPropertyValue(id, out var node) && node is JsonObject, "decision_not_found", "not_found");
        return (JsonObject)decisions![id]!;
    }

    private void CheckDocument(JsonObject docRef)
    {
        _documentRefs.TryGetValue(DocKey(docRef), out var existing);
        Demand(Equal(existing, docRef), "revision_not_found", "not_found");
    }

    private void CheckInput(JsonObject input)
    {
        if (Str(input, "kind") == "document")
        {
            CheckDocument(Obj(input, "ref")!);
        }
    }

    private void AddEffect(string kind, string id, long revision)
    {
        _effects.Add(new JsonObject
        {
            ["kind"] = kind,
            ["id"] = id,
            ["revision"] = revision
        });
    }

    private string Generated(string kind)
    {
        var id = _nextId(kind);
        if (id is null or "" or "constructor" or "prototype" or "__proto__" || id.Length > 160 ||
            !char.IsAsciiLetterOrDigit(id[0]) || id.Any(ch => !char.IsAsciiLetterOrDigit(ch) && ch is not ('_' or '-' or '.')))
            throw new CollaborationFault("invalid_generated_id", "unavailable");
        var records = _workflow["facts"]?[kind switch { "assignment" => "assignments", "handoff" => "handoffs", _ => "checkpoints" }]?.AsArray();
        if (records is not null && records.Any(record => (string?)(kind == "assignment" ? record!["ref"]!["assignment_id"] : record!["id"]) == id))
            throw new CollaborationFault("duplicate_generated_id", "unavailable");
        return id;
    }

    private void WriteDecision(JsonObject d)
    {
        _freshDecisionRevisions.Add(CloneObj(d));
        AddEffect("decision", Str(d, "id")!, GetInt64(d["revision"]));
    }

    private void CloseAssignment(JsonObject t, string outcome)
    {
        var assignment = Obj(t, "assignment")!;
        var assignmentRef = Obj(assignment, "ref")!;
        AddEffect("assignment", Str(assignmentRef, "assignment_id")!, GetInt64(assignmentRef["generation"]));
        var fact = CloneObj(assignment);
        fact["task_id"] = Str(t, "id");
        fact["status"] = outcome;
        fact["ended_at"] = _time;
        fact["ended_by"] = CloneObj(_actor);
        fact["workflow_revision"] = Increment(_beforeRevision);
        _freshAssignments.Add(fact);
        t["assignment"] = null;
    }

    private void CurrentAssignment(JsonObject t, JsonObject? provided, bool allowManager = false)
    {
        var assignment = Obj(t, "assignment");
        var assignmentRef = assignment is null ? null : Obj(assignment, "ref");
        Demand(
            assignment is not null &&
            assignmentRef is not null &&
            provided is not null &&
            string.Equals(Str(provided, "assignment_id"), Str(assignmentRef, "assignment_id"), StringComparison.Ordinal) &&
            TryGetInt64(provided["generation"], out var provGen) &&
            provGen == GetInt64(assignmentRef["generation"]),
            "assignment_expired",
            "conflict");
        Demand(
            TryGetInt64(provided!["definition_revision"], out var provDefRev) &&
            provDefRev == GetInt64(t["definition_revision"]),
            "definition_conflict",
            "conflict");
        Demand(
            Equal(_actor, assignment!["actor"]) || (allowManager && _capabilities.Contains("manage")),
            "assignment_actor_mismatch",
            "forbidden");
    }

    private void SaveHandoff(string? taskId, JsonObject value)
    {
        foreach (var artifactNode in Arr(value, "artifact_refs")!)
        {
            CheckInput((JsonObject)artifactNode!);
        }

        var id = Generated("handoff");
        var item = new JsonObject
        {
            ["id"] = id,
            ["task_id"] = taskId,
            ["actor"] = CloneObj(_actor),
            ["created_at"] = _time,
            ["workflow_revision"] = Increment(_beforeRevision),
            ["handoff"] = CloneObj(value)
        };
        _freshHandoffs.Add(item);
        _workflow["latest_handoff_id"] = id;
        AddEffect("handoff", id, 1);
    }

    private void SaveEvidence(JsonArray items)
    {
        var itemIds = new List<string>(items.Count);
        foreach (var node in items)
        {
            itemIds.Add(Str((JsonObject)node!, "id")!);
        }

        Demand(IdsUnique(itemIds), "invalid_evidence");
        foreach (var node in items)
        {
            var item = (JsonObject)node!;
            foreach (var artifactNode in Arr(item, "artifact_refs")!)
            {
                CheckInput((JsonObject)artifactNode!);
            }

            var id = Str(item, "id")!;
            _evidence.TryGetValue(id, out var prior);
            Demand(prior is null || Equal(prior, item), "evidence_exists", "conflict");
            if (prior is null)
            {
                _evidence[id] = CloneObj(item);
                _freshEvidence.Add(CloneObj(item));
            }
        }
    }

    private JsonObject AppendDocument(JsonObject input, string purpose)
    {
        var documentId = Str(input, "document_id")!;
        var documentHeads = Obj(_workflow!, "document_heads")!;
        var previous = documentHeads.TryGetPropertyValue(documentId, out var prevNode) ? prevNode as JsonObject : null;
        long previousRevision = previous is null ? 0L : GetInt64(Obj(previous, "ref")!["revision"]);
        Demand(
            TryGetInt64(input["expected_document_revision"], out var expectedDocRev) &&
            expectedDocRev == previousRevision,
            "document_revision_conflict",
            "conflict");
        var content = Str(input, "content")!;
        Demand(Encoding.UTF8.GetByteCount(content) <= 256_000, "limit_exceeded", "limit_exceeded");
        Demand(previous is null || string.Equals(Str(previous, "purpose"), purpose, StringComparison.Ordinal), "document_role_conflict", "conflict");

        var newRevision = Increment(expectedDocRev);
        var docRef = new JsonObject
        {
            ["document_id"] = documentId,
            ["revision"] = newRevision,
            ["content_hash"] = CollaborationWire.Digest(content)
        };
        documentHeads[documentId] = new JsonObject
        {
            ["ref"] = CloneObj(docRef),
            ["purpose"] = purpose
        };
        _documentRefs[DocKey(docRef)] = CloneObj(docRef);
        _freshDocuments.Add(new JsonObject
        {
            ["workflow_ref"] = Clone(_command["workflow_ref"]),
            ["ref"] = CloneObj(docRef),
            ["content"] = content,
            ["created_at"] = _time,
            ["actor"] = CloneObj(_actor)
        });
        AddEffect("document", documentId, newRevision);
        return docRef;
    }
}
