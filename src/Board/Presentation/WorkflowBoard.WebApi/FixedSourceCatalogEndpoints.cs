using SourceArchive.Files;

namespace WorkflowBoard.WebApi;

internal static class FixedSourceCatalogEndpoints
{
    internal static void MapFixedSourceCatalog(this WebApplication app)
    {
        var catalog = app.MapGroup("/api/local/source-catalog");
        catalog.AddEndpointFilter(async (context,next) =>
        {
            try { return await next(context); }
            catch (FixedCatalogFault e) { return Results.Json(new {error=e.Code},statusCode:e.Status); }
        });
        catalog.MapGet("/status", (FixedSourceCatalog catalog) => catalog.Status());
        catalog.MapGet("/workflows", (FixedSourceCatalog catalog, string? q, string? status, string? kind,
            string? skill, string? source, int? offset, int? limit) => catalog.List(q,status,kind,skill,source,offset??0,limit??30));
        catalog.MapGet("/workflow", (FixedSourceCatalog catalog, string dataset, string source, string workflow) =>
            catalog.Detail(dataset,source,workflow));
        catalog.MapGet("/document", (FixedSourceCatalog catalog, string dataset, string source, string workflow,
            string doc, int revision, string hash) => catalog.Document(dataset,source,workflow,doc,revision,hash));
        catalog.MapPost("/import", () => Results.StatusCode(403));
    }
}
