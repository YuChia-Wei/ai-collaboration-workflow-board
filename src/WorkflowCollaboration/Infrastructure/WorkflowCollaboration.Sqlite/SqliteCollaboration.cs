using System.Globalization;
using System.Text.Json;
using System.Text.Json.Nodes;
using Microsoft.Data.Sqlite;
using SqliteSupport;
using WorkflowCollaboration.Applications;
using WorkflowCollaboration.Domains;

namespace WorkflowCollaboration.Sqlite;

public sealed partial class SqliteCollaboration : SqliteRepository, ICollaborationStore
{
    private const string Profile = "workflow-board/collaboration/2";
    private const string Store = "local";
    private const string LocalOwner = "local-owner";
    private readonly TimeProvider _clock;
    private readonly ICollaborationProducts _products;

    public SqliteCollaboration(BoardDatabase database, ICollaborationProducts products, TimeProvider? clock = null) : base(database)
    {
        _products = products;
        _clock = clock ?? TimeProvider.System;
    }

    public static void Initialize(BoardDatabase database)
    {
        using var db = database.Open();
        using var cmd = db.CreateCommand();
        cmd.CommandText = """
            CREATE TABLE IF NOT EXISTS collaboration_workflows (
              product_id TEXT NOT NULL, workflow_id TEXT NOT NULL, state TEXT NOT NULL,
              PRIMARY KEY(product_id,workflow_id));
            CREATE TABLE IF NOT EXISTS collaboration_receipts (
              product_id TEXT NOT NULL, operation_id TEXT NOT NULL, receipt TEXT NOT NULL,
              PRIMARY KEY(product_id,operation_id));
            CREATE TABLE IF NOT EXISTS collaboration_events (
              product_id TEXT NOT NULL, workflow_id TEXT NOT NULL, revision INTEGER NOT NULL, event TEXT NOT NULL,
              PRIMARY KEY(product_id,workflow_id,revision));
            CREATE TABLE IF NOT EXISTS collaboration_documents (
              product_id TEXT NOT NULL, workflow_id TEXT NOT NULL, document_id TEXT NOT NULL,
              revision INTEGER NOT NULL, record TEXT NOT NULL, PRIMARY KEY(product_id,workflow_id,document_id,revision));
            CREATE TABLE IF NOT EXISTS collaboration_cursors (
              cursor TEXT PRIMARY KEY, product_id TEXT NOT NULL, descriptor TEXT NOT NULL,
              UNIQUE(product_id,descriptor));
            """;
        cmd.ExecuteNonQuery();
    }

    public JsonObject Command(JsonObject request, CollaborationAccess access)
    {
        Demand(access, "read");
        ValidateRequest(request, "command");
        var name = (string)request["command"]!;
        Demand(access, Capability(name, access.Capabilities));
        var projectCommand = name.StartsWith("project.", StringComparison.Ordinal);
        var reference = (request[projectCommand ? "project_ref" : "workflow_ref"]!).AsObject();
        var project = Scope(reference);
        return Write(request, access, project, reference, projectCommand, planning: false);
    }

