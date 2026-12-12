using Microsoft.Data.Sqlite;

namespace WorkflowBoard.Sqlite;

public abstract class SqliteRepository
{
    private readonly BoardDatabase _database;

    private protected SqliteRepository(BoardDatabase database)
    {
        _database = database;
    }

    private protected SqliteConnection Open() => _database.Open();
}
