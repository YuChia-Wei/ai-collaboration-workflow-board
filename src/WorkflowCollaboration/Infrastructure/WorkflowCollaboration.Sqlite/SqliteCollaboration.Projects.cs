using System.Text.Json.Nodes;
using System.Text.Json;
using Microsoft.Data.Sqlite;
using WorkflowCollaboration.Domains;

namespace WorkflowCollaboration.Sqlite;

public sealed partial class SqliteCollaboration
{
    private JsonObject ProjectChange(SqliteTransaction transaction, JsonObject request, JsonObject reference, string digest)
    {
        var create = (string?)request["command"] == "project.create";
        var expected = request["expected_revision"]!.Deserialize<long>();
        var (revision, error) = _products.Register(transaction, Scope(reference), create, expected,
            (string)request["payload"]!["name"]!);
        error = error?.Replace("product_", "project_", StringComparison.Ordinal);
        return new JsonObject
        {
            ["accepted"] = error is null, ["project_ref"] = reference.DeepClone(),
            ["operation_id"] = request["operation_id"]!.DeepClone(), ["request_digest"] = digest,
            ["expected_revision"] = expected, ["revision"] = revision, ["error"] = error
        };
    }

    private static JsonObject ProjectOperation(SqliteCommand cmd, JsonObject payload)
    {
        var op = (string)payload["operation_id"]!;
        var receipt = Receipt(cmd, op);
        if (receipt is null) return new JsonObject
        {
            ["outcome"] = "unknown", ["project_ref"] = payload["project_ref"]!.DeepClone(), ["operation_id"] = op
        };
        if (!JsonNode.DeepEquals(receipt["project_ref"], payload["project_ref"]))
            throw new CollaborationFault("operation_target_mismatch", "forbidden");
        return Outcome(receipt);
    }

    private static JsonObject ProjectRow(ProjectListing row) => new()
    {
        ["project_ref"] = new JsonObject { ["store_id"] = Store, ["namespace"] = "personal", ["project_id"] = row.Id.ToString() },
        ["name"] = row.Name, ["revision"] = row.Revision, ["workflow_contract"] = Profile
    };

    private JsonObject ProjectList(SqliteTransaction transaction, JsonObject payload)
    {
        try
        {
            var cursor = (string?)payload["cursor"];
            var page = _products.List(transaction, (int)payload["limit"]!,
                cursor is null ? null : Guid.ParseExact(cursor, "D"));
            return new JsonObject
            {
                ["items"] = new JsonArray(page.Items.Select(ProjectRow).ToArray()),
                ["has_more"] = page.NextCursor.HasValue, ["cursor"] = page.NextCursor?.ToString()
            };
        }
        catch (Exception ex) when (ex is FormatException or ArgumentException)
        {
            throw new CollaborationFault("invalid_cursor", "forbidden");
        }
    }
}
