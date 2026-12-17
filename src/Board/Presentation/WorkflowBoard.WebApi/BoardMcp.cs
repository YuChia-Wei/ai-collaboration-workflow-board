using System.Text.Json;
using System.Text.Json.Nodes;
using Microsoft.AspNetCore.Http.Features;
using Microsoft.Data.Sqlite;
using ModelContextProtocol.AspNetCore;
using ModelContextProtocol.Protocol;
using SourceArchive.Applications;
using SourceArchive.Domains;
using WorkflowCollaboration.Applications;
using WorkflowCollaboration.Domains;

namespace WorkflowBoard.WebApi;

internal static class BoardMcp
{
    internal sealed class Endpoint;

    internal static void AddBoardMcp(this IServiceCollection services)
    {
        services.AddHttpContextAccessor();
        services.AddMcpServer()
            .WithHttpTransport(options => options.SessionMode = HttpServerSessionMode.Stateless)
            .WithListToolsHandler((request, _) =>
            {
                var context = Current(request.Services!);
                var access = Access(context);
                var group = context.Request.Query["group"].ToString();
                var tools = Available(access, group).Select(t => t.Descriptor)
                    .Concat(ProductTools.Available(access, group).Select(t => t.Descriptor)).ToList();
                return ValueTask.FromResult(new ListToolsResult { Tools = tools });
            })
            .WithCallToolHandler((request, _) =>
                ValueTask.FromResult(Call(Current(request.Services!), request.Params!)));
    }

    private static HttpContext Current(IServiceProvider services) =>
        services.GetRequiredService<IHttpContextAccessor>().HttpContext ?? throw new InvalidOperationException();

    private static CollaborationAccess Access(HttpContext context) =>
        CollaborationIdentity.Resolve(context, context.RequestServices.GetRequiredService<IConfiguration>());

    internal static async Task Dispatch(HttpContext context, RequestDelegate next)
    {
        // Check the original bytes before SDK argument binding can collapse duplicate keys.
        if (HttpMethods.IsPost(context.Request.Method))
        {
            const int maxBytes = 1_048_576;
            if (context.Features.Get<IHttpMaxRequestBodySizeFeature>() is { IsReadOnly: false } limit)
                limit.MaxRequestBodySize = maxBytes;
            context.Request.EnableBuffering(bufferThreshold: maxBytes);
            try
            {
                using var doc = await JsonDocument.ParseAsync(context.Request.Body,
                    new JsonDocumentOptions { AllowDuplicateProperties = false }, context.RequestAborted);
                if (doc.RootElement.ValueKind == JsonValueKind.Object &&
                    doc.RootElement.TryGetProperty("params", out var parameters) && parameters.ValueKind == JsonValueKind.Object &&
                    parameters.TryGetProperty("arguments", out var args))
                    CollaborationWire.Parse(args.GetRawText());
                context.Request.Body.Position = 0;
            }
            catch (Exception ex) when (ex is JsonException or CollaborationFault)
            {
                context.Response.StatusCode = ex is CollaborationFault { Category: "limit_exceeded" } ? 413 : 400;
                await context.Response.WriteAsJsonAsync(new { jsonrpc = "2.0", id = (string?)null,
                    error = new { code = -32700, message = "Invalid Board JSON" } });
                return;
            }
        }
        await next(context);
    }

    private sealed record Entry(Tool Descriptor, string Operation, string Kind, bool Replica);
    private static readonly Entry[] Contracts = [.. ReadContract("Collaboration", "board"), .. ReadContract("SourceReplica", "source")];

    private static IEnumerable<Entry> ReadContract(string resource, string prefix)
    {
        using var stream = typeof(BoardMcp).Assembly.GetManifestResourceStream(resource + ".json")!;
        var definitions = JsonNode.Parse(stream)!["$defs"]!.AsObject();
        foreach (var kind in new[] { "query", "command" })
        foreach (var variant in definitions[kind]!["oneOf"]!.AsArray())
        {
            var operation = (string)variant!["properties"]![kind]!["const"]!;
            var schema = variant.DeepClone().AsObject();
            var used = new JsonObject();
            Collect(schema);
            schema["$defs"] = used;
            yield return new Entry(new Tool
            {
                Name = prefix + "_" + operation.Replace('.', '_'),
                Description = operation,
                InputSchema = JsonSerializer.SerializeToElement(schema),
                Annotations = new ToolAnnotations { ReadOnlyHint = kind == "query", IdempotentHint = true, OpenWorldHint = false }
            }, operation, kind, prefix == "source");

            void Collect(JsonNode? node)
            {
                if (node is JsonArray array)
                    foreach (var child in array) Collect(child);
                if (node is not JsonObject obj) return;
                if ((string?)obj["$ref"] is { } reference && reference.StartsWith("#/$defs/", StringComparison.Ordinal))
                {
                    var key = reference[8..];
                    if (!used.ContainsKey(key))
                    {
                        used[key] = definitions[key]!.DeepClone();
                        Collect(used[key]);
                    }
                }
                foreach (var child in obj) Collect(child.Value);
            }
        }
    }