    private JsonObject Write(JsonObject request, CollaborationAccess access, Guid project, JsonObject reference,
        bool projectCommand, bool planning)
    {
        var operationId = (string)request["operation_id"]!;
        var expected = request["expected_revision"]!.Deserialize<long>();
        var name = (string)request["command"]!;
        var purpose = planning ? "workflow-board-planning" : projectCommand
            ? "workflow-board-project-command-v2" : "workflow-board-command-v2";
        var authority = new JsonObject { ["owner_id"] = access.Owner, ["actor"] = access.Actor.DeepClone() };
        var digest = CollaborationWire.Digest(CollaborationWire.Canonical(new JsonObject
        {
            ["purpose"] = purpose, ["authority"] = authority, ["command"] = request.DeepClone()
        }));
        using var db = Open();
        using var tx = db.BeginTransaction(deferred: false);
        using var cmd = db.CreateCommand();
        cmd.Transaction = tx;
        cmd.Parameters.AddWithValue("$id", project.ToString());
        cmd.Parameters.AddWithValue("$op", operationId);
        var prior = Object(cmd, "SELECT receipt FROM collaboration_receipts WHERE product_id=$id AND operation_id=$op");
        if (prior is not null)
        {
            if ((string?)prior["request_digest"] != digest)
                throw new CollaborationFault("operation_payload_conflict", "conflict");
            return prior;
        }

        JsonObject receipt;
        if (projectCommand)
        {
            receipt = ProjectChange(tx, request, reference, digest);
        }
        else
        {
            EnsureProduct(cmd);
            var workflowId = (string)reference["workflow_id"]!;
            cmd.Parameters.AddWithValue("$workflow", workflowId);
            var current = Object(cmd, "SELECT state FROM collaboration_workflows WHERE product_id=$id AND workflow_id=$workflow");
            var before = (long?)current?["revision"] ?? 0;
            var at = _clock.GetUtcNow().UtcDateTime.ToString("yyyy-MM-dd'T'HH:mm:ss.fff'Z'", CultureInfo.InvariantCulture);
            receipt = new JsonObject
            {
                ["service_contract_version"] = Profile, ["schema_version"] = "2.0",
                ["workflow_ref"] = reference.DeepClone(), ["operation_id"] = operationId,
                ["request_digest"] = digest, ["actor"] = access.Actor.DeepClone()
            };
            try
            {
                var change = planning
                    ? ApplyPlanning(tx, project, current, request, access, at)
                    : CollaborationWorkflow.Apply(current, request, access.Actor, access.Capabilities, at);
                var revision = (long)change.State["revision"]!;
                var changeEvent = new JsonObject
                {
                    ["service_contract_version"] = Profile, ["schema_version"] = "2.0",
                    ["workflow_ref"] = reference.DeepClone(), ["operation_id"] = operationId,
                    ["revision"] = revision, ["actor"] = access.Actor.DeepClone(), ["occurred_at"] = at,
                    ["name"] = EventName(name), ["effects"] = change.Effects.DeepClone()
                };
                PreserveDocuments(cmd, change);
                cmd.Parameters.AddWithValue("$state", change.State.ToJsonString());
                cmd.Parameters.AddWithValue("$revision", revision);
                cmd.Parameters.AddWithValue("$event", changeEvent.ToJsonString());
                cmd.CommandText = """
                    INSERT INTO collaboration_workflows(product_id,workflow_id,state) VALUES($id,$workflow,$state)
                    ON CONFLICT(product_id,workflow_id) DO UPDATE SET state=excluded.state;
                    """;
                WriteSingleRow(cmd);
                cmd.CommandText = "INSERT INTO collaboration_events VALUES($id,$workflow,$revision,$event)";
                WriteSingleRow(cmd);
                receipt["accepted"] = true;
                receipt["before_revision"] = before;
                receipt["revision"] = revision;
                receipt["accepted_at"] = at;
                receipt["effects"] = change.Effects.DeepClone();
            }
            catch (CollaborationFault fault) when (fault.Category is not ("unavailable" or "unsupported"))
            {
                receipt["accepted"] = false;
                receipt["expected_revision"] = expected;
                receipt["current_revision"] = current?["revision"]?.DeepClone();
                receipt["recorded_at"] = at;
                receipt["failure"] = new JsonObject
                {
                    ["error"] = fault.Code, ["category"] = fault.Category, ["details"] = fault.Details.DeepClone()
                };
            }
        }
        cmd.CommandText = "INSERT INTO collaboration_receipts VALUES($id,$op,$receipt)";
        cmd.Parameters.AddWithValue("$receipt", receipt.ToJsonString());
        WriteSingleRow(cmd);
        tx.Commit();
        return receipt;
    }

    private static void WriteSingleRow(SqliteCommand cmd)
    {
        if (cmd.ExecuteNonQuery() != 1)
            throw new CollaborationFault("storage_unavailable", "unavailable");
    }

