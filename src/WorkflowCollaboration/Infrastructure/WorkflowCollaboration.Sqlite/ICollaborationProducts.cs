using System.Text.Json.Nodes;
using Microsoft.Data.Sqlite;

namespace WorkflowCollaboration.Sqlite;

public sealed record ProjectListing(Guid Id, string Name, int Revision);

// Use the supplied transaction for every read and write. The workflow owns commit and rollback.
public interface ICollaborationProducts
{
    ProjectListing? Find(SqliteTransaction transaction, Guid id);
    (IReadOnlyList<ProjectListing> Items, Guid? NextCursor) List(SqliteTransaction transaction, int limit, Guid? cursor);
    (int Revision, string? Error) Register(SqliteTransaction transaction, Guid id, bool create, long expectedRevision, string name);
    IEnumerable<JsonObject> NativeItems(SqliteTransaction transaction, Guid productId);
    IEnumerable<JsonObject> ObservedItems(SqliteTransaction transaction, Guid productId);
}
