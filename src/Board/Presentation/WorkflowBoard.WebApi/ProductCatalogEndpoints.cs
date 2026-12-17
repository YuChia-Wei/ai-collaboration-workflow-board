using System.Text.Json;
using SourceObservation.Applications;
using SourceObservation.Domains;
using WorkflowBoard.Sqlite;

namespace WorkflowBoard.WebApi;

internal static class ProductCatalogEndpoints
{
    internal static void MapProductCatalog(this RouteGroupBuilder products)
    {
        var catalog = products.MapGroup("/{id:guid}/catalog");
        catalog.MapGet("/", (Guid id, IProductCatalog store) => Results.Json(store.Read(id), SqliteProductCatalog.Wire));
        catalog.MapGet("/operations/{operationId:guid}", (Guid id, Guid operationId, IProductCatalog store) =>
            store.Find(id, operationId) is { } receipt ? Results.Ok(receipt) : Results.NotFound(new { error = "operation_unknown" }));
        catalog.MapPut("/operations/{operationId:guid}", Replace);
    }

    private sealed record Replacement(int ExpectedRevision, CatalogObservation Catalog);

    private static IResult Replace(Guid id, Guid operationId, JsonElement body, HttpContext context, IProductCatalog store)
    {
        try
        {
            var input = body.Deserialize<Replacement>(SqliteProductCatalog.Wire);
            if (input?.Catalog is null) return Results.BadRequest(new { error = "invalid_catalog" });
            var receipt = store.Replace(id, operationId, input.ExpectedRevision, input.Catalog, context.User.Identity!.Name!);
            return Results.Json(receipt, statusCode: receipt.Status);
        }
        catch (JsonException)
        {
            return Results.BadRequest(new { error = "invalid_catalog" });
        }
    }
}
