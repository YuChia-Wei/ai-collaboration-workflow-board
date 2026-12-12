using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.Json.Schema;
using System.Text.Json.Serialization;
using Microsoft.Extensions.Options;
using ModelContextProtocol.Protocol;
using ProductBacklog.Applications;
using ProductBacklog.Domains;
using WorkflowCollaboration.Applications;
using HttpJsonOptions = Microsoft.AspNetCore.Http.Json.JsonOptions;

namespace WorkflowBoard.WebApi;

// Native tools retain the HTTP payload shape. Only the routing keys and revision are common.
internal static partial class ProductTools
{
    internal sealed record Entry(Tool Descriptor, Func<HttpContext, JsonElement, JsonNode?> Invoke);
    private sealed record Product([property: JsonPropertyName("project_id")] Guid ProjectId);
    private sealed record Operation([property: JsonPropertyName("project_id")] Guid ProjectId,
        [property: JsonPropertyName("operation_id")] Guid OperationId);
    private sealed record Change<T>([property: JsonPropertyName("project_id")] Guid ProjectId,
        [property: JsonPropertyName("operation_id")] Guid OperationId,
        [property: JsonPropertyName("expected_revision")] int ExpectedRevision, T Data) where T : notnull;

    private static readonly Entry[] Tools = [.. BacklogTools(), .. PlanningTools(), .. DeliveryTools()];

    internal static IEnumerable<Entry> Available(CollaborationAccess access, string group) =>
        Tools.Where(t => group is "" or "product" || group == Area(t.Descriptor.Name))
            .Where(t => t.Descriptor.Annotations!.ReadOnlyHint == true || access.Capabilities.Contains("plan"));

    private static string Area(string name) =>
        name.StartsWith("board_delivery_", StringComparison.Ordinal) ? "delivery" :
        name.StartsWith("board_backlog_", StringComparison.Ordinal) || name.StartsWith("board_sprint_", StringComparison.Ordinal)
            ? "backlog" : "planning";

    private static JsonElement Schema<T>(JsonSerializerOptions wire)
    {
        wire.MakeReadOnly(populateMissingResolver: true);
        var schema = wire.GetJsonSchemaAsNode(typeof(T), new JsonSchemaExporterOptions
        {
            TreatNullObliviousAsNonNullable = true
        });
        return JsonSerializer.SerializeToElement(schema);
    }

    private static Entry Define(string name, string description, bool read, JsonElement schema,
        Func<HttpContext, JsonElement, JsonNode?> invoke) =>
        new(new Tool
        {
            Name = "board_" + name, Description = description, InputSchema = schema,
            Annotations = new ToolAnnotations { ReadOnlyHint = read, OpenWorldHint = false, IdempotentHint = true }
        }, invoke);

    private static T Parse<T>(JsonElement json, JsonSerializerOptions wire) =>
        json.Deserialize<T>(wire) ?? throw new JsonException();

    private static IEnumerable<Entry> BacklogTools()
    {
        var wire = ProductBacklogEndpoints.PayloadOptions;
        static ProductBacklogService Service(HttpContext ctx) => ctx.RequestServices.GetRequiredService<ProductBacklogService>();
        yield return Define("backlog_read", "Read Scrum items, flows, revision, sprints and calendarRevision.", true,
            Schema<Product>(wire), (ctx, json) =>
            {
                var product = Parse<Product>(json, wire);
                var output = ctx.RequestServices.GetRequiredService<IOptions<HttpJsonOptions>>().Value.SerializerOptions;
                return JsonSerializer.SerializeToNode(Service(ctx).GetBacklog(product.ProjectId), output);
            });
        yield return Define("backlog_operation_get", "Look up a backlog or sprint receipt by operation_id.", true,
            Schema<Operation>(wire), (ctx, json) =>
            {
                var op = Parse<Operation>(json, wire);
                return JsonSerializer.SerializeToNode(Service(ctx).FindReceipt(op.ProjectId, op.OperationId), wire);
            });
        yield return Write<CreateBacklogItem>("backlog_create", "create", "Create an Epic, Feature, User Story, Task or Bug.");
        yield return Write<CreateStoryWithParents>("backlog_create_story_with_parents", "createStoryWithParents", "Create a story with its parents atomically.");
        yield return Write<ProductBacklogEndpoints.EditData>("backlog_edit", "edit", "Edit an item. Omit sprintId to keep the assignment or send null to clear it.");
        yield return Write<MoveBacklogItem>("backlog_move", "move", "Reorder siblings. A null beforeId moves to the end.");
        yield return Write<ConfigureFlow>("backlog_configure_flow", "configureFlow", "Set states and allowed transitions for an item kind.");
        yield return Write<TransitionBacklogItem>("backlog_transition", "transition", "Change state using the current flow and record the reason.");
        yield return Write<ConfigureSprints>("sprint_configure", "configureSprints", "Set default duration (1-4 weeks) and start weekday (Monday=1).");
        yield return Write<CreateSprint>("sprint_create", "createSprint", "Create a named sprint and optional following periods.");
        yield return Write<RescheduleSprint>("sprint_reschedule", "rescheduleSprint", "Move a sprint and optionally its following periods.");

        Entry Write<T>(string name, string type, string description) where T : class
        {
            string revision = typeof(CalendarChange).IsAssignableFrom(typeof(T)) ? "calendarRevision" : "revision";
            return Define(name, description + $" Use {revision} from board_backlog_read as expected_revision.",
                false, Schema<Change<T>>(wire), (ctx, json) =>
                {
                    // The edit parser must distinguish an omitted sprintId from explicit null.
                    var request = Parse<Change<JsonElement>>(json, wire);
                    var change = ProductBacklogEndpoints.Change(type, request.Data);
                    var receipt = Service(ctx).Execute(new BacklogOperation(request.ProjectId, request.OperationId,
                        request.ExpectedRevision, ctx.User.Identity!.Name!, change));
                    return JsonSerializer.SerializeToNode(receipt, wire);
                });
        }
    }
}
