using System;
using System.Collections.Generic;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;

namespace WorkRecords.Domains;

public static class LocalWorkflow
{
    private const int MaxBlobBytes = 1024 * 1024;

    private static readonly Dictionary<string, HashSet<string>> States = new(StringComparer.Ordinal)
    {
        ["planned"] = new HashSet<string>(StringComparer.Ordinal) { "active" },
        ["active"] = new HashSet<string>(StringComparer.Ordinal) { "blocked", "completed" },
        ["blocked"] = new HashSet<string>(StringComparer.Ordinal) { "active" },
        ["completed"] = new HashSet<string>(StringComparer.Ordinal)
    };

    private static readonly HashSet<string> Commands = new(StringComparer.Ordinal)
    {
        "create_workflow",
        "update_workflow",
        "add_step",
        "update_step",
        "document",
        "log",
        "handoff",
        "evidence",
        "approve"
    };

    private static readonly HashSet<string> UpdateWorkflowAllowedFields = new(StringComparer.Ordinal)
    {
        "next_step",
        "next_owner",
        "limitations",
        "required_documents",
        "blockers",
        "status"
    };

    private static readonly HashSet<string> UpdateStepAllowedFields = new(StringComparer.Ordinal)
    {
        "id",
        "status",
        "blockers",
        "result",
        "evidence_ids"
    };

    private static readonly string[] CreateWorkflowRequiredFields =
    {
        "title",
        "goal",
        "authorized_scope",
        "source",
        "policy_version",
        "template_version",
        "next_step",
        "next_owner"
    };

    private static readonly string[] AddStepRequiredFields =
    {
        "order",
        "owner_skill",
        "title"
    };

    private static readonly string[] HandoffRequiredFields =
    {
        "next_step",
        "next_owner",
        "blockers",
        "failures",
        "limitations"
    };

    private static readonly string[] EvidenceRequiredFields =
    {
        "command",
        "result",
        "outcome",
        "source_commit",
        "environment"
    };

    private static readonly HashSet<string> EvidenceOutcomes = new(StringComparer.Ordinal)
    {
        "passed",
        "failed",
        "interrupted",
        "blocked"
    };

    private static readonly HashSet<string> DocumentActions = new(StringComparer.Ordinal)
    {
        "create",
        "revise",
        "rename",
        "archive"
    };

    private static readonly HashSet<string> ValidRelations = new(StringComparer.Ordinal)
    {
        "erratum",
        "addendum",
        "successor",
        "derived"
    };

    private static readonly HashSet<string> SuccessorRelations = new(StringComparer.Ordinal)
    {
        "erratum",
        "addendum",
        "successor"
    };

    public static JsonObject Apply(
        JsonObject? existing,
        JsonObject command,
        string principal,
        string now,
        bool documentAuthored,
        IDictionary<string, byte[]> blobs)
    {
        Require(command is not null, "invalid_command");
        Require(blobs is not null, "invalid_blobs");

        if (!(TryGetString(GetProperty(command!, "type"), out var typ) && Commands.Contains(typ)))
            throw new WorkRecordFault(422, "invalid_command");

        var payload = ExtractPayload(command!);
        var pendingBlobs = new Dictionary<string, byte[]>(StringComparer.Ordinal);
        JsonObject candidate;

        if (typ == "create_workflow")
        {
            Require(existing is null, "workflow_exists");
            candidate = CreateWorkflow(command!, payload);
        }
        else
        {
            Require(existing is not null, "workflow_not_found");
            candidate = existing!.DeepClone().AsObject();
            if (!(TryGetNonNegativeInt64(GetProperty(candidate, "revision"), out var currentRevision)))
                throw new WorkRecordFault(422, "invalid_workflow_lifecycle");
            candidate["revision"] = JsonValue.Create(currentRevision + 1);
            ApplyCommand(candidate, typ, payload, principal, now, documentAuthored, pendingBlobs);
        }

        ValidateWorkflow(candidate);

        foreach (var entry in pendingBlobs)
        {
            blobs![entry.Key] = entry.Value;
        }

        return candidate;
    }

    private static JsonObject ExtractPayload(JsonObject command)
    {
        if (command.TryGetPropertyValue("payload", out var payloadNode))
        {
            Require(payloadNode is JsonObject, "invalid_command");
            return payloadNode!.AsObject();
        }

        var payload = new JsonObject();
        foreach (var kvp in command)
        {
            if (kvp.Key == "type")
            {
                continue;
            }

            payload[kvp.Key] = kvp.Value?.DeepClone();
        }

        return payload;
    }