    private static IEnumerable<Entry> Available(CollaborationAccess access, string group)
    {
        var commands = CollaborationQueries.AvailableCommands(access.Capabilities).Select(x => (string)x!).ToHashSet();
        return Contracts.Where(t => group == "" || group == (t.Replica ? "source" : "collaboration"))
            .Where(t => t.Kind == "query" ||
            (t.Replica || t.Operation.StartsWith("project.", StringComparison.Ordinal)
                ? access.Capabilities.Contains("plan") : commands.Contains(t.Operation)));
    }

    private static CallToolResult Call(HttpContext context, CallToolRequestParams request)
    {
        var access = Access(context);
        var group = context.Request.Query["group"].ToString();
        var entry = Available(access, group).FirstOrDefault(t => t.Descriptor.Name == request.Name);
        try
        {
            var args = JsonSerializer.SerializeToElement(request.Arguments);
            if (entry is null)
            {
                var tool = ProductTools.Available(access, group).FirstOrDefault(t => t.Descriptor.Name == request.Name);
                if (tool is null) return Error("forbidden", "forbidden");
                var value = tool.Invoke(context, args);
                return value is null ? Error("operation_unknown", "not_found") : Reply(value, (bool?)value["accepted"] == false);
            }
            if (args.ValueKind != JsonValueKind.Object || !args.TryGetProperty(entry.Kind, out var operation)
                || operation.ValueKind != JsonValueKind.String || operation.GetString() != entry.Operation)
                return Error("tool_argument_mismatch", "invalid");
            var command = entry.Kind == "command";
            JsonNode result;
            if (entry.Replica)
            {
                var service = context.RequestServices.GetRequiredService<ReplicaService>();
                var grants = new ReplicaAccess(access.Owner, access.Actor, access.Capabilities.Contains("read"),
                    access.Capabilities.Contains("plan"));
                result = command ? service.Command(args, grants) : service.Query(args, grants);
            }
            else
            {
                var store = context.RequestServices.GetRequiredService<ICollaborationStore>();
                var body = JsonNode.Parse(args.GetRawText())!.AsObject();
                result = command ? store.Command(body, access) : store.Query(body, access);
            }
            return Reply(result, command && (bool?)result["accepted"] == false);
        }
        catch (CollaborationFault fault) { return Error(fault.Code, fault.Category, fault.Details); }
        catch (ReplicaFault fault) { return Error(fault.Code, SourceReplicaEndpoints.Category(fault.Status)); }
        catch (JsonException) { return Error("invalid_json", "invalid"); }
        catch (ArgumentException fault) { return Error(fault.Message, "invalid"); }
        catch (ProductBacklog.Domains.BacklogConflict fault) { return Error(fault.Message, "conflict"); }
        catch (Delivery.Domains.DeliveryConflict fault) { return Error(fault.Message, "conflict"); }
        catch (KeyNotFoundException fault)
        {
            return Error(fault.Message == "delivery_item_not_found" ? fault.Message : "product_not_found", "not_found");
        }
        catch (SqliteException) { return Error("storage_unavailable", "unavailable"); }
    }

    private static CallToolResult Error(string error, string category, JsonObject? details = null) =>
        Reply(new JsonObject { ["error"] = error, ["category"] = category, ["details"] = details ?? new JsonObject() }, true);

    private static CallToolResult Reply(JsonNode data, bool failed) => new()
    {
        IsError = failed,
        StructuredContent = JsonSerializer.SerializeToElement(data),
        Content = [new TextContentBlock { Text = data.ToJsonString() }]
    };
}
