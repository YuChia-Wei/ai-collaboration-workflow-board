using Microsoft.Data.Sqlite;

namespace WorkflowBoard.Sqlite;

public sealed class BoardDatabase
{
    private readonly string _connectionString;

    public BoardDatabase(string path)
    {
        Directory.CreateDirectory(Path.GetDirectoryName(Path.GetFullPath(path))!);
        _connectionString = new SqliteConnectionStringBuilder { DataSource = path }.ToString();
        using var db = Open();
        using var cmd = db.CreateCommand();
        cmd.CommandText = "CREATE TABLE IF NOT EXISTS products (id TEXT PRIMARY KEY, name TEXT NOT NULL, revision INTEGER NOT NULL DEFAULT 1, backlog TEXT NOT NULL DEFAULT '{\"Revision\":0,\"Items\":[]}')";
        cmd.ExecuteNonQuery();
    }

    internal SqliteConnection Open()
    {
        var db = new SqliteConnection(_connectionString);
        db.Open();
        return db;
    }
}
