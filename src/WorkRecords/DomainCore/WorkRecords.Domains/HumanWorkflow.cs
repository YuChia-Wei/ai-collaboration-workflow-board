using System;
using System.Collections.Generic;
using System.Diagnostics.CodeAnalysis;
using System.Security.Cryptography;
using System.Text;
using System.Text.Encodings.Web;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;

namespace WorkRecords.Domains;

public static class HumanWorkflow
{
    private const string Profile = "framework-board/1";
    private const int MaxCommandBytes = 300_000;
    private const int MaxMetadataBytes = 64_000;
    private const int MaxDocumentContentBytes = 256_000;
    private const int MaxLogTextBytes = 32_000;
    private const int MaxOperationIdLength = 160;
    private const int MaxWorkItems = 30;

    private static readonly Regex IdPattern = new(
        @"\A[A-Za-z0-9][A-Za-z0-9._-]{0,159}\z",
        RegexOptions.Compiled | RegexOptions.CultureInvariant);

    private static readonly HashSet<string> ForbiddenIds = new(StringComparer.Ordinal)
    {
        "__proto__",
        "constructor",
        "prototype"
    };

    private static readonly HashSet<string> ValidStatuses = new(StringComparer.Ordinal)
    {
        "pending",
        "in_progress",
        "completed",
        "deferred"
    };

    private static readonly HashSet<string> ValidFindingStatuses = new(StringComparer.Ordinal)
    {
        "addressed",
        "no_findings"
    };

    private static readonly HashSet<string> ValidTerminalPhases = new(StringComparer.Ordinal)
    {
        "completed",
        "closed"
    };

    private static readonly HashSet<string> ValidDocumentActions = new(StringComparer.Ordinal)
    {
        "create",
        "revise",
        "rename",
        "archive"
    };

    private static readonly HashSet<string> ValidDocumentRelations = new(StringComparer.Ordinal)
    {
        "erratum",
        "addendum",
        "successor"
    };

    private static readonly HashSet<string> ValidEvidenceOutcomes = new(StringComparer.Ordinal)
    {
        "passed",
        "failed",
        "interrupted",
        "blocked",
        "not_run"
    };

    private static readonly string[] WorkflowRequiredFields =
    {
        "id",
        "title",
        "goal",
        "workflow_kind",
        "owner_skill",
        "authorized_scope",
        "next_step",
        "next_owner"
    };

    private static readonly string[] WorkflowWritableFields =
    {
        "title",
        "goal",
        "workflow_kind",
        "owner_skill",
        "authorized_scope",
        "next_step",
        "next_owner",
        "source",
        "work_items",
        "extensions"
    };

    private static readonly string[] SourceAllowedFields =
    {
        "repo",
        "commit",
        "branch"
    };

    private static readonly string[] AddTaskAllowedFields =
    {
        "id",
        "title",
        "owner_skill",
        "dependencies",
        "extensions"
    };

    private static readonly string[] TransitionAllowedFields =
    {
        "task_id",
        "status",
        "result_summary",
        "finding_status",
        "deferred_reason",
        "resume_condition",
        "next_task_id",
        "workflow_status",
        "workflow_result",
        "workflow_finding_status",
        "next_step",
        "next_owner",
        "evidence_ids"
    };

    private static readonly string[] TransitionTaskFields =
    {
        "status",
        "result_summary",
        "finding_status",
        "deferred_reason",
        "resume_condition",
        "evidence_ids"
    };

    private static readonly string[] DocumentAllowedFields =
    {
        "id",
        "action",
        "name",
        "content",
        "required",
        "final",
        "relation"
    };

    private static readonly string[] LogAllowedFields =
    {
        "text"
    };

    private static readonly string[] HandoffAllowedFields =
    {
        "next_step",
        "next_owner",
        "blockers",
        "failures",
        "limitations"
    };

    private static readonly string[] EvidenceAllowedFields =
    {
        "id",
        "command",
        "result",
        "source_commit",
        "outcome",
        "environment"
    };

