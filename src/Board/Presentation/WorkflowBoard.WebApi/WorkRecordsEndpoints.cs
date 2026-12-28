using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using WorkRecords.Applications;
using WorkRecords.Domains;
using static WorkRecords.Domains.RecordJson;

namespace WorkflowBoard.WebApi;

internal static class WorkRecordsEndpoints
{
    internal static void MapWorkRecords(this RouteGroupBuilder products)
    {
        var endpoints = products.MapGroup("/{id:guid}/records/{profile}");
        endpoints.AddEndpointFilter(async (context,next) =>
        {
            context.HttpContext.Response.Headers.CacheControl = "no-store";
            try { return await next(context); }
            catch (WorkRecordFault ex) { return Results.Json(new {error=ex.Message},statusCode:ex.Status); }
            catch (Exception ex) when (ex is JsonException or InvalidOperationException or FormatException or InvalidCastException)
            { return Results.UnprocessableEntity(new {error="invalid_request"}); }
        });
        endpoints.MapGet("/workflows", (HttpContext ctx, Guid id, string profile,IWorkRecords store,
            string? q,string? status,string? external_link,int? offset,int? limit) =>
        {
            var access = Access(ctx,id,profile,"read");
            var list = store.List(access.Scope).Select(x=>x!.AsObject());
            if (!string.IsNullOrEmpty(q)) list = list.Where(w => w.Text("title").Contains(q,StringComparison.OrdinalIgnoreCase)
                || w.Text("id").Contains(q,StringComparison.OrdinalIgnoreCase));
            if (!string.IsNullOrEmpty(status)) list = list.Where(w => w.Text("status")==status);
            if (!string.IsNullOrEmpty(external_link)) list = list.Where(w =>
                (w["external_links"] as JsonArray ?? w["work_items"] as JsonArray)?.Any(x =>
                    x is JsonObject link ? (string?)link["url"]==external_link : (string?)x==external_link)==true);
            var matches = list.ToList();
            var start = offset ?? 0;
            var size = limit ?? (access.Scope.Human ? 30 : int.MaxValue);
            Require(start>=0 && size>0 && (limit is null || size<=100),"invalid_page");
            var page=matches.Skip(start).Take(size);
            return Results.Ok(new {workflows=access.Scope.Human ? page.Select(HumanSummary) : page, total=matches.Count, offset=start});
        });
        endpoints.MapGet("/workflows/{workflow}/context", (HttpContext ctx,Guid id,string profile,string workflow,IWorkRecords store) =>
        {
            var scope=Access(ctx,id,profile,"read").Scope;
            var context=store.Context(scope,workflow);
            if (scope.Human)
            {
                foreach (var doc in context.Obj("workflow").Obj("documents").Select(kv=>kv.Value!.AsObject()))
                    foreach (var revision in doc.Arr("revisions")) revision!.AsObject().Remove("content");
                foreach (var evt in context.Arr("events"))
                    if (evt!["command"] is JsonObject command && command.Text("type")=="document")
                        command.Obj("payload").Remove("content");
            }
            return Results.Ok(context);
        });
        endpoints.MapGet("/documents/{doc}/{revision:int}",(HttpContext ctx,Guid id,string profile,string doc,int revision,string workflow_id,IWorkRecords store) =>
        {
            var version=store.Document(Access(ctx,id,profile,"read").Scope,workflow_id,doc,revision);
            return Results.Ok(version ?? throw new WorkRecordFault(404,"document_not_found"));
        });
        endpoints.MapGet("/operations/{operation}",(HttpContext ctx,Guid id,string profile,string operation,IWorkRecords store) =>
            Results.Ok(store.Receipt(Access(ctx,id,profile,"read").Scope,operation) ?? throw new WorkRecordFault(404,"not_found")));
        endpoints.MapGet("/events",(HttpContext ctx,Guid id,string profile,long? after,IWorkRecords store) =>
            Results.Ok(store.Events(Access(ctx,id,profile,"read").Scope,after??0)));
        endpoints.MapGet("/blobs/{hash}",(HttpContext ctx,Guid id,string profile,string hash,IWorkRecords store) =>
        {
            var bytes=store.Blob(Access(ctx,id,profile,"read").Scope,hash) ?? throw new WorkRecordFault(404,"not_found");
            return Results.Ok(new {hash,blob_base64=Convert.ToBase64String(bytes)});
        });
        endpoints.MapPost("/commands",async (HttpContext ctx,Guid id,string profile,IWorkRecords store) =>
        {
            var command=await Body(ctx,profile=="human"?300000:2097152);
            var access=Access(ctx,id,profile,command.Text("type")=="approve"?"approve":"write");
            return Results.Ok(store.Execute(access.Scope,command,access.Principal,access.Roles));
        });
        endpoints.MapGet("/export",(HttpContext ctx,Guid id,string profile,IWorkRecords store) =>
            Results.Ok(store.Export(LocalAccess(ctx,id,profile,"export").Scope)));
        endpoints.MapPost("/preflight",async (HttpContext ctx,Guid id,string profile) =>
        {
            var access=LocalAccess(ctx,id,profile,"read");
            var package=await Body(ctx);
            Require(package.Obj("manifest").Text("namespace")==access.Scope.Namespace,"namespace_mismatch");
            return Results.Ok(PortableRecords.Preflight(package));
        });
        endpoints.MapPost("/restore",async (HttpContext ctx,Guid id,string profile,IWorkRecords store) =>
        {
            var access=LocalAccess(ctx,id,profile,"write");
            var body=await Body(ctx);
            Require(body.Text("namespace")==access.Scope.Namespace,"namespace_mismatch");
            return Results.Ok(store.Restore(access.Scope,body.Obj("package"),explicitWriteBinding:true));
        });
    }

