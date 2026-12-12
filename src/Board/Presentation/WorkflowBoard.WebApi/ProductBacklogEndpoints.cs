using System.Text.Json;
using System.Text.Json.Serialization;
using ProductBacklog.Applications;
using ProductBacklog.Domains;

namespace WorkflowBoard.WebApi;

internal static class ProductBacklogEndpoints
{
    private static readonly JsonSerializerOptions PayloadOptions = new(JsonSerializerDefaults.Web)
    {
        PropertyNameCaseInsensitive = false,
        NumberHandling = JsonNumberHandling.Strict,
        UnmappedMemberHandling = JsonUnmappedMemberHandling.Disallow,
        RespectRequiredConstructorParameters = true,
        RespectNullableAnnotations = true,
        AllowDuplicateProperties = false
    };

    internal static void MapProductBacklog(this RouteGroupBuilder products)
    {
        var group = products.MapGroup("/{id:guid}/backlog");
        group.MapGet("/", (Guid id, ProductBacklogService service) => service.GetBacklog(id));
        group.MapGet("/operations/{operationId:guid}", (Guid id, Guid operationId, ProductBacklogService service) =>
            service.FindReceipt(id, operationId) is { } receipt
                ? Results.Ok(receipt)
                : Results.NotFound(new { error = "operation_unknown" }));
        group.MapPut("/operations/{operationId:guid}", Execute);
    }

    private static IResult Execute(Guid id, Guid operationId, JsonElement body, HttpContext context, ProductBacklogService service)
    {
        try
        {
            var input = Parse<Request>(body);
            PlanningChange change = input.Type switch
            {
                "create" => Parse<CreateBacklogItem>(input.Data),
                "createStoryWithParents" => Parse<CreateStoryWithParents>(input.Data),
                "edit" => ParseEdit(input.Data),
                "move" => Parse<MoveBacklogItem>(input.Data),
                "configureSprints" => Parse<ConfigureSprints>(input.Data),
                "createSprint" => ParseSprint(input.Data),
                "rescheduleSprint" => Parse<RescheduleSprint>(input.Data),
                "configureFlow" => Parse<ConfigureFlow>(input.Data),
                "transition" => Parse<TransitionBacklogItem>(input.Data),
                _ => throw new ArgumentException("不支援的待辦操作。")
            };
            var actor = context.User.Identity?.Name ?? throw new InvalidOperationException("Missing Board actor.");
            var receipt = service.Execute(new BacklogOperation(id, operationId, input.ExpectedRevision, actor, change));
            return Results.Json(receipt, statusCode: receipt.Status);
        }
        catch (JsonException)
        {
            return Results.BadRequest(new { error = "待辦操作欄位不正確。" });
        }
    }

    private static T Parse<T>(JsonElement value) where T : class =>
        value.Deserialize<T>(PayloadOptions) ?? throw new JsonException();

    private static CreateSprint ParseSprint(JsonElement data)
    {
        var command = Parse<CreateSprint>(data);
        if (command.Following is null && data.TryGetProperty("following", out _))
            throw new JsonException();
        return command;
    }

    private static EditBacklogItem ParseEdit(JsonElement data)
    {
        var edit = Parse<EditData>(data);
        return new EditBacklogItem(edit.ItemId, edit.Title, edit.Description, edit.RelatedStoryId,
            edit.ExpectedBehavior, edit.ActualBehavior, edit.SprintId, data.TryGetProperty("sprintId", out _), edit.Status);
    }

    private sealed record Request(int ExpectedRevision, string Type, JsonElement Data);
    private sealed record EditData(Guid ItemId, string Title, string Description, Guid? RelatedStoryId,
        string ExpectedBehavior, string ActualBehavior, Guid? SprintId = null, string? Status = null);
}
