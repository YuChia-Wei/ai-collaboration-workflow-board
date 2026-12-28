using Delivery.Applications;
using Delivery.Domains;
using Delivery.Sqlite;
using ProductBacklog.Applications;
using ProductBacklog.Sqlite;
using ProductRegistry.Applications;
using ProductRegistry.Sqlite;
using SourceArchive.Applications;
using SourceArchive.Sqlite;
using SourceObservation.Applications;
using SourceObservation.Sqlite;
using SqliteSupport;
using WorkflowCollaboration.Applications;
using WorkflowCollaboration.Sqlite;
using WorkRecords.Applications;
using WorkRecords.Sqlite;

namespace WorkflowBoard.Composition;

public sealed class BoardStorage
{
    public IProductRegistry Registry { get; }
    public IProductBacklog Backlog { get; }
    public IProductCatalog Catalog { get; }
    public ISourceReplica Replicas { get; }
    public IDelivery Delivery { get; }
    public ICollaborationStore Collaboration { get; }
    public IWorkRecords Records { get; }

    public BoardStorage(string path)
    {
        var database = new BoardDatabase(path);
        SqliteProductRegistry.Initialize(database);
        SqliteProductBacklog.Initialize(database);
        SqliteProductCatalog.Initialize(database);
        SqliteDelivery.Initialize(database);
        SqliteCollaboration.Initialize(database);
        SqliteWorkRecords.Initialize(database);
        SqliteSourceReplica.Initialize(database);

        Registry = new SqliteProductRegistry(database);
        Backlog = new SqliteProductBacklog(database);
        Catalog = new SqliteProductCatalog(database);
        Replicas = new SqliteSourceReplica(database);
        Delivery = CreateDelivery(database);
        Collaboration = CreateCollaboration(database);
        Records = new SqliteWorkRecords(database);
    }

    public static IDelivery CreateDelivery(BoardDatabase database) =>
        new SqliteDelivery(database, (transaction, productId) => SqliteProductBacklog.ReadItems(transaction, productId)
            .ToDictionary(item => item.Id, item => new ProductItem(item.Id, item.Title, item.SourceVersion, item.ParentId)));

    public static ICollaborationStore CreateCollaboration(BoardDatabase database, TimeProvider? clock = null) =>
        new SqliteCollaboration(database, new CollaborationProducts(), clock);
}