    public static JsonObject Apply(JsonObject? existing, JsonObject command, string principal, string now)
    {
        _ = principal;
        Demand(command is not null, "invalid_command");
        Demand(!string.IsNullOrWhiteSpace(now), "invalid_time");
        Demand(Utf8JsonBytes(command) <= MaxCommandBytes, "command_too_large", 413);

        if (!(command.TryGetPropertyValue("service_contract_version", out var contractVersionNode)
            && TryGetString(contractVersionNode, out var contractVersion)
            && string.Equals(contractVersion, Profile, StringComparison.Ordinal)))
            throw new WorkRecordFault(400, "invalid_profile");

        if (!(command.TryGetPropertyValue("workflow_id", out var workflowIdNode)
            && TryGetString(workflowIdNode, out var workflowId)
            && IdOk(workflowId)))
            throw new WorkRecordFault(400, "invalid_workflow_id");

        if (!(command.TryGetPropertyValue("operation_id", out var operationIdNode)
            && TryGetString(operationIdNode, out var operationId)
            && !string.IsNullOrWhiteSpace(operationId)
            && operationId.Length <= MaxOperationIdLength))
            throw new WorkRecordFault(400, "invalid_operation_id");

        if (!(command.TryGetPropertyValue("expected_revision", out var expectedRevisionNode)
            && TryGetNonNegativeInt64(expectedRevisionNode, out var expectedRevision)))
            throw new WorkRecordFault(400, "invalid_expected_revision");

        if (!(command.TryGetPropertyValue("type", out var typeNode)
            && TryGetString(typeNode, out var type)
            && !string.IsNullOrWhiteSpace(type)))
            throw new WorkRecordFault(400, "invalid_command");

        if (!(command.TryGetPropertyValue("payload", out var payloadNode)
            && payloadNode is JsonObject p))
            throw new WorkRecordFault(400, "invalid_payload");

        JsonObject? w = existing is not null ? (JsonObject)existing.DeepClone() : null;

        if (string.Equals(type, "create_workflow", StringComparison.Ordinal))
        {
            Demand(w is null, "workflow_exists", 409);
            Demand(expectedRevision == 0, "revision_conflict", 409);
            AssertKeys(p, WorkflowWritableFields);

            if (p.TryGetPropertyValue("source", out var createSourceNode) && createSourceNode is not null)
            {
                ValidateSource(createSourceNode);
            }

            if (p.TryGetPropertyValue("work_items", out var createWorkItemsNode) && createWorkItemsNode is not null)
            {
                ValidateWorkItems(createWorkItemsNode);
            }

            if (p.TryGetPropertyValue("extensions", out var createExtensionsNode) && createExtensionsNode is not null)
            {
                Demand(createExtensionsNode is JsonObject, "invalid_extensions");
            }

            w = new JsonObject
            {
                ["id"] = workflowId,
                ["workflow_id"] = workflowId,
                ["schema_version"] = "1.0",
                ["service_contract_version"] = Profile,
                ["execution_kind"] = "human",
                ["lifecycle_contract"] = "1.0",
                ["record_mode"] = "board",
                ["namespace"] = "personal"
            };

            foreach (var kv in p)
            {
                w[kv.Key] = Clone(kv.Value);
            }

            w["status"] = "pending";
            w["current_phase"] = "planning";
            w["revision"] = 0L;
            w["created_at"] = now;
            w["updated_at"] = now;
            w["template_source"] = "workflow-board/manual";
            w["template_version"] = "1.0";
            w["entrypoint"] = "overview";
            w["artifact_root"] = null;
            w["source"] = createSourceNode is not null ? Clone(createSourceNode) : new JsonObject();
            w["work_items"] = createWorkItemsNode is not null ? Clone(createWorkItemsNode) : new JsonArray();
            w["extensions"] = createExtensionsNode is not null ? Clone(createExtensionsNode) : new JsonObject();
            w["required_documents"] = new JsonArray();
            w["steps"] = new JsonObject();
            w["documents"] = new JsonObject();
            w["logs"] = new JsonArray();
            w["handoffs"] = new JsonArray();
            w["evidence"] = new JsonObject();
        }
        else
        {
            Demand(w is not null, "workflow_not_found", 404);
            if (w.TryGetPropertyValue("record_mode", out var recordModeNode) && recordModeNode is not null)
            {
                if (TryGetString(recordModeNode, out var recordMode)
                    && string.Equals(recordMode, "source_snapshot", StringComparison.Ordinal))
                {
                    throw new WorkRecordFault(403, "command_not_allowed");
                }

                if (!(TryGetString(recordModeNode, out var boardMode)
                    && string.Equals(boardMode, "board", StringComparison.Ordinal)))
                    throw new WorkRecordFault(400, "invalid_profile");
            }

            if (!(w.TryGetPropertyValue("id", out var existingIdNode)
                && TryGetString(existingIdNode, out var existingId)
                && string.Equals(existingId, workflowId, StringComparison.Ordinal)))
                throw new WorkRecordFault(404, "workflow_not_found");

            if (!(w.TryGetPropertyValue("revision", out var currentRevisionNode)
                && TryGetNonNegativeInt64(currentRevisionNode, out var currentRevision)))
                throw new WorkRecordFault(400, "invalid_revision");

            Demand(currentRevision == expectedRevision, "revision_conflict", 409);
        }

        if (!(w.TryGetPropertyValue("revision", out var beforeNode)
            && TryGetNonNegativeInt64(beforeNode, out var before)))
            throw new WorkRecordFault(400, "invalid_revision");

        if (string.Equals(type, "update_workflow", StringComparison.Ordinal))
        {
            AssertKeys(p, WorkflowWritableFields);
            if (p.TryGetPropertyValue("source", out var updateSourceNode) && updateSourceNode is not null)
            {
                ValidateSource(updateSourceNode);
            }

            if (p.TryGetPropertyValue("extensions", out var updateExtensionsNode) && updateExtensionsNode is not null)
            {
                Demand(updateExtensionsNode is JsonObject, "invalid_extensions");
            }

            if (p.TryGetPropertyValue("work_items", out var updateWorkItemsNode) && updateWorkItemsNode is not null)
            {
                ValidateWorkItems(updateWorkItemsNode);
            }

            foreach (var kv in p)
            {
                w[kv.Key] = Clone(kv.Value);
            }
        }
        else if (string.Equals(type, "add_task", StringComparison.Ordinal))
        {
            AssertKeys(p, AddTaskAllowedFields);
            var steps = GetOrCreateObject(w, "steps");

            if (!(p.TryGetPropertyValue("id", out var taskIdNode)
                && TryGetString(taskIdNode, out var taskId)
                && IdOk(taskId)
                && !steps.ContainsKey(taskId)
                && p.TryGetPropertyValue("title", out var taskTitleNode)
                && IsNonEmpty(taskTitleNode)
                && p.TryGetPropertyValue("owner_skill", out var taskOwnerSkillNode)
                && IsNonEmpty(taskOwnerSkillNode)))
                throw new WorkRecordFault(400, "invalid_task");

            var dependencies = new JsonArray();
            if (p.TryGetPropertyValue("dependencies", out var depsNode) && depsNode is not null)
            {
                Demand(IsTextList(depsNode), "invalid_dependency");
                var depList = (JsonArray)depsNode;
                foreach (var depItem in depList)
                {
                    if (!(TryGetString(depItem, out var depId)
                        && !string.Equals(depId, taskId, StringComparison.Ordinal)
                        && steps.ContainsKey(depId)))
                        throw new WorkRecordFault(400, "invalid_dependency");
                    dependencies.Add(depId);
                }
            }

            JsonObject taskExtensions = new();
            if (p.TryGetPropertyValue("extensions", out var taskExtNode) && taskExtNode is not null)
            {
                Demand(taskExtNode is JsonObject, "invalid_extensions");
                taskExtensions = (JsonObject)taskExtNode.DeepClone();
            }

            Demand(!string.Equals(GetStringOrNull(w, "status"), "completed", StringComparison.Ordinal), "terminal_workflow");

            var task = new JsonObject
            {
                ["id"] = taskId,
                ["title"] = Clone(taskTitleNode),
                ["owner_skill"] = Clone(taskOwnerSkillNode),
                ["task_id"] = taskId,
                ["workflow_id"] = GetStringOrNull(w, "id"),
                ["schema_version"] = "1.0",
                ["status"] = "pending",
                ["order"] = steps.Count + 1,
                ["created_at"] = now,
                ["updated_at"] = now,
                ["template_source"] = "workflow-board/manual-task",
                ["template_version"] = "1.0",
                ["execution_kind"] = "human",
                ["model"] = null,
                ["reasoning_effort"] = null,
                ["result_summary"] = null,
                ["finding_status"] = "open",
                ["evidence_ids"] = new JsonArray(),
                ["dependencies"] = dependencies,
                ["extensions"] = taskExtensions
            };

            steps[taskId] = task;
        }
        else if (string.Equals(type, "transition", StringComparison.Ordinal))
        {
            AssertKeys(p, TransitionAllowedFields);
            Demand(!string.Equals(GetStringOrNull(w, "status"), "completed", StringComparison.Ordinal), "terminal_workflow");
            var steps = GetOrCreateObject(w, "steps");

            if (p.TryGetPropertyValue("task_id", out var taskIdNode) && taskIdNode is not null)
            {
                if (!(TryGetString(taskIdNode, out var taskId)
                    && IdOk(taskId)
                    && steps.TryGetPropertyValue(taskId, out var taskNode)
                    && taskNode is JsonObject task))
                    throw new WorkRecordFault(400, "task_not_found");

                Demand(!string.Equals(GetStringOrNull(task, "status"), "completed", StringComparison.Ordinal), "terminal_task");

                if (!(p.TryGetPropertyValue("status", out var statusNode)
                    && TryGetString(statusNode, out var newStatus)
                    && ValidStatuses.Contains(newStatus)))
                    throw new WorkRecordFault(400, "invalid_status");

                foreach (var key in TransitionTaskFields)
                {
                    if (p.TryGetPropertyValue(key, out var val))
                    {
                        task[key] = Clone(val);
                    }
                }

                task["updated_at"] = now;

                if (string.Equals(newStatus, "in_progress", StringComparison.Ordinal))
                {
                    Demand(DependenciesCompleted(task, steps), "unmet_dependencies");
                    w["status"] = "in_progress";
                    w["current_phase"] = "execution";
                }
            }

            if (p.TryGetPropertyValue("next_task_id", out var nextTaskIdNode) && nextTaskIdNode is not null)
            {
                if (!(TryGetString(nextTaskIdNode, out var nextTaskId)
                    && IdOk(nextTaskId)
                    && steps.TryGetPropertyValue(nextTaskId, out var nextTaskNode)
                    && nextTaskNode is JsonObject nextTask))
                    throw new WorkRecordFault(400, "invalid_next_task");

                var nextCurrentStatus = GetStringOrNull(nextTask, "status");
                Demand(
                    string.Equals(nextCurrentStatus, "pending", StringComparison.Ordinal)
                    || string.Equals(nextCurrentStatus, "deferred", StringComparison.Ordinal),
                    "invalid_next_task");

                Demand(DependenciesCompleted(nextTask, steps), "unmet_dependencies");

                nextTask["status"] = "in_progress";
                nextTask["updated_at"] = now;
                w["status"] = "in_progress";
                w["current_phase"] = "execution";
            }

            if (p.TryGetPropertyValue("workflow_status", out var workflowStatusNode) && workflowStatusNode is not null)
            {
                if (!(TryGetString(workflowStatusNode, out var workflowStatus)
                    && ValidStatuses.Contains(workflowStatus)))
                    throw new WorkRecordFault(400, "invalid_status");

                w["status"] = workflowStatus;
                w["current_phase"] = workflowStatus switch
                {
                    "completed" => "completed",
                    "in_progress" => "execution",
                    "deferred" => "deferred",
                    _ => "planning"
                };
            }

            if (p.TryGetPropertyValue("next_step", out var nextStepVal))
            {
                w["next_step"] = Clone(nextStepVal);
            }

            if (p.TryGetPropertyValue("next_owner", out var nextOwnerVal))
            {
                w["next_owner"] = Clone(nextOwnerVal);
            }

            if (p.TryGetPropertyValue("workflow_result", out var workflowResultVal))
            {
                w["result_summary"] = Clone(workflowResultVal);
            }

            if (p.TryGetPropertyValue("workflow_finding_status", out var workflowFindingStatusVal))
            {
                w["finding_status"] = Clone(workflowFindingStatusVal);
            }

            if (string.Equals(GetStringOrNull(w, "status"), "deferred", StringComparison.Ordinal))
            {
                w["deferred_reason"] = p.TryGetPropertyValue("deferred_reason", out var drVal) ? Clone(drVal) : null;
                w["resume_condition"] = p.TryGetPropertyValue("resume_condition", out var rcVal) ? Clone(rcVal) : null;
            }
        }
        else if (string.Equals(type, "document", StringComparison.Ordinal))
        {
            AssertKeys(p, DocumentAllowedFields);
            if (!(p.TryGetPropertyValue("id", out var docIdNode)
                && TryGetString(docIdNode, out var docId)
                && IdOk(docId)
                && p.TryGetPropertyValue("action", out var actionNode)
                && TryGetString(actionNode, out var action)
                && ValidDocumentActions.Contains(action)))
                throw new WorkRecordFault(400, "invalid_document_action");

            var documents = GetOrCreateObject(w, "documents");
            var requiredDocuments = GetOrCreateArray(w, "required_documents");

            JsonObject? doc = documents.TryGetPropertyValue(docId, out var existingDocNode)
                ? existingDocNode as JsonObject
                : null;

            if (string.Equals(action, "create", StringComparison.Ordinal))
            {
                Demand(doc is null, "document_exists");

                string docName = docId;
                if (p.TryGetPropertyValue("name", out var createNameNode) && createNameNode is not null)
                {
                    if (!(TryGetString(createNameNode, out var createName)))
                        throw new WorkRecordFault(400, "missing_name");
                    if (createName.Length > 0)
                    {
                        docName = createName;
                    }
                }

                bool isRequired = p.TryGetPropertyValue("required", out var reqNode) && ToJsBoolean(reqNode);

                doc = new JsonObject
                {
                    ["id"] = docId,
                    ["name"] = docName,
                    ["kind"] = "markdown",
                    ["required"] = isRequired,
                    ["deleted"] = false,
                    ["created_at"] = now,
                    ["revisions"] = new JsonArray()
                };

                documents[docId] = doc;
                if (isRequired)
                {
                    requiredDocuments.Add(docId);
                }
            }
            else
            {
                Demand(doc is not null && !GetBool(doc, "deleted"), "document_not_found");
            }

            if (string.Equals(action, "archive", StringComparison.Ordinal))
            {
                Demand(!ArrayContainsString(requiredDocuments, docId), "required_document_archive_forbidden");
                doc["deleted"] = true;
                doc["deleted_at"] = now;
            }

            if (string.Equals(action, "rename", StringComparison.Ordinal))
            {
                if (!(p.TryGetPropertyValue("name", out var renameNode)
                    && IsNonEmpty(renameNode)
                    && TryGetString(renameNode, out var newName)))
                    throw new WorkRecordFault(400, "missing_name");
                doc["name"] = newName;
            }

            if (string.Equals(action, "create", StringComparison.Ordinal)
                || string.Equals(action, "revise", StringComparison.Ordinal))
            {
                if (!(p.TryGetPropertyValue("content", out var contentNode)
                    && TryGetString(contentNode, out var content)))
                    throw new WorkRecordFault(400, "missing_content");

                Demand(Encoding.UTF8.GetByteCount(content) <= MaxDocumentContentBytes, "document_too_large", 413);

                var revisions = GetOrCreateArray(doc, "revisions");
                if (revisions.Count > 0
                    && revisions[revisions.Count - 1] is JsonObject lastRevision
                    && GetBool(lastRevision, "final"))
                {
                    if (!(p.TryGetPropertyValue("relation", out var relCheckNode)
                        && TryGetString(relCheckNode, out var relCheck)
                        && ValidDocumentRelations.Contains(relCheck)))
                        throw new WorkRecordFault(400, "final_requires_successor");
                }

                bool isFinal = p.TryGetPropertyValue("final", out var finalNode) && ToJsBoolean(finalNode);
                JsonNode? relationValue = null;
                if (p.TryGetPropertyValue("relation", out var relationNode) && IsTruthy(relationNode))
                {
                    relationValue = Clone(relationNode);
                }

                var revision = new JsonObject
                {
                    ["document_id"] = docId,
                    ["revision"] = revisions.Count + 1,
                    ["hash"] = Sha256Hex(content),
                    ["final"] = isFinal,
                    ["relation"] = relationValue,
                    ["created_at"] = now,
                    ["content"] = content
                };

                revisions.Add(revision);
            }

            doc["updated_at"] = now;
        }
        else if (string.Equals(type, "log", StringComparison.Ordinal))
        {
            AssertKeys(p, LogAllowedFields);
            if (!(p.TryGetPropertyValue("text", out var textNode)
                && IsNonEmpty(textNode)
                && TryGetString(textNode, out var text)
                && Encoding.UTF8.GetByteCount(text) <= MaxLogTextBytes))
                throw new WorkRecordFault(400, "invalid_log");

            var logs = GetOrCreateArray(w, "logs");
            logs.Add(new JsonObject
            {
                ["id"] = operationId,
                ["text"] = text,
                ["at"] = now
            });
        }
        else if (string.Equals(type, "handoff", StringComparison.Ordinal))
        {
            AssertKeys(p, HandoffAllowedFields);
            if (!(p.TryGetPropertyValue("next_step", out var nextStepNode)
                && IsNonEmpty(nextStepNode)
                && TryGetString(nextStepNode, out var nextStep)
                && p.TryGetPropertyValue("next_owner", out var nextOwnerNode)
                && IsNonEmpty(nextOwnerNode)
                && TryGetString(nextOwnerNode, out var nextOwner)
                && p.TryGetPropertyValue("blockers", out var blockersNode)
                && IsTextList(blockersNode)
                && p.TryGetPropertyValue("failures", out var failuresNode)
                && IsTextList(failuresNode)
                && p.TryGetPropertyValue("limitations", out var limitationsNode)
                && IsTextList(limitationsNode)))
                throw new WorkRecordFault(400, "invalid_handoff");

            w["next_step"] = nextStep;
            w["next_owner"] = nextOwner;

            var handoffs = GetOrCreateArray(w, "handoffs");
            handoffs.Add(new JsonObject
            {
                ["id"] = operationId,
                ["next_step"] = nextStep,
                ["next_owner"] = nextOwner,
                ["blockers"] = Clone(blockersNode),
                ["failures"] = Clone(failuresNode),
                ["limitations"] = Clone(limitationsNode),
                ["at"] = now
            });
        }
        else if (string.Equals(type, "evidence", StringComparison.Ordinal))
        {
            AssertKeys(p, EvidenceAllowedFields);
            var evidenceMap = GetOrCreateObject(w, "evidence");

            if (!(p.TryGetPropertyValue("id", out var evidenceIdNode)
                && TryGetString(evidenceIdNode, out var evidenceId)
                && IdOk(evidenceId)
                && !evidenceMap.ContainsKey(evidenceId)
                && p.TryGetPropertyValue("command", out var cmdNode)
                && IsNonEmpty(cmdNode)
                && p.TryGetPropertyValue("result", out var resultNode)
                && IsNonEmpty(resultNode)
                && p.TryGetPropertyValue("outcome", out var outcomeNode)
                && TryGetString(outcomeNode, out var outcome)
                && ValidEvidenceOutcomes.Contains(outcome)
                && p.TryGetPropertyValue("environment", out var envNode)
                && envNode is JsonObject))
                throw new WorkRecordFault(400, "invalid_evidence");

            var evidence = new JsonObject();
            foreach (var kv in p)
            {
                evidence[kv.Key] = Clone(kv.Value);
            }

            evidence["observed_at"] = now;
            evidenceMap[evidenceId] = evidence;
        }
        else if (!string.Equals(type, "create_workflow", StringComparison.Ordinal))
        {
            throw new WorkRecordFault(403, "command_not_allowed");
        }

        w["revision"] = before + 1;
        w["updated_at"] = now;
        ValidateBoard(w);
        return w;
    }