    private static JsonObject CreateWorkflow(JsonObject command, JsonObject p)
    {
        foreach (var field in CreateWorkflowRequiredFields)
        {
            Require(p.ContainsKey(field), "missing_field");
        }

        var w = new JsonObject();
        foreach (var kvp in p)
        {
            w[kvp.Key] = kvp.Value?.DeepClone();
        }

        w["id"] = command.Text("workflow_id");
        w["namespace"] = command.Text("namespace");
        w["revision"] = 1;
        w["status"] = "planned";
        w["steps"] = new JsonObject();
        w["documents"] = new JsonObject();
        w["logs"] = new JsonArray();
        w["evidence"] = new JsonObject();
        w["handoffs"] = new JsonArray();

        if (!p.ContainsKey("required_documents"))
        {
            w["required_documents"] = new JsonArray();
        }

        if (!p.ContainsKey("legacy_mapping"))
        {
            w["legacy_mapping"] = new JsonObject();
        }

        if (!p.ContainsKey("external_links"))
        {
            w["external_links"] = new JsonArray();
        }

        if (!p.ContainsKey("limitations"))
        {
            w["limitations"] = new JsonArray();
        }

        return w;
    }

    private static void ApplyCommand(
        JsonObject w,
        string typ,
        JsonObject p,
        string principal,
        string now,
        bool documentAuthored,
        Dictionary<string, byte[]> pendingBlobs)
    {
        switch (typ)
        {
            case "update_workflow":
                ApplyUpdateWorkflow(w, p);
                break;
            case "add_step":
                ApplyAddStep(w, p);
                break;
            case "update_step":
                ApplyUpdateStep(w, p);
                break;
            case "document":
                ApplyDocument(w, p, now);
                break;
            case "log":
                ApplyLog(w, p, now);
                break;
            case "handoff":
                ApplyHandoff(w, p, now);
                break;
            case "evidence":
                ApplyEvidence(w, p, now, pendingBlobs);
                break;
            case "approve":
                ApplyApprove(w, p, principal, now, documentAuthored);
                break;
            default:
                throw new WorkRecordFault(422, "invalid_command");
        }
    }

    private static void ApplyUpdateWorkflow(JsonObject w, JsonObject p)
    {
        foreach (var kvp in p)
        {
            Require(UpdateWorkflowAllowedFields.Contains(kvp.Key), "invalid_workflow_fields");
        }

        if (p.TryGetPropertyValue("status", out var nextStatusNode))
        {
            if (!(TryGetString(GetProperty(w, "status"), out var currentStatus) &&
                States.TryGetValue(currentStatus, out var allowed) &&
                TryGetString(nextStatusNode, out var nextStatus) &&
                allowed.Contains(nextStatus)))
                throw new WorkRecordFault(422, "illegal_transition");
        }

        foreach (var kvp in p)
        {
            w[kvp.Key] = kvp.Value?.DeepClone();
        }
    }

    private static void ApplyAddStep(JsonObject w, JsonObject p)
    {
        var steps = RequireObject(GetProperty(w, "steps"), "invalid_record_collections");

        if (!(TryGetString(GetProperty(p, "id"), out var sid) && !steps.ContainsKey(sid)))
            throw new WorkRecordFault(422, "invalid_or_duplicate_step");

        foreach (var field in AddStepRequiredFields)
        {
            Require(p.ContainsKey(field), "missing_step_fields");
        }

        var step = new JsonObject();
        foreach (var kvp in p)
        {
            step[kvp.Key] = kvp.Value?.DeepClone();
        }

        step["status"] = "planned";
        step["blockers"] = new JsonArray();
        step["result"] = null;
        step["evidence_ids"] = new JsonArray();

        steps[sid] = step;
    }

