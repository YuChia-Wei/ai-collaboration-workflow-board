using Microsoft.Data.Sqlite;

namespace SqliteSupport;

public sealed class BoardDatabase
{
    private readonly string _connectionString;

    public BoardDatabase(string path)
    {
        Directory.CreateDirectory(Path.GetDirectoryName(Path.GetFullPath(path))!);
        _connectionString = new SqliteConnectionStringBuilder { DataSource = path }.ToString();
    }

    public SqliteConnection Open()
    {
        var db = new SqliteConnection(_connectionString);
        db.Open();
        return db;
    }
}