    private static void ValidateBoard(JsonObject w)
    {
        foreach (var field in WorkflowRequiredFields)
        {
            if (!(w.TryGetPropertyValue(field, out var val) && IsNonEmpty(val)))
                throw new WorkRecordFault(400, "missing_workflow_fields");
        }

        var workflowId = GetStringOrNull(w, "id");
        Demand(workflowId is not null && IdOk(workflowId), "missing_workflow_fields");

        Demand(
            string.Equals(GetStringOrNull(w, "service_contract_version"), Profile, StringComparison.Ordinal)
            && string.Equals(GetStringOrNull(w, "execution_kind"), "human", StringComparison.Ordinal)
            && string.Equals(GetStringOrNull(w, "lifecycle_contract"), "1.0", StringComparison.Ordinal),
            "invalid_profile");

        if (w.TryGetPropertyValue("record_mode", out var recordModeNode) && recordModeNode is not null)
        {
            if (!(TryGetString(recordModeNode, out var recordMode)
                && string.Equals(recordMode, "board", StringComparison.Ordinal)))
                throw new WorkRecordFault(400, "invalid_profile");
        }

        if (w.TryGetPropertyValue("namespace", out var namespaceNode) && namespaceNode is not null)
        {
            if (!(TryGetString(namespaceNode, out var ns)
                && string.Equals(ns, "personal", StringComparison.Ordinal)))
                throw new WorkRecordFault(400, "invalid_profile");
        }

        var status = GetStringOrNull(w, "status");
        Demand(status is not null && ValidStatuses.Contains(status), "invalid_status");

        var steps = GetOrCreateObject(w, "steps");
        var documents = GetOrCreateObject(w, "documents");
        var evidence = GetOrCreateObject(w, "evidence");
        var logs = GetOrCreateArray(w, "logs");
        var handoffs = GetOrCreateArray(w, "handoffs");
        var requiredDocuments = GetOrCreateArray(w, "required_documents");

        int activeCount = 0;
        bool allTasksCompleted = true;

        foreach (var kv in steps)
        {
            if (!(kv.Value is JsonObject task))
                throw new WorkRecordFault(400, "invalid_task");

            var taskId = GetStringOrNull(task, "id");
            var taskWorkflowId = GetStringOrNull(task, "workflow_id");
            var taskStatus = GetStringOrNull(task, "status");

            if (!(taskId is not null
                && IdOk(taskId)
                && string.Equals(taskWorkflowId, workflowId, StringComparison.Ordinal)
                && task.TryGetPropertyValue("title", out var taskTitleNode)
                && IsNonEmpty(taskTitleNode)
                && task.TryGetPropertyValue("owner_skill", out var taskOwnerNode)
                && IsNonEmpty(taskOwnerNode)
                && taskStatus is not null
                && ValidStatuses.Contains(taskStatus)))
                throw new WorkRecordFault(400, "invalid_task");

            if (!(task.TryGetPropertyValue("evidence_ids", out var evIdsNode)
                && evIdsNode is JsonArray evidenceIds
                && IsTextList(evidenceIds)
                && AllEvidenceExist(evidenceIds, evidence)))
                throw new WorkRecordFault(400, "invalid_evidence_reference");

            if (string.Equals(taskStatus, "completed", StringComparison.Ordinal))
            {
                Demand(IsTaskResultOk(task), "missing_task_result");
            }
            else
            {
                allTasksCompleted = false;
            }

            if (string.Equals(taskStatus, "deferred", StringComparison.Ordinal))
            {
                if (!(task.TryGetPropertyValue("deferred_reason", out var taskDr)
                    && IsNonEmpty(taskDr)
                    && task.TryGetPropertyValue("resume_condition", out var taskRc)
                    && IsNonEmpty(taskRc)))
                    throw new WorkRecordFault(400, "missing_deferred_context");
            }

            if (string.Equals(taskStatus, "in_progress", StringComparison.Ordinal))
            {
                activeCount++;
            }
        }

        if (string.Equals(status, "in_progress", StringComparison.Ordinal))
        {
            Demand(activeCount == 1, "exactly_one_active_task");
        }
        else
        {
            Demand(activeCount == 0, "inactive_workflow_has_active_task");
        }

        if (string.Equals(status, "deferred", StringComparison.Ordinal))
        {
            if (!(w.TryGetPropertyValue("deferred_reason", out var wfDr)
                && IsNonEmpty(wfDr)
                && w.TryGetPropertyValue("resume_condition", out var wfRc)
                && IsNonEmpty(wfRc)))
                throw new WorkRecordFault(400, "missing_deferred_context");
        }

        if (string.Equals(status, "completed", StringComparison.Ordinal))
        {
            Demand(steps.Count > 0 && allTasksCompleted, "incomplete_tasks");

            var phase = GetStringOrNull(w, "current_phase");
            Demand(phase is not null && ValidTerminalPhases.Contains(phase), "invalid_terminal_phase");

            var findingStatus = GetStringOrNull(w, "finding_status");
            if (!(w.TryGetPropertyValue("result_summary", out var wfResultNode)
                && IsNonEmpty(wfResultNode)
                && findingStatus is not null
                && ValidFindingStatuses.Contains(findingStatus)))
                throw new WorkRecordFault(400, "missing_workflow_result");

            foreach (var reqDocItem in requiredDocuments)
            {
                if (!(TryGetString(reqDocItem, out var reqDocId)
                    && documents.TryGetPropertyValue(reqDocId, out var reqDocNode)
                    && reqDocNode is JsonObject reqDoc
                    && !GetBool(reqDoc, "deleted")))
                    throw new WorkRecordFault(400, "missing_required_documents");
            }
        }

        var metadata = new JsonObject();
        foreach (var kv in w)
        {
            metadata[kv.Key] = kv.Key switch
            {
                "steps" or "documents" or "evidence" => new JsonObject(),
                "logs" or "handoffs" => new JsonArray(),
                _ => Clone(kv.Value)
            };
        }

        Demand(Utf8JsonBytes(metadata) <= MaxMetadataBytes, "metadata_too_large", 413);

        foreach (var kv in steps)
        {
            Demand(kv.Value is not null && Utf8JsonBytes(kv.Value) <= MaxMetadataBytes, "task_too_large", 413);
        }

        foreach (var kv in documents)
        {
            if (kv.Value is JsonObject docObj)
            {
                var docMetadata = StripDocumentContent(docObj);
                Demand(Utf8JsonBytes(docMetadata) <= MaxMetadataBytes, "document_metadata_too_large", 413);
            }
        }

        foreach (var kv in evidence)
        {
            Demand(kv.Value is not null && Utf8JsonBytes(kv.Value) <= MaxMetadataBytes, "entry_too_large", 413);
        }

        foreach (var logItem in logs)
        {
            Demand(logItem is not null && Utf8JsonBytes(logItem) <= MaxMetadataBytes, "entry_too_large", 413);
        }

        foreach (var handoffItem in handoffs)
        {
            Demand(handoffItem is not null && Utf8JsonBytes(handoffItem) <= MaxMetadataBytes, "entry_too_large", 413);
        }
    }