    private static void ApplyUpdateStep(JsonObject w, JsonObject p)
    {
        var steps = RequireObject(GetProperty(w, "steps"), "invalid_record_collections");

        if (!(TryGetString(GetProperty(p, "id"), out var sid) &&
            steps.TryGetPropertyValue(sid, out var stepNode)))
            throw new WorkRecordFault(422, "step_not_found");

        foreach (var kvp in p)
        {
            Require(UpdateStepAllowedFields.Contains(kvp.Key), "invalid_step_fields");
        }

        var step = RequireObject(stepNode, "invalid_step_identity");

        if (p.TryGetPropertyValue("status", out var nextStatusNode))
        {
            if (!(TryGetString(GetProperty(step, "status"), out var currentStatus) &&
                States.TryGetValue(currentStatus, out var allowed) &&
                TryGetString(nextStatusNode, out var nextStatus) &&
                allowed.Contains(nextStatus)))
                throw new WorkRecordFault(422, "illegal_transition");
        }

        foreach (var kvp in p)
        {
            step[kvp.Key] = kvp.Value?.DeepClone();
        }
    }

    private static void ApplyDocument(JsonObject w, JsonObject p, string now)
    {
        var documents = RequireObject(GetProperty(w, "documents"), "invalid_record_collections");
        var steps = RequireObject(GetProperty(w, "steps"), "invalid_record_collections");
        var requiredDocs = RequireArray(GetProperty(w, "required_documents"), "invalid_required_documents");

        if (!(TryGetString(GetProperty(p, "id"), out var did) && did.Length > 0))
            throw new WorkRecordFault(422, "missing_document_id");
        if (!(TryGetString(GetProperty(p, "action"), out var action) && DocumentActions.Contains(action)))
            throw new WorkRecordFault(422, "invalid_document_action");

        documents.TryGetPropertyValue(did, out var docNode);
        JsonObject doc;

        if (action == "create")
        {
            Require(docNode is null, "document_exists");

            var stepIdNode = GetProperty(p, "step_id");
            if (!(stepIdNode is null || (TryGetString(stepIdNode, out var stepId) && steps.ContainsKey(stepId))))
                throw new WorkRecordFault(422, "step_not_found");

            doc = new JsonObject
            {
                ["id"] = did,
                ["name"] = p.ContainsKey("name") ? GetProperty(p, "name")?.DeepClone() : JsonValue.Create(did),
                ["kind"] = p.ContainsKey("kind") ? GetProperty(p, "kind")?.DeepClone() : JsonValue.Create("markdown"),
                ["step_id"] = stepIdNode?.DeepClone(),
                ["required"] = p.ContainsKey("required") ? GetProperty(p, "required")?.DeepClone() : JsonValue.Create(false),
                ["deleted"] = false,
                ["revisions"] = new JsonArray()
            };

            documents[did] = doc;

            if (TryGetBool(GetProperty(doc, "required"), out var isRequired) &&
                isRequired &&
                !ArrayContainsString(requiredDocs, did))
            {
                requiredDocs.Add(JsonValue.Create(did));
            }
        }
        else
        {
            if (!(docNode is JsonObject existingDoc &&
                TryGetBool(GetProperty(existingDoc, "deleted"), out var isDeleted) &&
                !isDeleted))
                throw new WorkRecordFault(422, "document_not_found");
            doc = (JsonObject)docNode!;
        }

        if (action == "rename")
        {
            if (!(TryGetString(GetProperty(p, "name"), out var newName)))
                throw new WorkRecordFault(422, "missing_name");
            doc["name"] = newName;
            return;
        }

        if (action == "archive")
        {
            Require(!ArrayContainsString(requiredDocs, did), "required_document_archive_forbidden");
            doc["deleted"] = true;
            doc["deleted_at"] = now;
            return;
        }

        if (!(TryGetString(GetProperty(p, "content"), out var content)))
            throw new WorkRecordFault(422, "missing_content");
        var revisions = RequireArray(GetProperty(doc, "revisions"), "invalid_document_revisions");

        if (revisions.Count > 0)
        {
            var lastRevision = RequireObject(revisions[revisions.Count - 1], "invalid_revision_chain");
            if (TryGetBool(GetProperty(lastRevision, "final"), out var lastIsFinal) && lastIsFinal)
            {
                if (!(TryGetString(GetProperty(p, "relation"), out var relation) && SuccessorRelations.Contains(relation)))
                    throw new WorkRecordFault(422, "final_requires_successor");
            }
        }

        var revisionNumber = revisions.Count + 1;
        var previousNode = revisions.Count > 0 ? JsonValue.Create(revisions.Count) : null;

        var revision = new JsonObject
        {
            ["revision"] = revisionNumber,
            ["previous"] = previousNode,
            ["content"] = content,
            ["hash"] = ComputeSha256Hex(Encoding.UTF8.GetBytes(content)),
            ["final"] = p.ContainsKey("final") ? GetProperty(p, "final")?.DeepClone() : JsonValue.Create(false),
            ["relation"] = p.ContainsKey("relation") ? GetProperty(p, "relation")?.DeepClone() : null,
            ["finding_ids"] = p.ContainsKey("finding_ids") ? GetProperty(p, "finding_ids")?.DeepClone() : new JsonArray(),
            ["decision_ids"] = p.ContainsKey("decision_ids") ? GetProperty(p, "decision_ids")?.DeepClone() : new JsonArray(),
            ["created_at"] = now
        };

        revisions.Add(revision);
    }

