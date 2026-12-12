using System.Text.Json;
using SourceReplica.Domains;
using SourceReplica.Applications;

namespace WorkflowBoard.WebApi;

internal static class SourceReplicaEndpoints
{
    internal static void MapSourceReplica(this WebApplication app, bool canPlan)
    {
        var group = app.MapGroup("/api/local/source-replica");
        group.MapPost("/commands", (HttpContext ctx, ISourceReplica store) => Dispatch(ctx, store, true, canPlan));
        group.MapPost("/queries", (HttpContext ctx, ISourceReplica store) => Dispatch(ctx, store, false, canPlan));
    }

    private static async Task<IResult> Dispatch(HttpContext ctx, ISourceReplica store, bool write, bool canPlan)
    {
        if (!ctx.Request.HasJsonContentType()) return Error("invalid_content_type", 400);
        if (ctx.Features.Get<Microsoft.AspNetCore.Http.Features.IHttpMaxRequestBodySizeFeature>() is {IsReadOnly:false} limits)
            limits.MaxRequestBodySize = 300000;
        try
        {
            using var doc = await JsonDocument.ParseAsync(ctx.Request.Body, new JsonDocumentOptions
                {MaxDepth=64, AllowDuplicateProperties=false}, ctx.RequestAborted);
            var access = CollaborationIdentity.Resolve(ctx, ctx.RequestServices.GetRequiredService<IConfiguration>());
            var result = store.Execute(doc.RootElement, write, new ReplicaAccess(access.Owner, access.Actor,
                access.Capabilities.Contains("read"), canPlan && access.Capabilities.Contains("plan")));
            return Results.Json(result, statusCode:write && (bool?)result["accepted"] == false ? 409 : 200);
        }
        catch (JsonException) { return Error("invalid_json", 400); }
        catch (BadHttpRequestException fault) when (fault.StatusCode == 413) { return Error("limit_exceeded", 413); }
        catch (ReplicaFault fault) { return Error(fault.Code, fault.Status); }
    }

    private static IResult Error(string code, int status)
    {
        var category = status switch
        {
            403 => "forbidden",
            404 => "not_found",
            409 => "conflict",
            413 => "limit_exceeded",
            503 => "unavailable",
            _ => "invalid"
        };
        return Results.Json(new { error = code, category, details = new { } }, statusCode: status);
    }
}