    private static JsonObject StripDocumentContent(JsonObject doc)
    {
        var docMeta = new JsonObject();
        foreach (var kv in doc)
        {
            if (string.Equals(kv.Key, "revisions", StringComparison.Ordinal) && kv.Value is JsonArray revisions)
            {
                var revisionsMeta = new JsonArray();
                foreach (var revItem in revisions)
                {
                    if (revItem is JsonObject revObj)
                    {
                        var revMeta = new JsonObject();
                        foreach (var rkv in revObj)
                        {
                            if (!string.Equals(rkv.Key, "content", StringComparison.Ordinal))
                            {
                                revMeta[rkv.Key] = Clone(rkv.Value);
                            }
                        }

                        revisionsMeta.Add(revMeta);
                    }
                    else
                    {
                        revisionsMeta.Add(Clone(revItem));
                    }
                }

                docMeta["revisions"] = revisionsMeta;
            }
            else
            {
                docMeta[kv.Key] = Clone(kv.Value);
            }
        }

        return docMeta;
    }

    private static void ValidateSource(JsonNode sourceNode)
    {
        if (!(sourceNode is JsonObject source))
            throw new WorkRecordFault(400, "invalid_source");
        AssertKeys(source, SourceAllowedFields);

        foreach (var key in SourceAllowedFields)
        {
            if (source.TryGetPropertyValue(key, out var val) && val is not null)
            {
                Demand(TryGetString(val, out _), "invalid_source");
            }
        }

        if (source.TryGetPropertyValue("repo", out var repoNode)
            && TryGetString(repoNode, out var repo)
            && repo.Length > 0)
        {
            if (!(Uri.TryCreate(repo, UriKind.Absolute, out var uri)
                && string.Equals(uri.Scheme, Uri.UriSchemeHttps, StringComparison.OrdinalIgnoreCase)
                && !string.IsNullOrEmpty(uri.Host)
                && string.IsNullOrEmpty(uri.UserInfo)))
                throw new WorkRecordFault(400, "invalid_source");
        }
    }

