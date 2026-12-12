using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using WorkflowCollaboration.Domains;

namespace WorkflowCollaboration.Applications;

public static class WorkflowLinks
{
    public static bool Identifier(string? id) => id is not null and not "prototype" and not "constructor" and not "__proto__"
        && Regex.IsMatch(id, @"\A[A-Za-z0-9][A-Za-z0-9._-]{0,159}\z", RegexOptions.CultureInvariant | RegexOptions.NonBacktracking);

    public static JsonArray Select(JsonArray selections, JsonArray current, JsonArray available, bool unlink)
    {
        var seen = new HashSet<string>(StringComparer.Ordinal);
        var output = new JsonArray();
        foreach (var node in selections)
        {
            if (node is not JsonObject selection || (string?)selection["source_version"] is not { Length: > 0 } version)
                throw new CollaborationFault("invalid_pbi");
            var key = Key(selection);
            if (!seen.Add(key)) throw new CollaborationFault("duplicate_pbi");
            var linked = current.OfType<JsonObject>().FirstOrDefault(item => Key(item) == key);
            var snapshot = unlink ? linked : available.OfType<JsonObject>().FirstOrDefault(item => Key(item) == key);
            if (snapshot is null)
                throw new CollaborationFault(unlink ? "pbi_not_linked" : "pbi_not_found", unlink ? "conflict" : "not_found");
            if ((string?)snapshot["source_version"] != version) throw new CollaborationFault("pbi_version_conflict", "conflict");
            if (!unlink && linked is not null) throw new CollaborationFault("pbi_already_linked", "conflict");
            output.Add(snapshot.DeepClone());
        }
        return output;
    }

    public static string Key(JsonObject item)
    {
        if ((string?)item["source"] == "native" && (string?)item["item_id"] is { Length: > 0 } id)
            return "native:" + id;
        if (item["source"] is null && (string?)item["repository_id"] is { Length: > 0 } repository &&
            (string?)item["issue_id"] is { Length: > 0 } issue)
            return CollaborationWire.Canonical(new JsonArray(repository, issue));
        throw new CollaborationFault("invalid_pbi");
    }

    public static JsonObject Origin(JsonObject item, string project)
    {
        var native = (string?)item["source"] == "native";
        return new JsonObject
        {
            ["original"] = item["title"]!.DeepClone(), ["provider"] = native ? "board-native" : "board-catalog",
            ["scope"] = native ? project : (string?)item["repository_id"],
            ["work_id"] = item[native ? "item_id" : "issue_id"]!.DeepClone(), ["url"] = null,
            ["observed_at"] = item[native ? "updated_at" : "observed_at"]?.DeepClone(),
            ["source_version"] = item["source_version"]!.DeepClone(), ["availability"] = "available"
        };
    }

    public static JsonObject Summary(JsonObject state)
    {
        var summary = new JsonObject();
        foreach (var key in new[] { "workflow_ref", "title", "goal", "scope", "status", "revision", "created_at", "updated_at", "external_work_refs" })
            summary[key] = state[key]?.DeepClone();
        summary["workflow_id"] = state["workflow_ref"]!["workflow_id"]!.DeepClone();
        summary["source"] = "collaboration/2";
        summary["pbis"] = state["pbis"]?.DeepClone() ?? new JsonArray();
        summary["history"] = state["history"]?.DeepClone() ?? new JsonArray(Created(state));
        summary["pending_decisions"] = Attention(state["decisions"]!.AsObject(), "pending");
        summary["blocked_tasks"] = Attention(state["tasks"]!.AsObject(), "blocked");
        summary["document_heads"] = state["document_heads"]?.DeepClone() ?? new JsonObject();
        var facts = state["facts"];
        summary["evidence"] = facts?["evidence"]?.DeepClone() ?? new JsonArray();
        summary["checkpoints"] = facts?["checkpoints"]?.DeepClone() ?? new JsonArray();
        summary["latest_handoff"] = facts?["handoffs"]?.AsArray().LastOrDefault()?.DeepClone();
        return summary;
    }

    public static JsonObject Created(JsonObject state) => new()
    {
        ["revision"] = 1, ["action"] = "created", ["at"] = state["created_at"]?.DeepClone(),
        ["pbis"] = new JsonArray(), ["external_work_refs"] = state["external_work_refs"]!.DeepClone()
    };

    private static JsonArray Attention(JsonObject collection, string status)
    {
        var result = new JsonArray();
        foreach (var (_, value) in collection)
            if ((string?)value?["status"] == status)
                result.Add(new JsonObject { ["id"] = value["id"]!.DeepClone(),
                    ["title"] = (value["question"] ?? value["definition"]!["title"])!.DeepClone() });
        return result;
    }
}
