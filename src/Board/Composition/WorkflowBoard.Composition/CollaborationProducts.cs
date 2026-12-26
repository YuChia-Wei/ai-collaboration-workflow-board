using System.Globalization;
using System.Text.Json;
using System.Text.Json.Nodes;
using Microsoft.Data.Sqlite;
using ProductBacklog.Sqlite;
using ProductRegistry.Applications;
using ProductRegistry.Sqlite;
using SourceObservation.Applications;
using SourceObservation.Sqlite;
using WorkflowCollaboration.Sqlite;

namespace WorkflowBoard.Composition;

internal sealed class CollaborationProducts : ICollaborationProducts
{
    public ProjectListing? Find(SqliteTransaction transaction, Guid id) =>
        SqliteProductRegistry.Find(transaction, id) is { } product ? Listing(product) : null;

    public (IReadOnlyList<ProjectListing> Items, Guid? NextCursor) List(SqliteTransaction transaction, int limit, Guid? cursor)
    {
        var page = SqliteProductRegistry.List(transaction, limit, cursor);
        return (page.Items.Select(Listing).ToArray(), page.NextCursor);
    }

    private static ProjectListing Listing(ProductSummary product) => new(product.Id, product.Name, product.Revision);

    public (int Revision, string? Error) Register(SqliteTransaction transaction, Guid id, bool create, long expectedRevision, string name) =>
        SqliteProductRegistry.Register(transaction, id, create ? RegistrationAction.Create : RegistrationAction.Rename,
            expectedRevision, name);

    public IEnumerable<JsonObject> NativeItems(SqliteTransaction transaction, Guid productId) =>
        SqliteProductBacklog.ReadItems(transaction, productId).Select(item => new JsonObject
        {
            ["source"] = "native",
            ["item_id"] = item.Id.ToString(),
            ["kind"] = item.Kind,
            ["title"] = item.Title,
            ["status"] = item.Status,
            ["source_version"] = item.SourceVersion,
            ["updated_at"] = item.UpdatedAt.UtcDateTime.ToString("yyyy-MM-dd'T'HH:mm:ss.fff'Z'", CultureInfo.InvariantCulture)
        });

    public IEnumerable<JsonObject> ObservedItems(SqliteTransaction transaction, Guid productId) =>
        SqliteProductCatalog.ReadPbis(transaction, productId)
            .Select(item => JsonSerializer.SerializeToNode(item, CatalogJson.Options)!.AsObject());
}
