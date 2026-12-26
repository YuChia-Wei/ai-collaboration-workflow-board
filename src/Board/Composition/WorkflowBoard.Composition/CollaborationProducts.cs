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

    public (IEnumerable<ProjectListing> Items, Guid? NextCursor) List(SqliteTransaction transaction, int limit, Guid? cursor)
    {
        var page = SqliteProductRegistry.List(transaction, limit, cursor);
        // The registry has closed its reader. Project only the materialized page, as the caller builds its response.
        return (page.Items.Select(Listing), page.NextCursor);
    }

    private static ProjectListing Listing(ProductSummary product) => new(product.Id, product.Name, product.Revision);

    public (int Revision, string? Error) Register(SqliteTransaction transaction, Guid id, bool create, long expectedRevision, string name) =>
        SqliteProductRegistry.Register(transaction, id, create ? RegistrationAction.Create : RegistrationAction.Rename,
            expectedRevision, name);

    public IEnumerable<JsonObject> NativeItems(SqliteTransaction transaction, Guid productId, IReadOnlySet<Guid> ids) =>
        SqliteProductBacklog.ReadItems(transaction, productId).Where(item => ids.Contains(item.Id)).Select(item => new JsonObject
        {
            ["source"] = "native",
            ["item_id"] = item.Id.ToString(),
            ["kind"] = item.Kind,
            ["title"] = item.Title,
            ["status"] = item.Status,
            ["source_version"] = item.SourceVersion,
            ["updated_at"] = item.UpdatedAt.UtcDateTime.ToString("yyyy-MM-dd'T'HH:mm:ss.fff'Z'", CultureInfo.InvariantCulture)
        });

    public IEnumerable<JsonObject> ObservedItems(SqliteTransaction transaction, Guid productId,
        IReadOnlySet<(string Repository, string Issue)> ids) =>
        SqliteProductCatalog.ReadPbis(transaction, productId)
            .Where(item => ids.Contains((item.RepositoryId, item.IssueId)))
            .Select(item => JsonSerializer.SerializeToNode(item, CatalogJson.Options)!.AsObject());
}
