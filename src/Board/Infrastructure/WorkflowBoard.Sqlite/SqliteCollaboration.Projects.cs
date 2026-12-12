using System.Text.Json.Nodes;
using System.Text.Json;
using Microsoft.Data.Sqlite;
using ProductRegistry.Domains;
using WorkflowCollaboration.Domains;

namespace WorkflowBoard.Sqlite;

public sealed partial class SqliteCollaboration
{
    private static JsonObject ProjectChange(SqliteCommand cmd, JsonObject request, JsonObject reference, string digest)
    {
        var create = (string?)request["command"] == "project.create";
        var expected = request["expected_revision"]!.Deserialize<long>();
        var current = ReadProject(cmd);
        var revision = (int?)current?["revision"] ?? 0;
        var error = create && current is not null ? "project_already_exists"
            : !create && current is null ? "project_not_found"
            : revision != expected ? "revision_conflict" : null;
        if (error is null)
        {
            try
            {
                var name = Product.ValidateName((string?)request["payload"]!["name"]);
                cmd.Parameters.AddWithValue("$name", name);
                cmd.CommandText = create ? "INSERT INTO products(id,name,revision) VALUES($id,$name,1)"
                    : "UPDATE products SET name=$name,revision=revision+1 WHERE id=$id";
                cmd.ExecuteNonQuery();
                revision++;
            }
            catch (ArgumentException) { error = "invalid_name"; }
        }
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

    private static JsonObject? ReadProject(SqliteCommand cmd)
    {
        cmd.CommandText = "SELECT id,name,revision FROM products WHERE id=$id";
        using var reader = cmd.ExecuteReader();
        return reader.Read() ? ProjectRow(reader) : null;
    }

    private static JsonObject ProjectRow(SqliteDataReader row) => new()
    {
        ["project_ref"] = new JsonObject { ["store_id"] = Store, ["namespace"] = "personal", ["project_id"] = row.GetString(0) },
        ["name"] = row.GetString(1), ["revision"] = row.GetInt32(2), ["workflow_contract"] = Profile
    };

    private static JsonObject ProjectList(SqliteCommand cmd, JsonObject payload)
    {
        var limit = (int)payload["limit"]!;
        var after = "";
        cmd.Parameters.AddWithValue("$limit", limit);
        if ((string?)payload["cursor"] is { } cursor)
        {
            cmd.CommandText = "SELECT after_id FROM registry_pages WHERE cursor=$cursor AND page_size=$limit";
            cmd.Parameters.AddWithValue("$cursor", cursor);
            after = cmd.ExecuteScalar() as string ?? throw new CollaborationFault("invalid_cursor", "forbidden");
        }
        cmd.Parameters.AddWithValue("$after", after);
        cmd.CommandText = "SELECT id,name,revision FROM products WHERE id>$after ORDER BY id LIMIT $limit+1";
        var items = new JsonArray();
        using (var reader = cmd.ExecuteReader())
            while (reader.Read()) items.Add(ProjectRow(reader));
        var more = items.Count > limit;
        string? next = null;
        if (more)
        {
            items.RemoveAt(limit);
            cmd.CommandText = """
                INSERT INTO registry_pages(cursor,page_size,after_id) VALUES ($next,$limit,$last)
                ON CONFLICT(page_size,after_id) DO UPDATE SET after_id=excluded.after_id RETURNING cursor
                """;
            cmd.Parameters.AddWithValue("$next", Guid.NewGuid().ToString());
            cmd.Parameters.AddWithValue("$last", (string)items[limit-1]!["project_ref"]!["project_id"]!);
            next = (string)cmd.ExecuteScalar()!;
        }
        return new JsonObject { ["items"] = items, ["has_more"] = more, ["cursor"] = next };
    }
}
