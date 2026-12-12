using System.Security.Cryptography;
using System.Text.Json;
using Delivery.Applications;
using Delivery.Domains;
using Microsoft.Data.Sqlite;
using ProductBacklog.Domains;

namespace WorkflowBoard.Sqlite;

public sealed class SqliteDelivery : SqliteRepository, IDelivery
{
    public SqliteDelivery(BoardDatabase database) : base(database) { }

    public static void Initialize(BoardDatabase database)
    {
        using var db = database.Open();
        using var cmd = db.CreateCommand();
        cmd.CommandText = """
            CREATE TABLE IF NOT EXISTS deliveries(product_id TEXT PRIMARY KEY REFERENCES products(id), body TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS delivery_operations(product_id TEXT NOT NULL REFERENCES products(id),
                operation_id TEXT NOT NULL, digest TEXT NOT NULL, receipt TEXT NOT NULL, PRIMARY KEY(product_id, operation_id));
            """;
        cmd.ExecuteNonQuery();
    }

    public ProductDelivery Get(Guid productId)
    {
        using var db = Open();
        using var cmd = ProductCommand(db, productId);
        return ReadDelivery(cmd);
    }

    public ItemDelivery GetItem(Guid productId, Guid itemId, string? recipient, string? environment)
    {
        using var db = Open();
        using var transaction = db.BeginTransaction(deferred: true);
        using var cmd = ProductCommand(db, productId);
        cmd.Transaction = transaction;
        return DeliveryProjection.ForItem(ReadDelivery(cmd), itemId, ReadItems(cmd), recipient, environment);
    }

    public DeliveryReceipt? FindReceipt(Guid productId, Guid operationId)
    {
        using var db = Open();
        using var cmd = ProductCommand(db, productId);
        cmd.Parameters.AddWithValue("$op", operationId.ToString());
        return ReadReceipt(cmd, null);
    }

    public DeliveryReceipt Execute(DeliveryOperation operation)
    {
        if (operation.OperationId == Guid.Empty || operation.ExpectedRevision < 0)
            throw new ArgumentException("invalid_delivery_operation");
        var digest = Convert.ToHexString(SHA256.HashData(JsonSerializer.SerializeToUtf8Bytes(new
        {
            operation.Actor, operation.ExpectedRevision, Type = operation.Change.GetType().Name, Data = (object)operation.Change
        })));
        using var db = Open();
        using var tx = db.BeginTransaction(deferred: false);
        using var cmd = ProductCommand(db, operation.ProductId);
        cmd.Transaction = tx;
        cmd.Parameters.AddWithValue("$op", operation.OperationId.ToString());
        var replay = ReadReceipt(cmd, digest);
        if (replay is not null) return replay;
        var current = ReadDelivery(cmd);
        DeliveryReceipt receipt;
        try
        {
            var next = current.Apply(operation.ExpectedRevision, operation.Change, ReadItems(cmd), DateTimeOffset.UtcNow);
            cmd.CommandText = """
                INSERT INTO deliveries(product_id,body) VALUES($id,$body)
                ON CONFLICT(product_id) DO UPDATE SET body=excluded.body
                """;
            cmd.Parameters.AddWithValue("$body", JsonSerializer.Serialize(next));
            cmd.ExecuteNonQuery();
            receipt = new(operation.ProductId, operation.OperationId, true, next.Revision, 200, null);
        }
        catch (Exception ex) when (ex is DeliveryConflict or KeyNotFoundException or ArgumentException)
        {
            var status = ex switch { DeliveryConflict => 409, KeyNotFoundException => 404, _ => 400 };
            receipt = new(operation.ProductId, operation.OperationId, false, current.Revision, status, ex.Message);
        }
        cmd.CommandText = "INSERT INTO delivery_operations(product_id,operation_id,digest,receipt) VALUES($id,$op,$digest,$receipt)";
        cmd.Parameters.AddWithValue("$digest", digest);
        cmd.Parameters.AddWithValue("$receipt", JsonSerializer.Serialize(receipt));
        cmd.ExecuteNonQuery();
        tx.Commit();
        return receipt;
    }

    private static SqliteCommand ProductCommand(SqliteConnection db, Guid productId)
    {
        var cmd = db.CreateCommand();
        cmd.Parameters.AddWithValue("$id", productId.ToString());
        return cmd;
    }

    private static ProductDelivery ReadDelivery(SqliteCommand cmd)
    {
        cmd.CommandText = "SELECT COALESCE(d.body,'{}') FROM products p LEFT JOIN deliveries d ON d.product_id=p.id WHERE p.id=$id";
        return cmd.ExecuteScalar() is string json
            ? JsonSerializer.Deserialize<ProductDelivery>(json)! : throw new KeyNotFoundException("product_not_found");
    }

    private static Dictionary<Guid, ProductItem> ReadItems(SqliteCommand cmd)
    {
        cmd.CommandText = "SELECT backlog FROM products WHERE id=$id";
        var json = (string)cmd.ExecuteScalar()!;
        return JsonSerializer.Deserialize<Backlog>(json)!.Items.ToDictionary(i => i.Id, i => new ProductItem(i.Id, i.Title, i.SourceVersion, i.ParentId));
    }

    private static DeliveryReceipt? ReadReceipt(SqliteCommand cmd, string? digest)
    {
        cmd.CommandText = "SELECT digest,receipt FROM delivery_operations WHERE product_id=$id AND operation_id=$op";
        using var reader = cmd.ExecuteReader();
        if (!reader.Read()) return null;
        if (digest is not null && digest != reader.GetString(0)) throw new DeliveryConflict("operation_payload_conflict");
        return JsonSerializer.Deserialize<DeliveryReceipt>(reader.GetString(1))!;
    }
}