    private static void ApplyLog(JsonObject w, JsonObject p, string now)
    {
        Require(TryGetString(GetProperty(p, "text"), out _), "missing_log");
        var logs = RequireArray(GetProperty(w, "logs"), "invalid_logs");

        var entry = new JsonObject();
        foreach (var kvp in p)
        {
            entry[kvp.Key] = kvp.Value?.DeepClone();
        }

        entry["at"] = now;
        logs.Add(entry);
    }

    private static void ApplyHandoff(JsonObject w, JsonObject p, string now)
    {
        foreach (var field in HandoffRequiredFields)
        {
            Require(p.ContainsKey(field), "incomplete_handoff");
        }

        var handoffs = RequireArray(GetProperty(w, "handoffs"), "invalid_handoffs");

        var entry = new JsonObject();
        foreach (var kvp in p)
        {
            entry[kvp.Key] = kvp.Value?.DeepClone();
        }

        entry["at"] = now;
        handoffs.Add(entry);

        w["next_step"] = GetProperty(p, "next_step")?.DeepClone();
        w["next_owner"] = GetProperty(p, "next_owner")?.DeepClone();
    }

    private static void ApplyEvidence(
        JsonObject w,
        JsonObject p,
        string now,
        Dictionary<string, byte[]> pendingBlobs)
    {
        ValidateEvidence(p);

        var evidenceMap = RequireObject(GetProperty(w, "evidence"), "invalid_record_collections");
        if (!(TryGetString(GetProperty(p, "id"), out var eid) && !evidenceMap.ContainsKey(eid)))
            throw new WorkRecordFault(422, "invalid_or_duplicate_evidence");

        foreach (var field in EvidenceRequiredFields)
        {
            Require(p.ContainsKey(field), "incomplete_evidence");
        }

        string blobBase64 = string.Empty;
        if (p.ContainsKey("blob_base64"))
        {
            Require(TryGetString(GetProperty(p, "blob_base64"), out blobBase64), "invalid_blob");
        }

        byte[] blob = DecodeStrictBase64(blobBase64);
        Require(blob.Length <= MaxBlobBytes, "blob_too_large", 413);

        var hash = ComputeSha256Hex(blob);
        pendingBlobs[hash] = blob;

        var entry = new JsonObject();
        foreach (var kvp in p)
        {
            if (kvp.Key == "blob_base64")
            {
                continue;
            }

            entry[kvp.Key] = kvp.Value?.DeepClone();
        }

        entry["blob_hash"] = hash;
        entry["observed_at"] = now;
        evidenceMap[eid] = entry;
    }

    private static void ApplyApprove(
        JsonObject w,
        JsonObject p,
        string principal,
        string now,
        bool documentAuthored)
    {
        var documents = RequireObject(GetProperty(w, "documents"), "invalid_record_collections");

        if (!(TryGetString(GetProperty(p, "document_id"), out var did) &&
            documents.TryGetPropertyValue(did, out var docNode) &&
            docNode is JsonObject doc))
            throw new WorkRecordFault(422, "document_not_found");

        var revisions = GetProperty(doc, "revisions") as JsonArray;
        Require(revisions is not null && revisions.Count > 0, "not_final");

        var lastRevision = revisions![revisions.Count - 1] as JsonObject;
        if (!(lastRevision is not null &&
            TryGetBool(GetProperty(lastRevision, "final"), out var isFinal) &&
            isFinal))
            throw new WorkRecordFault(422, "not_final");

        Require(!documentAuthored, "independent_approval_required", 403);

        JsonArray approvals;
        if (w.TryGetPropertyValue("approvals", out var approvalsNode))
        {
            approvals = RequireArray(approvalsNode, "invalid_approvals");
        }
        else
        {
            approvals = new JsonArray();
            w["approvals"] = approvals;
        }

        approvals.Add(new JsonObject
        {
            ["document_id"] = GetProperty(doc, "id")?.DeepClone(),
            ["revision"] = GetProperty(lastRevision!, "revision")?.DeepClone(),
            ["principal"] = principal,
            ["at"] = now
        });
    }

