using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.Json.Serialization;
using SourceObservation.Applications;
using WorkflowBoard.Sqlite;
using WorkflowCollaboration.Applications;

namespace WorkflowBoard.WebApi;

internal static partial class ProductTools
{
    private sealed record LinkRequest(Guid ProjectId, string WorkflowId, string OperationId, long ExpectedRevision,
        JsonElement[] Pbis, string? Title = null, string? Goal = null);
    private sealed record NativeSelection(string Source, Guid ItemId, string SourceVersion);
    private sealed record ObservedSelection(string RepositoryId, string IssueId, string SourceVersion);

    private static IEnumerable<Entry> PlanningTools()
    {
        var wire = new JsonSerializerOptions(SqliteProductCatalog.Wire)
            { UnmappedMemberHandling = JsonUnmappedMemberHandling.Disallow };
        yield return Define("planning_read", "Read workflow revisions, linked snapshots and observed PBIs. Read native versions with board_backlog_read.",
            true, Schema<Product>(wire), (ctx, json) =>
            {
                var id = Parse<Product>(json, wire).ProjectId;
                var catalog = ctx.RequestServices.GetRequiredService<IProductCatalog>().Read(id);
                var workflows = ctx.RequestServices.GetRequiredService<ICollaborationStore>().Overview(id);
                return new JsonObject
                {
                    ["project_id"] = id,
                    ["catalog"] = JsonSerializer.SerializeToNode(catalog, wire),
                    ["workflows"] = workflows["items"]!.DeepClone()
                };
            });

        yield return Plan("workflow_create_with_pbis", "workflow.create", "Create a workflow with PBI snapshots at revision zero.");
        yield return Plan("workflow_link", "workflow.link", "Link exact native or observed PBI versions to a workflow.");
        yield return Plan("workflow_unlink", "workflow.unlink", "Remove linked PBI snapshots using their saved versions.");

        Entry Plan(string name, string type, string description)
        {
            bool create = type == "workflow.create";
            var schema = JsonNode.Parse(Schema<LinkRequest>(wire).GetRawText())!;
            var properties = schema["properties"]!.AsObject();
            foreach (var field in new[] { "title", "goal" })
            {
                if (create)
                {
                    properties[field] = new JsonObject { ["type"] = "string" };
                    schema["required"]!.AsArray().Add(field);
                }
                else properties.Remove(field);
            }
            var native = JsonNode.Parse(Schema<NativeSelection>(wire).GetRawText())!;
            native["properties"]!["source"]!["const"] = "native";
            properties["pbis"] = new JsonObject
            {
                ["type"] = "array", ["minItems"] = create ? 0 : 1, ["maxItems"] = 30,
                ["items"] = new JsonObject { ["oneOf"] = new JsonArray(native, JsonNode.Parse(Schema<ObservedSelection>(wire).GetRawText())) }
            };
            return Define(name, description + " Use the workflow revision and a stable operation_id.", false,
                JsonSerializer.SerializeToElement(schema), (ctx, json) =>
                {
                    var request = Parse<LinkRequest>(json, wire);
                    var body = new JsonObject
                    {
                        ["type"] = type, ["expectedRevision"] = request.ExpectedRevision,
                        ["pbis"] = JsonSerializer.SerializeToNode(request.Pbis)
                    };
                    if (create)
                    {
                        body["title"] = request.Title;
                        body["goal"] = request.Goal;
                    }
                    else if (json.TryGetProperty("title", out _) || json.TryGetProperty("goal", out _))
                        throw new JsonException();
                    var access = CollaborationIdentity.Resolve(ctx, ctx.RequestServices.GetRequiredService<IConfiguration>());
                    return ctx.RequestServices.GetRequiredService<ICollaborationStore>().Plan(
                        request.ProjectId, request.WorkflowId, request.OperationId, body, access);
                });
        }
    }
}