    public JsonObject Query(JsonObject request, CollaborationAccess access)
    {
        Demand(access, "read");
        ValidateRequest(request, "query");
        var name = (string)request["query"]!;
        var payload = request["payload"]!.AsObject();
        var reference = (payload["workflow_ref"] ?? payload["project_ref"] ?? payload).AsObject();
        if ((string?)reference["store_id"] != Store || (string?)reference["namespace"] != "personal")
            throw new CollaborationFault("store_mismatch", "forbidden");
        using var db = Open();
        using var tx = db.BeginTransaction(deferred: name is not ("project.list" or "workflow.find" or "workflow.context" or "context.page"));
        if (name == "project.list")
        {
            var list = ProjectList(tx, payload);
            tx.Commit();
            return list;
        }
        var project = Scope(reference);
        if (name == "project.read")
            return ProjectRow(_products.Find(tx, project) ?? throw new CollaborationFault("project_not_found", "not_found"));
        using var cmd = CreateCommand(tx);
        cmd.Parameters.AddWithValue("$id", project.ToString());
        if (name == "project.operation.get")
            return ProjectOperation(cmd, payload);
        EnsureProduct(cmd);
        if (name == "document.read")
        {
            var wanted = payload["document_ref"]!;
            cmd.Parameters.AddWithValue("$workflow", (string)reference["workflow_id"]!);
            cmd.Parameters.AddWithValue("$document", (string)wanted["document_id"]!);
            cmd.Parameters.AddWithValue("$docRev", wanted["revision"]!.Deserialize<long>());
            var document = Object(cmd, "SELECT record FROM collaboration_documents WHERE product_id=$id AND workflow_id=$workflow AND document_id=$document AND revision=$docRev")
                ?? throw new CollaborationFault("revision_not_found","not_found");
            if (!JsonNode.DeepEquals(document["ref"],wanted)) throw new CollaborationFault("document_hash_mismatch","conflict");
            if (CollaborationWire.Digest((string)document["content"]!) != (string)wanted["content_hash"]!)
                throw new CollaborationFault("document_integrity_error","unavailable");
            return document;
        }
        if (name == "operation.get")
        {
            var op = (string)payload["operation_id"]!;
            var receipt = Receipt(cmd, op);
            if (receipt is null)
                return new JsonObject { ["outcome"] = "unknown", ["workflow_ref"] = reference.DeepClone(), ["operation_id"] = op };
            if (!JsonNode.DeepEquals(receipt["workflow_ref"], reference))
                throw new CollaborationFault("operation_target_mismatch", "forbidden");
            return Outcome(receipt);
        }
        var states = name == "capabilities" ? [] : ReadStates(cmd, (string?)reference["workflow_id"], name == "workflow.find");
        var result = CollaborationQueries.Execute(request, states, access.Capabilities, SaveCursor, ReadCursor);
        tx.Commit();
        return result;

        string SaveCursor(JsonObject descriptor)
        {
            cmd.CommandText = """
                INSERT INTO collaboration_cursors VALUES($token,$id,$value)
                ON CONFLICT(product_id,descriptor) DO UPDATE SET descriptor=excluded.descriptor RETURNING cursor
                """;
            if (cmd.Parameters.Contains("$token")) cmd.Parameters.RemoveAt("$token");
            if (cmd.Parameters.Contains("$value")) cmd.Parameters.RemoveAt("$value");
            cmd.Parameters.AddWithValue("$token", Guid.NewGuid().ToString("N"));
            cmd.Parameters.AddWithValue("$value", descriptor.ToJsonString());
            return (string)cmd.ExecuteScalar()!;
        }

        JsonObject? ReadCursor(string token)
        {
            cmd.Parameters.AddWithValue("$readToken", token);
            return Object(cmd, "SELECT descriptor FROM collaboration_cursors WHERE product_id=$id AND cursor=$readToken");
        }
    }

    private static void PreserveDocuments(SqliteCommand cmd, CollaborationChange change)
    {
        if (change.Facts["documents"] is not JsonArray documents || documents.Count == 0) return;
        cmd.CommandText = "INSERT INTO collaboration_documents VALUES ($id,$workflow,$document,$docRev,$record)";
        var documentId = cmd.Parameters.Add("$document",SqliteType.Text);
        var revision = cmd.Parameters.Add("$docRev",SqliteType.Integer);
        var record = cmd.Parameters.Add("$record",SqliteType.Text);
        foreach (var doc in documents)
        {
            documentId.Value = (string)doc!["ref"]!["document_id"]!;
            revision.Value = doc["ref"]!["revision"]!.Deserialize<long>();
            record.Value = doc.ToJsonString();
            WriteSingleRow(cmd);
        }
        foreach (var doc in change.State["facts"]!["documents"]!.AsArray().OfType<JsonObject>())
            doc.Remove("content");
    }