    private static void ValidateWorkItems(JsonNode workItemsNode)
    {
        if (!(workItemsNode is JsonArray arr && arr.Count <= MaxWorkItems))
            throw new WorkRecordFault(400, "invalid_work_items");
        foreach (var item in arr)
        {
            if (!(item is JsonObject obj
                && obj.TryGetPropertyValue("url", out var urlNode)
                && IsNonEmpty(urlNode)
                && TryGetString(urlNode, out var url)
                && url.StartsWith("https://", StringComparison.Ordinal)))
                throw new WorkRecordFault(400, "invalid_work_items");
        }
    }

    private static bool DependenciesCompleted(JsonObject task, JsonObject steps)
    {
        if (!task.TryGetPropertyValue("dependencies", out var depsNode) || depsNode is null)
        {
            return true;
        }

        if (depsNode is not JsonArray deps)
        {
            return false;
        }

        foreach (var depItem in deps)
        {
            if (!TryGetString(depItem, out var depId)
                || !steps.TryGetPropertyValue(depId, out var depTaskNode)
                || depTaskNode is not JsonObject depTask
                || !string.Equals(GetStringOrNull(depTask, "status"), "completed", StringComparison.Ordinal))
            {
                return false;
            }
        }

        return true;
    }

    private static bool IsTaskResultOk(JsonObject task)
    {
        var findingStatus = GetStringOrNull(task, "finding_status");
        return task.TryGetPropertyValue("result_summary", out var resultNode)
            && IsNonEmpty(resultNode)
            && findingStatus is not null
            && ValidFindingStatuses.Contains(findingStatus);
    }