    private static void ValidateEvidence(JsonObject e)
    {
        Require(
            IsTextValue(GetProperty(e, "id")) &&
            IsTextValue(GetProperty(e, "command")) &&
            IsTextValue(GetProperty(e, "result")) &&
            IsTextValue(GetProperty(e, "source_commit")),
            "invalid_evidence_content");

        if (!(TryGetString(GetProperty(e, "outcome"), out var outcome) &&
            !string.IsNullOrWhiteSpace(outcome) &&
            EvidenceOutcomes.Contains(outcome)))
            throw new WorkRecordFault(422, "invalid_evidence_outcome");

        var envNode = GetProperty(e, "environment");
        if (!(envNode is JsonObject env && env.Count > 0))
            throw new WorkRecordFault(422, "invalid_evidence_environment");

        foreach (var kvp in (JsonObject)envNode!)
        {
            Require(
                !string.IsNullOrWhiteSpace(kvp.Key) && IsValidEnvironmentValue(kvp.Value),
                "invalid_evidence_environment");
        }
    }

    private static void ValidateWorkflow(JsonObject w)
    {
        Require(w is not null, "invalid_workflow");

        string[] requiredWorkflowTextFields =
        {
            "id",
            "namespace",
            "title",
            "goal",
            "authorized_scope",
            "policy_version",
            "template_version",
            "next_step",
            "next_owner"
        };

        foreach (var field in requiredWorkflowTextFields)
        {
            Require(IsTextValue(GetProperty(w!, field)), "invalid_workflow_field");
        }

        var sourceNode = GetProperty(w!, "source");
        Require(sourceNode is JsonObject, "invalid_source_provenance");
        var source = (JsonObject)sourceNode!;
        Require(
            IsTextValue(GetProperty(source, "repo")) &&
            IsTextValue(GetProperty(source, "commit")) &&
            IsTextValue(GetProperty(source, "branch")),
            "invalid_source_provenance");

        if (!(TryGetString(GetProperty(w!, "status"), out var workflowStatus) &&
            !string.IsNullOrWhiteSpace(workflowStatus) &&
            States.ContainsKey(workflowStatus) &&
            TryGetNonNegativeInt64(GetProperty(w!, "revision"), out _)))
            throw new WorkRecordFault(422, "invalid_workflow_lifecycle");

        if (!(IsUniqueStringList(GetProperty(w!, "required_documents"), out var requiredDocuments)))
            throw new WorkRecordFault(422, "invalid_required_documents");

        Require(
            GetProperty(w!, "legacy_mapping") is JsonObject &&
            GetProperty(w!, "external_links") is JsonArray,
            "invalid_source_mapping");

        var stepsNode = GetProperty(w!, "steps");
        var documentsNode = GetProperty(w!, "documents");
        var evidenceNode = GetProperty(w!, "evidence");
        Require(
            stepsNode is JsonObject &&
            documentsNode is JsonObject &&
            evidenceNode is JsonObject,
            "invalid_record_collections");

        var steps = (JsonObject)stepsNode!;
        var documents = (JsonObject)documentsNode!;
        var evidenceMap = (JsonObject)evidenceNode!;

        foreach (var kvp in evidenceMap)
        {
            Require(kvp.Value is JsonObject, "invalid_evidence");
            var ev = (JsonObject)kvp.Value!;
            ValidateEvidence(ev);
            if (!(TryGetString(GetProperty(ev, "id"), out var evId) &&
                kvp.Key == evId &&
                IsTextValue(GetProperty(ev, "blob_hash")) &&
                IsTextValue(GetProperty(ev, "observed_at"))))
                throw new WorkRecordFault(422, "invalid_evidence_relationship");
        }

        foreach (var kvp in steps)
        {
            var sid = kvp.Key;
            Require(kvp.Value is JsonObject && !string.IsNullOrWhiteSpace(sid), "invalid_step_identity");
            var step = (JsonObject)kvp.Value!;
            if (!(TryGetString(GetProperty(step, "id"), out var stepId) && sid == stepId))
                throw new WorkRecordFault(422, "invalid_step_identity");

            if (!(TryGetString(GetProperty(step, "status"), out var stepStatus) &&
                !string.IsNullOrWhiteSpace(stepStatus) &&
                States.ContainsKey(stepStatus) &&
                TryGetNonNegativeInt64(GetProperty(step, "order"), out _) &&
                IsTextValue(GetProperty(step, "title")) &&
                IsTextValue(GetProperty(step, "owner_skill"))))
                throw new WorkRecordFault(422, "invalid_step_fields");

            if (!(IsUniqueStringList(GetProperty(step, "evidence_ids"), out var stepEvidenceIds)))
                throw new WorkRecordFault(422, "invalid_step_relationship");
            foreach (var eid in stepEvidenceIds)
            {
                Require(evidenceMap.ContainsKey(eid), "invalid_step_relationship");
            }

            Require(IsTextList(GetProperty(step, "blockers")), "invalid_step_blockers");

            var resultNode = GetProperty(step, "result");
            Require(resultNode is null || TryGetString(resultNode, out _), "invalid_step_result");

            if (stepStatus == "completed")
            {
                Require(
                    IsTextValue(resultNode) && stepEvidenceIds.Count > 0,
                    "missing_required_evidence");
            }
        }

        if (workflowStatus == "completed")
        {
            Require(steps.Count > 0, "incomplete_steps");
            foreach (var kvp in steps)
            {
                var step = (JsonObject)kvp.Value!;
                if (!(TryGetString(GetProperty(step, "status"), out var stepStatus) && stepStatus == "completed"))
                    throw new WorkRecordFault(422, "incomplete_steps");
            }

            foreach (var reqDocId in requiredDocuments)
            {
                if (!(documents.TryGetPropertyValue(reqDocId, out var reqDocNode) &&
                    reqDocNode is JsonObject reqDoc &&
                    TryGetBool(GetProperty(reqDoc, "deleted"), out var isDeleted) &&
                    !isDeleted))
                    throw new WorkRecordFault(422, "missing_required_documents");
            }
        }

        foreach (var kvp in documents)
        {
            var did = kvp.Key;
            Require(kvp.Value is JsonObject && !string.IsNullOrWhiteSpace(did), "invalid_document_identity");
            var doc = (JsonObject)kvp.Value!;
            if (!(TryGetString(GetProperty(doc, "id"), out var docId) &&
                did == docId &&
                IsTextValue(GetProperty(doc, "name")) &&
                IsTextValue(GetProperty(doc, "kind"))))
                throw new WorkRecordFault(422, "invalid_document_identity");

            var docStepIdNode = GetProperty(doc, "step_id");
            if (!(TryGetBool(GetProperty(doc, "deleted"), out var docDeleted) &&
                TryGetBool(GetProperty(doc, "required"), out var docRequired) &&
                (docStepIdNode is null || (TryGetString(docStepIdNode, out var docStepId) && steps.ContainsKey(docStepId)))))
                throw new WorkRecordFault(422, "invalid_document_relationship");

            var revisionsNode = GetProperty(doc, "revisions");
            if (!(revisionsNode is JsonArray revisions && revisions.Count > 0))
                throw new WorkRecordFault(422, "invalid_document_revisions");
            var revArray = (JsonArray)revisionsNode!;

            if (docRequired)
            {
                Require(requiredDocuments.Contains(did), "required_index_mismatch");
            }

            if (docDeleted)
            {
                Require(IsTextValue(GetProperty(doc, "deleted_at")), "invalid_tombstone");
            }

            bool previousWasFinal = false;
            for (int i = 0; i < revArray.Count; i++)
            {
                int expectedRev = i + 1;
                if (!(revArray[i] is JsonObject rev))
                    throw new WorkRecordFault(422, "invalid_revision_chain");
                var revObj = (JsonObject)rev!;

                if (!(TryGetInt64(GetProperty(revObj, "revision"), out var revNum) && revNum == expectedRev))
                    throw new WorkRecordFault(422, "invalid_revision_chain");

                var prevNode = GetProperty(revObj, "previous");
                if (expectedRev == 1)
                {
                    Require(prevNode is null, "invalid_revision_chain");
                }
                else
                {
                    if (!(TryGetInt64(prevNode, out var prevNum) && prevNum == expectedRev - 1))
                        throw new WorkRecordFault(422, "invalid_revision_chain");
                }

                if (!(TryGetString(GetProperty(revObj, "content"), out var content) &&
                    TryGetString(GetProperty(revObj, "hash"), out var revHash) &&
                    revHash == ComputeSha256Hex(Encoding.UTF8.GetBytes(content)) &&
                    TryGetBool(GetProperty(revObj, "final"), out var revFinal) &&
                    IsTextValue(GetProperty(revObj, "created_at"))))
                    throw new WorkRecordFault(422, "invalid_revision_content");

                Require(
                    IsUniqueStringList(GetProperty(revObj, "finding_ids"), out _) &&
                    IsUniqueStringList(GetProperty(revObj, "decision_ids"), out _),
                    "invalid_revision_ids");

                var relationNode = GetProperty(revObj, "relation");
                if (!(relationNode is null || (TryGetString(relationNode, out var relation) && ValidRelations.Contains(relation))))
                    throw new WorkRecordFault(422, "invalid_revision_relation");

                if (expectedRev > 1 && previousWasFinal)
                {
                    if (!(TryGetString(relationNode, out var succRelation) && SuccessorRelations.Contains(succRelation)))
                        throw new WorkRecordFault(422, "final_requires_successor");
                }

                previousWasFinal = revFinal;
            }
        }

        var logsNode = GetProperty(w!, "logs");
        if (!(logsNode is JsonArray logs))
            throw new WorkRecordFault(422, "invalid_logs");
        foreach (var item in (JsonArray)logsNode!)
        {
            if (!(item is JsonObject logObj &&
                IsTextValue(GetProperty(logObj, "text")) &&
                IsTextValue(GetProperty(logObj, "at"))))
                throw new WorkRecordFault(422, "invalid_logs");
        }

        var handoffsNode = GetProperty(w!, "handoffs");
        Require(handoffsNode is JsonArray, "invalid_handoffs");
        foreach (var item in (JsonArray)handoffsNode!)
        {
            Require(item is JsonObject, "invalid_handoff");
            var handoff = (JsonObject)item!;
            Require(
                IsTextValue(GetProperty(handoff, "next_step")) &&
                IsTextValue(GetProperty(handoff, "next_owner")) &&
                IsTextValue(GetProperty(handoff, "at")) &&
                IsTextList(GetProperty(handoff, "blockers")) &&
                IsTextList(GetProperty(handoff, "failures")) &&
                IsTextList(GetProperty(handoff, "limitations")),
                "invalid_handoff");
        }

        Require(IsTextList(GetProperty(w!, "limitations")), "invalid_limitations");

        if (w!.TryGetPropertyValue("approvals", out var approvalsNode))
        {
            Require(approvalsNode is JsonArray, "invalid_approvals");
            foreach (var item in (JsonArray)approvalsNode!)
            {
                Require(item is JsonObject, "invalid_approval");
                var approval = (JsonObject)item!;
                if (!(IsTextValue(GetProperty(approval, "principal")) &&
                    IsTextValue(GetProperty(approval, "at")) &&
                    TryGetString(GetProperty(approval, "document_id"), out var appDocId) &&
                    documents.TryGetPropertyValue(appDocId, out var appDocNode) &&
                    appDocNode is JsonObject appDoc &&
                    TryGetInt64(GetProperty(approval, "revision"), out var appRev)))
                    throw new WorkRecordFault(422, "invalid_approval");

                var appRevs = (JsonArray)GetProperty((JsonObject)appDocNode!, "revisions")!;
                Require(appRev >= 1 && appRev <= appRevs.Count, "invalid_approval_revision");
                var targetRev = (JsonObject)appRevs[(int)appRev - 1]!;
                if (!(TryGetBool(GetProperty(targetRev, "final"), out var targetIsFinal) && targetIsFinal))
                    throw new WorkRecordFault(422, "invalid_approval_revision");
            }
        }
    }

