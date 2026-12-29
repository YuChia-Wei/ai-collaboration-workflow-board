using Delivery.Applications;
using Delivery.Domains;
using Delivery.Sqlite;
using Microsoft.Data.Sqlite;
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

    public BoardStorage(string path) : this(path, desktop: false) { }

    public static BoardStorage OpenDesktop(string path, bool create)
    {
        // A workspace marker alone cannot distinguish a desktop file from an unrelated replacement.
        // Check the SQLite header before running any adapter's schema initialization.
        const int desktopId = 1463960625;
        if (create)
            File.Open(path, FileMode.CreateNew, FileAccess.Write, FileShare.None).Dispose();
        using (var connection = new SqliteConnection(new SqliteConnectionStringBuilder
        {
            DataSource = path, Mode = create ? SqliteOpenMode.ReadWrite : SqliteOpenMode.ReadOnly, Pooling = false
        }.ToString()))
        {
            connection.Open();
            using var command = connection.CreateCommand();
            if (create)
            {
                command.CommandText = $"PRAGMA application_id = {desktopId}";
                command.ExecuteNonQuery();
            }
            command.CommandText = "PRAGMA application_id";
            if (command.ExecuteScalar() is not long marker || marker != desktopId)
                throw new InvalidDataException("這不是 Workflow Board 桌面版資料庫，已保留原檔。");
        }
        return new(path, desktop: true);
    }

    private BoardStorage(string path, bool desktop)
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
        Records = desktop ? SqliteWorkRecords.ForDesktop(database) : new SqliteWorkRecords(database);
    }

    public static IDelivery CreateDelivery(BoardDatabase database) =>
        new SqliteDelivery(database, (transaction, productId) => SqliteProductBacklog.ReadItems(transaction, productId)
            .ToDictionary(item => item.Id, item => new ProductItem(item.Id, item.Title, item.SourceVersion, item.ParentId)));

    public static ICollaborationStore CreateCollaboration(BoardDatabase database, TimeProvider? clock = null) =>
        new SqliteCollaboration(database, new CollaborationProducts(), clock);
}
