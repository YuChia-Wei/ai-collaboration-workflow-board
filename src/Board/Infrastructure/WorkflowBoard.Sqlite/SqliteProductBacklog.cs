using System.Security.Cryptography;
using System.Text.Json;
using Microsoft.Data.Sqlite;
using ProductBacklog.Applications;
using ProductBacklog.Domains;

namespace WorkflowBoard.Sqlite;

public sealed class SqliteProductBacklog : SqliteRepository, IProductBacklog
{
    public SqliteProductBacklog(BoardDatabase database) : base(database)
    {
    }

    public static void Initialize(BoardDatabase database)
    {
        using var db = database.Open();
        using var cmd = db.CreateCommand();
        cmd.CommandText = """
            CREATE TABLE IF NOT EXISTS backlog_operations (
                product_id TEXT NOT NULL, operation_id TEXT NOT NULL, digest TEXT NOT NULL, receipt TEXT NOT NULL,
                PRIMARY KEY (product_id, operation_id)
            )
            """;
        cmd.ExecuteNonQuery();
    }

    public Backlog Get(Guid productId)
    {
        using var db = Open();
        using var cmd = db.CreateCommand();
        cmd.Parameters.AddWithValue("$id", productId.ToString());
        return Read(cmd);
    }

    public BacklogReceipt? FindReceipt(Guid productId, Guid operationId)
    {
        using var db = Open();
        using var cmd = db.CreateCommand();
        cmd.Parameters.AddWithValue("$id", productId.ToString());
        cmd.Parameters.AddWithValue("$op", operationId.ToString());
        return GetReceipt(cmd, null);
    }

    public BacklogReceipt Execute(BacklogOperation operation, DateTimeOffset at)
    {
        var digest = Convert.ToHexString(SHA256.HashData(JsonSerializer.SerializeToUtf8Bytes(new
        {
            operation.Actor, operation.ExpectedRevision, Type = operation.Change.GetType().Name, Data = (object)operation.Change
        })));
        using var db = Open();
        using var transaction = db.BeginTransaction(deferred: false);
        using var cmd = db.CreateCommand();
        cmd.Transaction = transaction;
        cmd.Parameters.AddWithValue("$id", operation.ProductId.ToString());
        cmd.Parameters.AddWithValue("$op", operation.OperationId.ToString());
        var previous = GetReceipt(cmd, digest);
        if (previous is not null)
            return previous;

        var current = Read(cmd);
        BacklogReceipt receipt;
        try
        {
            var next = current.Apply(operation.ExpectedRevision, operation.Change, at, operation.Actor);
            cmd.CommandText = "UPDATE products SET backlog = $backlog WHERE id = $id";
            cmd.Parameters.AddWithValue("$backlog", JsonSerializer.Serialize(next));
            cmd.ExecuteNonQuery();
            receipt = new BacklogReceipt(operation.ProductId, operation.OperationId, true, next.Revision, 200, null);
        }
        catch (Exception error) when (error is BacklogConflict or ArgumentException or KeyNotFoundException)
        {
            var status = error switch { BacklogConflict => 409, KeyNotFoundException => 404, _ => 400 };
            receipt = new BacklogReceipt(operation.ProductId, operation.OperationId, false, current.Revision, status, error.Message);
        }
        cmd.CommandText = """
            INSERT INTO backlog_operations(product_id, operation_id, digest, receipt)
            VALUES ($id, $op, $digest, $receipt)
            """;
        cmd.Parameters.AddWithValue("$digest", digest);
        cmd.Parameters.AddWithValue("$receipt", JsonSerializer.Serialize(receipt));
        cmd.ExecuteNonQuery();
        transaction.Commit();
        return receipt;
    }

    internal static Backlog Read(SqliteCommand cmd)
    {
        cmd.CommandText = "SELECT backlog FROM products WHERE id = $id";
        if (cmd.ExecuteScalar() is not string json)
            throw new KeyNotFoundException("找不到產品。");
        return JsonSerializer.Deserialize<Backlog>(json)!;
    }

    private static BacklogReceipt? GetReceipt(SqliteCommand cmd, string? digest)
    {
        cmd.CommandText = "SELECT digest, receipt FROM backlog_operations WHERE product_id = $id AND operation_id = $op";
        using var reader = cmd.ExecuteReader();
        if (!reader.Read()) return null;
        if (digest is not null && digest != reader.GetString(0))
            throw new BacklogConflict("operation_payload_conflict");
        return JsonSerializer.Deserialize<BacklogReceipt>(reader.GetString(1))!;
    }
}