    private static byte[] DecodeStrictBase64(string value)
    {
        foreach (var ch in value)
        {
            if (char.IsWhiteSpace(ch))
            {
                throw new WorkRecordFault(422, "invalid_blob");
            }
        }

        try
        {
            return Convert.FromBase64String(value);
        }
        catch (FormatException)
        {
            throw new WorkRecordFault(422, "invalid_blob");
        }
    }

    private static string ComputeSha256Hex(byte[] bytes)
    {
        return Convert.ToHexStringLower(SHA256.HashData(bytes));
    }

    private static JsonNode? GetProperty(JsonObject obj, string name)
    {
        return obj.TryGetPropertyValue(name, out var value) ? value : null;
    }

    private static JsonObject RequireObject(JsonNode? node, string code)
    {
        if (node is not JsonObject obj)
        {
            throw new WorkRecordFault(422, code);
        }

        return obj;
    }

    private static JsonArray RequireArray(JsonNode? node, string code)
    {
        if (node is not JsonArray arr)
        {
            throw new WorkRecordFault(422, code);
        }

        return arr;
    }

    private static bool TryGetString(JsonNode? node, out string value)
    {
        if (node is JsonValue jv && jv.GetValueKind() == JsonValueKind.String && jv.TryGetValue<string>(out var s))
        {
            value = s;
            return true;
        }

        value = string.Empty;
        return false;
    }

