using System.Text.Json;
using System.Text.Json.Nodes;
using Microsoft.Data.Sqlite;
using WorkflowCollaboration.Applications;
using WorkflowCollaboration.Domains;

namespace WorkflowCollaboration.Sqlite;

public sealed partial class SqliteCollaboration
{
    public JsonObject Overview(Guid productId)
    {
        using var db = Open();
        using var cmd = db.CreateCommand();
        cmd.Parameters.AddWithValue("$id", productId.ToString());
        EnsureProduct(cmd);
        var items = new JsonArray();
        foreach (var state in ReadStates(cmd)) items.Add(WorkflowLinks.Summary(state));
        return new JsonObject { ["items"] = items };
    }

    public JsonObject Plan(Guid productId, string workflowId, string operationId, JsonObject request, CollaborationAccess access)
    {
        Demand(access, "read");
        Demand(access, "plan");
        var name = Text(request["type"] ?? request["command"]);
        if (!WorkflowLinks.Identifier(workflowId) || !WorkflowLinks.Identifier(operationId) ||
            name is not ("workflow.create" or "workflow.link" or "workflow.unlink") ||
            request["expectedRevision"] is not JsonValue expectedValue || !long.TryParse(expectedValue.ToJsonString(), out var expected) ||
            expected < 0 || expected > 9007199254740991 || request["pbis"] is not JsonArray selections || selections.Count > 30 ||
            (name != "workflow.create" && selections.Count == 0))
            throw new CollaborationFault("invalid_command");
        var allowed = name == "workflow.create"
            ? new[] { "type", "command", "expectedRevision", "pbis", "title", "goal" }
            : ["type", "command", "expectedRevision", "pbis"];
        if (request.Any(pair => !allowed.Contains(pair.Key)) || request.ContainsKey("type") && request.ContainsKey("command"))
            throw new CollaborationFault("invalid_command");
        if (name == "workflow.create" && (expected != 0 || string.IsNullOrWhiteSpace(Text(request["title"])) ||
            string.IsNullOrWhiteSpace(Text(request["goal"]))))
            throw new CollaborationFault("invalid_command");
        foreach (var item in selections)
        {
            if (item is not JsonObject selection) throw new CollaborationFault("invalid_pbi");
            var fields = selection.ContainsKey("source") ? new[] {"source","item_id","source_version"} : ["repository_id","issue_id","source_version"];
            if (selection.Count != fields.Length || fields.Any(k => string.IsNullOrWhiteSpace(Text(selection[k]))) ||
                selection.ContainsKey("source") && Text(selection["source"]) != "native")
                throw new CollaborationFault("invalid_pbi");
        }
        var reference = new JsonObject
        {
            ["store_id"] = Store, ["namespace"] = "personal", ["project_id"] = productId.ToString(),
            ["record_kind"] = "collaboration", ["workflow_id"] = workflowId
        };
        var command = new JsonObject
        {
            ["command"] = name, ["operation_id"] = operationId, ["workflow_ref"] = reference.DeepClone(),
            ["expected_revision"] = expected, ["payload"] = request.DeepClone()
        };
        return Write(command, access, productId, reference, projectCommand: false, planning: true);
    }

    private static string? Text(JsonNode? item) => item is JsonValue scalar && scalar.TryGetValue<string>(out var text) ? text : null;

    private CollaborationChange ApplyPlanning(SqliteTransaction transaction, Guid productId, JsonObject? current, JsonObject request,
        CollaborationAccess access, string at)
    {
        var create = (string?)request["command"] == "workflow.create";
        var unlink = (string?)request["command"] == "workflow.unlink";
        if (create && current is not null) throw new CollaborationFault("workflow_exists", "conflict");
        if (!create && current is null) throw new CollaborationFault("workflow_not_found", "not_found");
        var before = (long?)current?["revision"] ?? 0;
        if ((long)request["expected_revision"]! != before) throw new CollaborationFault("revision_conflict", "conflict");
        var payload = request["payload"]!.AsObject();
        var selections = payload["pbis"]!.AsArray();
        var linked = current?["pbis"]?.DeepClone().AsArray() ?? new JsonArray();
        var available = unlink ? new JsonArray() : AvailablePbis(transaction, productId, selections);
        var selected = WorkflowLinks.Select(selections, linked, available, unlink);
        CollaborationChange change;
        if (create)
        {
            var origins = new JsonArray();
            foreach (var item in selected.OfType<JsonObject>())
                origins.Add(WorkflowLinks.Origin(item, (string)request["workflow_ref"]!["project_id"]!));
            var seed = request.DeepClone().AsObject();
            seed["payload"] = new JsonObject
            {
                ["title"] = payload["title"]!.DeepClone(), ["goal"] = payload["goal"]!.DeepClone(),
                ["scope"] = new JsonObject { ["included"] = payload["goal"]!.DeepClone(), ["excluded"] = "" },
                ["skill"] = new JsonObject { ["id"] = "unassigned", ["version"] = null }, ["external_work_refs"] = origins
            };
            seed["schema_version"] = "2.0";
            seed["service_contract_version"] = Profile;
            CollaborationWire.Validate(seed, "command");
            change = CollaborationWorkflow.Apply(null, seed, access.Actor, access.Capabilities, at);
        }
        else
        {
            var next = current!.DeepClone().AsObject();
            next["revision"] = checked(before + 1);
            next["updated_at"] = at;
            var effect = new JsonObject { ["kind"] = "workflow", ["id"] = request["workflow_ref"]!["workflow_id"]!.DeepClone(), ["revision"] = before + 1 };
            change = new CollaborationChange(next, new JsonObject(), new JsonArray(effect));
        }
        foreach (var item in selected.OfType<JsonObject>())
        {
            if (unlink) linked.Remove(linked.OfType<JsonObject>().Single(p => WorkflowLinks.Key(p) == WorkflowLinks.Key(item)));
            else linked.Add(item.DeepClone());
        }
        change.State["pbis"] = linked;
        var history = current?["history"]?.DeepClone().AsArray() ?? new JsonArray();
        if (!create && history.Count == 0) history.Add(WorkflowLinks.Created(current!));
        var entry = new JsonObject { ["action"] = create ? "created" : unlink ? "unlinked" : "linked",
            ["at"] = at, ["revision"] = before + 1, ["pbis"] = selected };
        if (create) entry["external_work_refs"] = change.State["external_work_refs"]!.DeepClone();
        history.Add(entry);
        change.State["history"] = history;
        return change;
    }

    private JsonArray AvailablePbis(SqliteTransaction transaction, Guid productId, JsonArray selections)
    {
        var result = new JsonArray();
        if (selections.Count == 0) return result;

        // Filter only the candidates to project. WorkflowLinks still checks every original
        // selection in order, including duplicates, missing identities and stale versions.
        var native = new HashSet<Guid>();
        var observed = new HashSet<(string Repository, string Issue)>();
        foreach (var selection in selections)
        {
            if ((string?)selection!["source"] == "native")
            {
                if (Guid.TryParse((string?)selection["item_id"], out var id)) native.Add(id);
            }
            else
                observed.Add(((string)selection["repository_id"]!, (string)selection["issue_id"]!));
        }
        if (native.Count > 0)
            foreach (var item in _products.NativeItems(transaction, productId, native))
                result.Add(item);
        if (observed.Count > 0)
            foreach (var item in _products.ObservedItems(transaction, productId, observed))
                result.Add(item);
        return result;
    }
}