    private static bool AllEvidenceExist(JsonArray evidenceIds, JsonObject evidence)
    {
        foreach (var item in evidenceIds)
        {
            if (!TryGetString(item, out var id) || !evidence.ContainsKey(id))
            {
                return false;
            }
        }

        return true;
    }

    private static bool ArrayContainsString(JsonArray array, string target)
    {
        foreach (var item in array)
        {
            if (TryGetString(item, out var s) && string.Equals(s, target, StringComparison.Ordinal))
            {
                return true;
            }
        }

        return false;
    }

    private static void AssertKeys(JsonObject obj, string[] allowed)
    {
        foreach (var kv in obj)
        {
            bool found = false;
            for (int i = 0; i < allowed.Length; i++)
            {
                if (string.Equals(kv.Key, allowed[i], StringComparison.Ordinal))
                {
                    found = true;
                    break;
                }
            }

            Demand(found, "invalid_fields");
        }
    }

    private static bool IdOk(string value) =>
        !string.IsNullOrWhiteSpace(value)
        && IdPattern.IsMatch(value)
        && !ForbiddenIds.Contains(value);

    private static bool IsNonEmpty(JsonNode? node) =>
        TryGetString(node, out var s) && !string.IsNullOrWhiteSpace(s);

    private static bool IsTextList(JsonNode? node)
    {
        if (node is not JsonArray arr)
        {
            return false;
        }

        foreach (var item in arr)
        {
            if (!IsNonEmpty(item))
            {
                return false;
            }
        }

        return true;
    }

