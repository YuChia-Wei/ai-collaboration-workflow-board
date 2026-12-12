using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using Microsoft.Data.Sqlite;
using WorkflowCollaboration.Applications;
using WorkflowCollaboration.Domains;

namespace WorkflowBoard.WebApi;

internal static class CollaborationEndpoints
{
    private const int RequestBytes = 300000;
    private static readonly UTF8Encoding StrictUtf8 = new(false, true);

    internal static void MapCollaboration(this WebApplication app)
    {
        var collaboration = app.MapGroup("/api/local/collaboration");
        collaboration.MapPost("/commands", (HttpContext context, ICollaborationStore store, IConfiguration config) =>
            WithBody(context, body => Respond(store.Command(body, CollaborationIdentity.Resolve(context, config)))));
        collaboration.MapPost("/queries", (HttpContext context, ICollaborationStore store, IConfiguration config) =>
            WithBody(context, body => Results.Json(store.Query(body, CollaborationIdentity.Resolve(context, config)))));
        var workflows = app.MapGroup("/api/local/products/{id:guid}/workflows");
        workflows.MapGet("/", (Guid id, ICollaborationStore store) => Guard(() => Results.Json(store.Overview(id))));
        workflows.MapPut("/{workflowId}/operations/{operationId}", (Guid id, string workflowId, string operationId,
            HttpContext context, ICollaborationStore store, IConfiguration config) => WithBody(context, body =>
        {
            var access = CollaborationIdentity.Resolve(context, config);
            if (!access.Capabilities.Contains("plan")) throw new CollaborationFault("forbidden", "forbidden");
            return Respond(store.Plan(id, workflowId, operationId, body, access));
        }));
    }

    private static async Task<IResult> WithBody(HttpContext context, Func<JsonObject, IResult> process)
    {
        if (!context.Request.HasJsonContentType())
            return Fault(new CollaborationFault("invalid_json"));
        if (context.Request.ContentLength > RequestBytes)
            return Fault(new CollaborationFault("limit_exceeded", "limit_exceeded"));
        using var buffer = new MemoryStream();
        var chunk = new byte[8192];
        while (true)
        {
            var used = await context.Request.Body.ReadAsync(chunk, context.RequestAborted);
            if (used == 0) break;
            if (buffer.Length + used > RequestBytes)
                return Fault(new CollaborationFault("limit_exceeded", "limit_exceeded"));
            buffer.Write(chunk, 0, used);
        }
        return Guard(() =>
        {
            var value = CollaborationWire.Parse(StrictUtf8.GetString(buffer.GetBuffer(), 0, (int)buffer.Length));
            return process(value as JsonObject ?? throw new CollaborationFault("invalid_command"));
        });
    }

    private static IResult Guard(Func<IResult> action)
    {
        try { return action(); }
        catch (CollaborationFault error) { return Fault(error); }
        catch (DecoderFallbackException) { return Fault(new CollaborationFault("invalid_json")); }
        catch (JsonException) { return Fault(new CollaborationFault("invalid_json")); }
        catch (SqliteException) { return Fault(new CollaborationFault("storage_unavailable", "unavailable")); }
    }

    private static IResult Fault(CollaborationFault error) => Results.Json(new
        { error = error.Code, category = error.Category, details = error.Details }, statusCode: Status(error.Category));

    private static IResult Respond(JsonObject receipt)
    {
        var status = (bool)receipt["accepted"]! ? 200 : receipt["failure"] is { } failure
            ? Status((string)failure["category"]!) : (string?)receipt["error"] == "project_not_found" ? 404 : 409;
        return Results.Json(receipt, statusCode: status);
    }

    private static int Status(string category) => category switch
    {
        "invalid" => 422, "unauthenticated" => 401, "forbidden" => 403, "not_found" => 404,
        "conflict" => 409, "limit_exceeded" => 413, "unsupported" => 501, _ => 503
    };
}