    private static List<JsonObject> ReadStates(SqliteCommand cmd, string? workflowId = null, bool summariesOnly = false)
    {
        cmd.CommandText = summariesOnly ? """
            SELECT json_object('workflow_ref',json_extract(state,'$.workflow_ref'),'title',json_extract(state,'$.title'),
                'status',json_extract(state,'$.status'),'revision',json_extract(state,'$.revision'))
            FROM collaboration_workflows WHERE product_id=$id
            """ : "SELECT state FROM collaboration_workflows WHERE product_id=$id";
        if (workflowId is not null)
        {
            cmd.Parameters.AddWithValue("$workflow", workflowId);
            cmd.CommandText += " AND workflow_id=$workflow";
        }
        cmd.CommandText += " ORDER BY workflow_id";
        var result = new List<JsonObject>();
        using var reader = cmd.ExecuteReader();
        while (reader.Read()) result.Add(JsonNode.Parse(reader.GetString(0))!.AsObject());
        return result;
    }

    private static void ValidateRequest(JsonObject value, string definition)
    {
        if (value["service_contract_version"]?.ToString() != Profile)
            throw new CollaborationFault("unsupported_profile", "unsupported");
        if (value["schema_version"]?.ToString() != "2.0")
            throw new CollaborationFault("unsupported_schema", "unsupported");
        CollaborationWire.Validate(value, definition);
    }

    private static JsonObject? Receipt(SqliteCommand cmd, string operationId)
    {
        cmd.Parameters.AddWithValue("$op", operationId);
        return Object(cmd, "SELECT receipt FROM collaboration_receipts WHERE product_id=$id AND operation_id=$op");
    }

    private static JsonObject Outcome(JsonObject receipt) => new()
    {
        ["outcome"] = (bool)receipt["accepted"]! ? "accepted" : "rejected", ["receipt"] = receipt
    };

    private static JsonObject? Object(SqliteCommand cmd, string sql)
    {
        cmd.CommandText = sql;
        return cmd.ExecuteScalar() is string json ? JsonNode.Parse(json)!.AsObject() : null;
    }

    private static void EnsureProduct(SqliteCommand cmd)
    {
        cmd.CommandText = "SELECT 1 FROM products WHERE id=$id";
        using var reader = cmd.ExecuteReader();
        if (!reader.Read()) throw new CollaborationFault("project_not_found", "not_found");
    }

    private static Guid Scope(JsonObject reference)
    {
        if ((string?)reference["store_id"] != Store || (string?)reference["namespace"] != "personal")
            throw new CollaborationFault("store_mismatch", "forbidden");
        if (!Guid.TryParseExact((string?)reference["project_id"], "D", out var project) || project == Guid.Empty ||
            (string?)reference["project_id"] != project.ToString())
            throw new CollaborationFault("invalid_project_id");
        return project;
    }

    private static void Demand(CollaborationAccess access, string capability)
    {
        if (access.Owner != LocalOwner || !access.Capabilities.Contains(capability))
            throw new CollaborationFault("forbidden", "forbidden");
    }

    private static string Capability(string command, IReadOnlySet<string> granted) => command switch
    {
        "workflow.create" or "task.unblock" or "project.create" or "project.rename" => "plan",
        "task.cancel" => "manage",
        "decision.resolve" => "decide",
        "task.block" or "task.release" when granted.Contains("manage") => "manage",
        _ when command.StartsWith("workflow.", StringComparison.Ordinal) => "manage",
        _ when command.StartsWith("task.", StringComparison.Ordinal) => "execute",
        _ => "plan"
    };

    private static string EventName(string command) => command switch
    {
        "workflow.create" => "WorkflowCreated", "workflow.start" => "WorkflowStarted",
        "workflow.pause" => "WorkflowPaused", "workflow.resume" => "WorkflowResumed",
        "workflow.cancel" => "WorkflowCancelled", "workflow.complete" => "WorkflowCompleted",
        "workflow.link" => "PortfolioPbisLinked", "workflow.unlink" => "PortfolioPbisUnlinked",
        "plan.revise" => "PlanRevised", "document.append" => "DocumentAppended",
        "task.claim" => "TaskClaimed", "task.progress" => "TaskProgressRecorded",
        "task.release" => "TaskReleased", "task.block" => "TaskBlocked", "task.unblock" => "TaskUnblocked",
        "task.complete" => "TaskCompleted", "task.cancel" => "TaskCancelled", "decision.open" => "DecisionOpened",
        "decision.resolve" => "DecisionRecorded", "handoff.record" => "HandoffRecorded",
        "checkpoint.append" => "CheckpointAppended", _ => throw new CollaborationFault("invalid_command")
    };
}
