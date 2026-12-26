using Microsoft.Data.Sqlite;

namespace SqliteSupport;

public abstract class SqliteRepository
{
    private readonly BoardDatabase _database;

    protected SqliteRepository(BoardDatabase database)
    {
        _database = database;
    }

    protected SqliteConnection Open() => _database.Open();

    protected static SqliteCommand CreateCommand(SqliteTransaction transaction)
    {
        var connection = transaction.Connection ?? throw new InvalidOperationException("The transaction has ended.");
        var command = connection.CreateCommand();
        command.Transaction = transaction;
        return command;
    }
}