    private static bool IsTextValue(JsonNode? node)
    {
        return TryGetString(node, out var s) && !string.IsNullOrWhiteSpace(s);
    }

    private static bool TryGetBool(JsonNode? node, out bool value)
    {
        if (node is JsonValue jv)
        {
            var kind = jv.GetValueKind();
            if (kind == JsonValueKind.True)
            {
                value = true;
                return true;
            }

            if (kind == JsonValueKind.False)
            {
                value = false;
                return true;
            }
        }

        value = false;
        return false;
    }

    private static bool TryGetInt64(JsonNode? node, out long value)
    {
        value = 0;
        if (node is not JsonValue jv || jv.GetValueKind() != JsonValueKind.Number)
        {
            return false;
        }

        if (jv.TryGetValue<JsonElement>(out var je))
        {
            return je.TryGetInt64(out value);
        }

        if (jv.TryGetValue<long>(out value))
        {
            return true;
        }

        if (jv.TryGetValue<int>(out var i))
        {
            value = i;
            return true;
        }

        if (jv.TryGetValue<short>(out var s))
        {
            value = s;
            return true;
        }

        if (jv.TryGetValue<sbyte>(out var sb))
        {
            value = sb;
            return true;
        }

        if (jv.TryGetValue<byte>(out var b))
        {
            value = b;
            return true;
        }

        if (jv.TryGetValue<ushort>(out var us))
        {
            value = us;
            return true;
        }

        if (jv.TryGetValue<uint>(out var ui))
        {
            value = ui;
            return true;
        }

        if (jv.TryGetValue<ulong>(out var ul) && ul <= long.MaxValue)
        {
            value = (long)ul;
            return true;
        }

        return false;
    }

