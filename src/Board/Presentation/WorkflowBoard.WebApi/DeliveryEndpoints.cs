using System.Text.Json;
using System.Text.Json.Serialization;
using Delivery.Applications;
using Delivery.Domains;

namespace WorkflowBoard.WebApi;

internal static class DeliveryEndpoints
{
    internal static readonly JsonSerializerOptions Wire = new()
    {
        PropertyNamingPolicy = JsonNamingPolicy.SnakeCaseLower,
        UnmappedMemberHandling = JsonUnmappedMemberHandling.Disallow,
        RespectRequiredConstructorParameters = true,
        RespectNullableAnnotations = true,
        AllowDuplicateProperties = false
    };

    internal static void MapDelivery(this RouteGroupBuilder products)
    {
        var delivery = products.MapGroup("/{id:guid}/delivery");
        delivery.MapGet("/", (Guid id, IDelivery service) => Results.Json(service.Get(id), Wire));
        delivery.MapGet("/milestones", (Guid id, string? recipient, string? environment, IDelivery service) =>
            Results.Json(DeliveryProjection.Milestones(service.Get(id), recipient, environment), Wire));
        delivery.MapGet("/items/{itemId:guid}", (Guid id, Guid itemId, string? recipient, string? environment, IDelivery service) =>
            Results.Json(service.GetItem(id, itemId, recipient, environment), Wire));
        delivery.MapGet("/operations/{operationId:guid}", (Guid id, Guid operationId, IDelivery service) =>
            service.FindReceipt(id, operationId) is { } receipt ? Results.Json(receipt, Wire) : Results.NotFound(new { error = "operation_unknown" }));
        delivery.MapPut("/operations/{operationId:guid}", Execute);
    }

    private static IResult Execute(Guid id, Guid operationId, JsonElement body, HttpContext context, IDelivery service)
    {
        try
        {
            var request = Parse<Request>(body);
            DeliveryChange change = request.Command switch
            {
                "delivery.environment" => Parse<SetEnvironment>(request.Payload),
                "delivery.policy" => Parse<SetPolicy>(request.Payload),
                "delivery.applicability" => Parse<SetApplicability>(request.Payload),
                "delivery.draft" => Parse<DraftHandoff>(request.Payload),
                "delivery.record" => Parse<RecordHandoff>(request.Payload),
                "delivery.attempt" => Parse<RecordAttempt>(request.Payload),
                "delivery.observe" => Parse<ObserveEnvironment>(request.Payload),
                _ => throw new ArgumentException("unsupported_delivery_command")
            };
            var actor = context.User.Identity?.Name ?? throw new InvalidOperationException("Missing Board actor.");
            var receipt = service.Execute(new(id, operationId, request.ExpectedRevision, actor, change));
            return Results.Json(receipt, Wire, statusCode: receipt.Status);
        }
        catch (JsonException) { return Results.BadRequest(new { error = "invalid_delivery_command" }); }
        catch (DeliveryConflict ex) { return Results.Conflict(new { error = ex.Message }); }
    }

    private static T Parse<T>(JsonElement json) where T : class => json.Deserialize<T>(Wire) ?? throw new JsonException();
    private sealed record Request(int ExpectedRevision, string Command, JsonElement Payload);
}
