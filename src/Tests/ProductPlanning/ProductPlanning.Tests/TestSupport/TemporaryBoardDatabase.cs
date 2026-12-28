using Microsoft.Data.Sqlite;
using ProductBacklog.Applications;
using ProductRegistry.Applications;
using ProductBacklog.Sqlite;
using ProductRegistry.Sqlite;
using SqliteSupport;

namespace ProductPlanning.Tests.TestSupport;

/// <summary>
/// Isolated temporary SQLite database fixture for ProductRegistry and ProductBacklog integration tests.
/// </summary>
public sealed class TemporaryBoardDatabase : IDisposable
{
    private readonly string _directoryPath;

    public TemporaryBoardDatabase()
    {
        _directoryPath = Path.Combine(Path.GetTempPath(), "board-planning-tests", Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(_directoryPath);
        DatabasePath = Path.Combine(_directoryPath, "workflow-board.sqlite");
        Database = OpenAndInitialize(DatabasePath);
    }

    public string DatabasePath { get; }
    public BoardDatabase Database { get; private set; }

    public ProductRegistryService CreateRegistryService() =>
        new(new SqliteProductRegistry(Database));

    public ProductBacklogService CreateBacklogService() =>
        new(new SqliteProductBacklog(Database));

    /// <summary>
    /// Opens a fresh BoardDatabase handle pointing to the same SQLite file to verify persistence across restarts.
    /// </summary>
    public TemporaryBoardDatabase Reopen()
    {
        SqliteConnection.ClearAllPools();
        Database = OpenAndInitialize(DatabasePath);
        return this;
    }

    public ProductRegistryService CreateIndependentRegistryService() =>
        new(new SqliteProductRegistry(OpenAndInitialize(DatabasePath)));

    public ProductBacklogService CreateIndependentBacklogService() =>
        new(new SqliteProductBacklog(OpenAndInitialize(DatabasePath)));

    private static BoardDatabase OpenAndInitialize(string path)
    {
        var db = new BoardDatabase(path);
        SqliteProductRegistry.Initialize(db);
        SqliteProductBacklog.Initialize(db);
        return db;
    }

    public void Dispose()
    {
        SqliteConnection.ClearAllPools();
        try
        {
            if (Directory.Exists(_directoryPath))
                Directory.Delete(_directoryPath, recursive: true);
        }
        catch (IOException)
        {
        }
        catch (UnauthorizedAccessException)
        {
        }
    }
}
