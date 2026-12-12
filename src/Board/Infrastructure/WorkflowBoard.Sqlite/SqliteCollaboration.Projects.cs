using System.Text.Json.Nodes;
using System.Text.Json;
using Microsoft.Data.Sqlite;
using ProductRegistry.Applications;
using WorkflowCollaboration.Domains;

namespace WorkflowBoard.Sqlite;

public sealed partial class SqliteCollaboration
{
    private static JsonObject ProjectChange(SqliteCommand cmd, JsonObject request, JsonObject reference, string digest)
    {
        var create = (string?)request["command"] == "project.create";
        var expected = request["expected_revision"]!.Deserialize<long>();
        var current = SqliteProductRegistry.GetProduct(cmd);
        var revision = current?.Revision ?? 0;
        string? error;
        try
        {
            var action = create ? RegistrationAction.Create : RegistrationAction.Rename;
            var decision = ProductRegistryService.Decide(Scope(reference), action, expected,
                (string)request["payload"]!["name"]!, current);
            error = decision.Error?.Replace("product_", "project_", StringComparison.Ordinal);
            if (decision.Product is { } product)
            {
                SqliteProductRegistry.WriteProduct(cmd, product, create);
                revision = product.Revision;
            }
        }
        catch (ArgumentException) { error = "invalid_name"; }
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

    private static JsonObject? ReadProject(SqliteCommand cmd) =>
        SqliteProductRegistry.GetProduct(cmd) is { } product ? ProjectRow(ProductSummary.From(product)) : null;

    private static JsonObject ProjectRow(ProductSummary row) => new()
    {
        ["project_ref"] = new JsonObject { ["store_id"] = Store, ["namespace"] = "personal", ["project_id"] = row.Id.ToString() },
        ["name"] = row.Name, ["revision"] = row.Revision, ["workflow_contract"] = Profile
    };

    private static JsonObject ProjectList(SqliteCommand cmd, JsonObject payload)
    {
        try
        {
            var cursor = (string?)payload["cursor"];
            var page = SqliteProductRegistry.List(cmd, (int)payload["limit"]!,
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