    private static bool TryGetNonNegativeInt64(JsonNode? node, out long value)
    {
        return TryGetInt64(node, out value) && value >= 0;
    }

    private static bool IsValidEnvironmentValue(JsonNode? node)
    {
        if (node is not JsonValue jv)
        {
            return false;
        }

        var kind = jv.GetValueKind();
        return kind switch
        {
            JsonValueKind.String => IsTextValue(jv),
            JsonValueKind.True => true,
            JsonValueKind.False => true,
            JsonValueKind.Number => IsFiniteNumber(jv),
            _ => false
        };
    }

    private static bool IsFiniteNumber(JsonValue jv)
    {
        if (jv.TryGetValue<double>(out var d))
        {
            return !double.IsNaN(d) && !double.IsInfinity(d);
        }

        if (jv.TryGetValue<float>(out var f))
        {
            return !float.IsNaN(f) && !float.IsInfinity(f);
        }

        return true;
    }

    private static bool IsUniqueStringList(JsonNode? node, out HashSet<string> values)
    {
        values = new HashSet<string>(StringComparer.Ordinal);
        if (node is not JsonArray arr)
        {
            return false;
        }

        foreach (var item in arr)
        {
            if (!TryGetString(item, out var s) || string.IsNullOrWhiteSpace(s) || !values.Add(s))
            {
                return false;
            }
        }

        return true;
    }

    private static bool IsTextList(JsonNode? node)
    {
        if (node is not JsonArray arr)
        {
            return false;
        }

        foreach (var item in arr)
        {
            if (!IsTextValue(item))
            {
                return false;
            }
        }

        return true;
    }

    private static bool ArrayContainsString(JsonArray arr, string target)
    {
        foreach (var item in arr)
        {
            if (TryGetString(item, out var s) && s == target)
            {
                return true;
            }
        }

        return false;
    }

    private static void Require(bool condition, string code, int status = 422)
    {
        if (!condition)
        {
            throw new WorkRecordFault(status, code);
        }
    }
}
