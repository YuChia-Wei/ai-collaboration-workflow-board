using System.Text.Json.Serialization;
using ProductRegistry.Applications;

namespace WorkflowBoard.WebApi;

internal static class ProductRegistryEndpoints
{
    internal static void MapProductRegistry(this RouteGroupBuilder products)
    {
        products.MapGet("/", (int? limit, Guid? cursor, ProductRegistryService service) =>
            service.List(limit ?? 50, cursor));
        products.MapGet("/{id:guid}", (Guid id, ProductRegistryService service) => service.Get(id));
        products.MapPut("/{id:guid}", (Guid id, RegistrationRequest input, ProductRegistryService service) =>
            Change(id, input, RegistrationAction.Create, service));
        products.MapPut("/{id:guid}/name", (Guid id, RegistrationRequest input, ProductRegistryService service) =>
            Change(id, input, RegistrationAction.Rename, service));
        products.MapGet("/{id:guid}/operations/{operationId:guid}", (Guid id, Guid operationId, ProductRegistryService service) =>
            service.FindReceipt(id, operationId) is { } receipt
                ? Results.Ok(receipt)
                : Results.NotFound(new { error = "operation_unknown" }));
    }

    private static IResult Change(Guid id, RegistrationRequest input, RegistrationAction action, ProductRegistryService service)
    {
        var change = new ProductChange(id, input.OperationId, input.ExpectedRevision, input.Name, action);
        var result = service.Change(change);
        return result.Accepted ? Results.Ok(result)
            : result.Error == "product_not_found" ? Results.NotFound(result) : Results.Conflict(result);
    }

    internal sealed record RegistrationRequest(
        [property: JsonRequired] Guid OperationId,
        [property: JsonRequired] int ExpectedRevision,
        [property: JsonRequired] string Name);
}
