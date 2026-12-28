using System.Text.Json;
using System.Text.Json.Nodes;
using SourceArchive.Applications;
using SourceArchive.Domains;

namespace WorkflowBoard.WebApi;

internal static class SourceReplicaEndpoints
{
    internal static void MapSourceReplica(this WebApplication app, bool canPlan)
    {
        var group = app.MapGroup("/api/local/source-replica");
        group.MapPost("/commands", (HttpContext ctx, ReplicaService service) => Dispatch(ctx, service.Command, canPlan));
        group.MapPost("/queries", (HttpContext ctx, ReplicaService service) => Dispatch(ctx, service.Query, canPlan));
    }

    private static async Task<IResult> Dispatch(HttpContext ctx, Func<JsonElement, ReplicaAccess, JsonNode> operation, bool canPlan)
    {
        if (!ctx.Request.HasJsonContentType()) return Error("invalid_content_type", 400);
        if (ctx.Features.Get<Microsoft.AspNetCore.Http.Features.IHttpMaxRequestBodySizeFeature>() is {IsReadOnly:false} limits)
            limits.MaxRequestBodySize = ReplicaProtocol.MaxRequestBytes;
        try
        {
            using var doc = await JsonDocument.ParseAsync(ctx.Request.Body, new JsonDocumentOptions
                {MaxDepth=64, AllowDuplicateProperties=false}, ctx.RequestAborted);
            var access = CollaborationIdentity.Resolve(ctx, ctx.RequestServices.GetRequiredService<IConfiguration>());
            var result = operation(doc.RootElement, new ReplicaAccess(access.Owner, access.Actor,
                access.Capabilities.Contains("read"), canPlan && access.Capabilities.Contains("plan")));
            return Results.Json(result, statusCode: (bool?)result["accepted"] == false ? 409 : 200);
        }
        catch (JsonException) { return Error("invalid_json", 400); }
        catch (BadHttpRequestException fault) when (fault.StatusCode == 413) { return Error("limit_exceeded", 413); }
        catch (ReplicaFault fault) { return Error(fault.Code, fault.Status); }
    }

    private static IResult Error(string code, int status)
    {
        return Results.Json(new { error = code, category = Category(status), details = new { } }, statusCode: status);
    }

    internal static string Category(int status) => status switch
        {
            403 => "forbidden",
            404 => "not_found",
            409 => "conflict",
            413 => "limit_exceeded",
            503 => "unavailable",
            _ => "invalid"
        };
}