    private static JsonObject HumanSummary(JsonObject record)
    {
        var summary=new JsonObject();
        foreach (var key in new[] {"id","workflow_id","record_mode","workflow_kind","title","status","owner_skill","revision"})
            summary[key]=record[key]?.DeepClone();
        summary["steps"]=new JsonArray(record.Obj("steps").Select(kv=>
            (JsonNode)new JsonObject { ["id"]=kv.Key,["status"]=kv.Value!["status"]?.DeepClone() }).ToArray());
        summary["document_count"]=record.Obj("documents").Count;
        return summary;
    }

    private static async Task<JsonObject> Body(HttpContext ctx,int? max=null)
    {
        // Kestrel's request limit still applies to all requests, including packages.
        Stream input=ctx.Request.Body;
        using var bounded=new MemoryStream();
        if (max.HasValue)
        {
            var size=max.Value;
            Require(ctx.Request.ContentLength is null || ctx.Request.ContentLength<=size,"request_too_large",413);
            var buffer=new byte[8192];
            int read;
            while ((read=await input.ReadAsync(buffer,ctx.RequestAborted))>0)
            {
                Require(bounded.Length+read<=size,"request_too_large",413);
                bounded.Write(buffer,0,read);
            }
            bounded.Position=0;
            input=bounded;
        }
        var json=await JsonNode.ParseAsync(input,documentOptions:new JsonDocumentOptions {AllowDuplicateProperties=false},
            cancellationToken:ctx.RequestAborted);
        return json as JsonObject ?? throw new WorkRecordFault(422,"invalid_request");
    }

    private sealed record RecordAccess(RecordScope Scope,string Principal,string[] Roles);
    private static RecordAccess LocalAccess(HttpContext ctx,Guid id,string profile,string role)
    {
        Require(profile=="local","not_found",404);
        return Access(ctx,id,profile,role);
    }
    private static RecordAccess Access(HttpContext ctx,Guid id,string profile,string role)
    {
        Require(profile is "human" or "local","not_found",404);
        var human=profile=="human";
        if (human && !ctx.Request.Headers.ContainsKey("Authorization"))
        {
            Require(role is "read" or "write","forbidden",403);
            var owner=ctx.User.Identity?.Name ?? throw new WorkRecordFault(401,"unauthenticated");
            return new(new(id,true,"personal",owner),owner,["read","write"]);
        }
        var ns=human ? "personal" : ctx.Request.Query["namespace"].FirstOrDefault() ?? "demo";
        Require(!string.IsNullOrWhiteSpace(ns),"invalid_namespace");
        var auth=ctx.Request.Headers.Authorization.ToString();
        Require(auth.StartsWith("Bearer ",StringComparison.OrdinalIgnoreCase) && auth.Length>7,"unauthenticated",401);
        var tokenHash=SHA256.HashData(Encoding.UTF8.GetBytes(auth[7..]));
        var config=ctx.RequestServices.GetRequiredService<IConfiguration>();
        var authenticated=false;
        foreach (var bind in config.GetSection("Board:WorkRecordBindings").GetChildren())
        {
            if (bind["TokenSha256"] is not {Length:64} hash || !hash.All(Uri.IsHexDigit))
                continue;
            if (!CryptographicOperations.FixedTimeEquals(Convert.FromHexString(hash),tokenHash)) continue;
            authenticated=true;
            if (bind["Namespace"]!=ns || !Guid.TryParse(bind["ProductId"],out var boundProduct) || boundProduct!=id) continue;
            var principal=bind["Principal"];
            var roles=bind.GetSection("Roles").GetChildren().Select(r=>r.Value).OfType<string>().ToArray();
            if (!string.IsNullOrWhiteSpace(principal) && roles.Contains(role,StringComparer.Ordinal))
                return new(new(id,human,ns,principal),principal,roles);
        }
        throw new WorkRecordFault(authenticated?403:401,authenticated?"forbidden":"unauthenticated");
    }
}