    private static bool TryGetString(JsonNode? node, out string value)
    {
        if (node is JsonValue jv
            && jv.GetValueKind() == JsonValueKind.String
            && jv.TryGetValue<string>(out var s)
            && s is not null)
        {
            value = s;
            return true;
        }

        value = string.Empty;
        return false;
    }

    private static string? GetStringOrNull(JsonObject obj, string key) =>
        obj.TryGetPropertyValue(key, out var node) && TryGetString(node, out var value) ? value : null;

    private static bool GetBool(JsonObject obj, string key) =>
        obj.TryGetPropertyValue(key, out var node) && ToJsBoolean(node);

    private static bool IsTruthy(JsonNode? node) => ToJsBoolean(node);

    private static bool ToJsBoolean(JsonNode? node)
    {
        if (node is null)
        {
            return false;
        }

        if (node is JsonObject || node is JsonArray)
        {
            return true;
        }

        if (node is JsonValue jv)
        {
            switch (jv.GetValueKind())
            {
                case JsonValueKind.True:
                    return true;
                case JsonValueKind.False:
                case JsonValueKind.Null:
                case JsonValueKind.Undefined:
                    return false;
                case JsonValueKind.String:
                    return TryGetString(jv, out var s) && s.Length > 0;
                case JsonValueKind.Number:
                    return TryGetDouble(jv, out var d) && !double.IsNaN(d) && d != 0d;
            }
        }

        return false;
    }

    private static bool TryGetDouble(JsonValue jv, out double value)
    {
        if (jv.TryGetValue<JsonElement>(out var el) && el.ValueKind == JsonValueKind.Number)
        {
            return el.TryGetDouble(out value);
        }

        if (jv.TryGetValue<double>(out var d))
        {
            value = d;
            return true;
        }

        if (jv.TryGetValue<float>(out var f))
        {
            value = f;
            return true;
        }

        if (jv.TryGetValue<decimal>(out var dec))
        {
            value = (double)dec;
            return true;
        }

        if (jv.TryGetValue<long>(out var l))
        {
            value = l;
            return true;
        }

        if (jv.TryGetValue<int>(out var i))
        {
            value = i;
            return true;
        }

        if (jv.TryGetValue<ulong>(out var ul))
        {
            value = ul;
            return true;
        }

        if (jv.TryGetValue<uint>(out var ui))
        {
            value = ui;
            return true;
        }

        if (jv.TryGetValue<short>(out var sh))
        {
            value = sh;
            return true;
        }

        if (jv.TryGetValue<ushort>(out var ush))
        {
            value = ush;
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

        value = 0d;
        return false;
    }

    private static bool TryGetNonNegativeInt64(JsonNode? node, out long value)
    {
        if (node is not JsonValue jv || jv.GetValueKind() != JsonValueKind.Number)
        {
            value = 0;
            return false;
        }

        if (jv.TryGetValue<JsonElement>(out var el))
        {
            if (el.ValueKind == JsonValueKind.Number && el.TryGetInt64(out var elVal) && elVal >= 0)
            {
                value = elVal;
                return true;
            }

            value = 0;
            return false;
        }

        if (jv.TryGetValue<long>(out var l) && l >= 0)
        {
            value = l;
            return true;
        }

        if (jv.TryGetValue<int>(out var i) && i >= 0)
        {
            value = i;
            return true;
        }

        if (jv.TryGetValue<short>(out var sh) && sh >= 0)
        {
            value = sh;
            return true;
        }

        if (jv.TryGetValue<sbyte>(out var sb) && sb >= 0)
        {
            value = sb;
            return true;
        }

        if (jv.TryGetValue<byte>(out var b))
        {
            value = b;
            return true;
        }

        if (jv.TryGetValue<ushort>(out var ush))
        {
            value = ush;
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

        if (jv.TryGetValue<decimal>(out var dec)
            && dec >= 0m
            && dec <= long.MaxValue
            && decimal.Truncate(dec) == dec)
        {
            value = (long)dec;
            return true;
        }

        if (jv.TryGetValue<double>(out var dbl)
            && !double.IsNaN(dbl)
            && !double.IsInfinity(dbl)
            && dbl >= 0d
            && dbl <= 9007199254740991d
            && Math.Truncate(dbl) == dbl)
        {
            value = (long)dbl;
            return true;
        }

        value = 0;
        return false;
    }

    private static JsonObject GetOrCreateObject(JsonObject parent, string key)
    {
        if (parent.TryGetPropertyValue(key, out var node) && node is not null)
        {
            Demand(node is JsonObject, "invalid_workflow");
            return (JsonObject)node;
        }

        var created = new JsonObject();
        parent[key] = created;
        return created;
    }

    private static JsonArray GetOrCreateArray(JsonObject parent, string key)
    {
        if (parent.TryGetPropertyValue(key, out var node) && node is not null)
        {
            Demand(node is JsonArray, "invalid_workflow");
            return (JsonArray)node;
        }

        var created = new JsonArray();
        parent[key] = created;
        return created;
    }

    private static JsonNode? Clone(JsonNode? node) => node?.DeepClone();

    private static int Utf8JsonBytes(JsonNode node) =>
        Encoding.UTF8.GetByteCount(RecordJson.Canonical(node));

    private static string Sha256Hex(string content)
    {
        byte[] digest = SHA256.HashData(Encoding.UTF8.GetBytes(content));
        return Convert.ToHexString(digest).ToLowerInvariant();
    }

    private static void Demand([DoesNotReturnIf(false)] bool condition, string code, int status = 400)
    {
        if (!condition)
        {
            throw new WorkRecordFault(status, code);
        }
    }
}
