using Microsoft.Data.Sqlite;
using SqliteSupport;
using System.Security.Cryptography;
using System.Text.Json;
using SourceObservation.Applications;
using SourceObservation.Domains;

namespace SourceObservation.Sqlite;

public sealed class SqliteProductCatalog(BoardDatabase database) : SqliteRepository(database), IProductCatalog
{
    public static void Initialize(BoardDatabase database)
    {
        using var db = database.Open();
        using var cmd = db.CreateCommand();
        cmd.CommandText = """
            CREATE TABLE IF NOT EXISTS product_catalog (product_id TEXT PRIMARY KEY, snapshot TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS catalog_operations (product_id TEXT NOT NULL, operation_id TEXT NOT NULL,
                digest TEXT NOT NULL, receipt TEXT NOT NULL, PRIMARY KEY(product_id,operation_id));
            """;
        cmd.ExecuteNonQuery();
    }

    public CatalogSnapshot Read(Guid product)
    {
        using var db = Open();
        using var cmd = db.CreateCommand();
        cmd.Parameters.AddWithValue("$id", product.ToString());
        return Read(cmd);
    }

    public static IReadOnlyList<ObservedPbi> ReadPbis(SqliteTransaction transaction, Guid productId)
    {
        using var cmd = CreateCommand(transaction);
        cmd.Parameters.AddWithValue("$id", productId.ToString());
        return Read(cmd).Pbis;
    }

    private static CatalogSnapshot Read(SqliteCommand cmd)
    {
        cmd.CommandText = "SELECT c.snapshot FROM products p LEFT JOIN product_catalog c ON p.id=c.product_id WHERE p.id=$id";
        return cmd.ExecuteScalar() switch
        {
            null => throw new KeyNotFoundException("product_not_found"),
            DBNull => CatalogSnapshot.Empty,
            string value => JsonSerializer.Deserialize<CatalogSnapshot>(value, CatalogJson.Options)!,
            _ => throw new InvalidDataException("invalid_stored_catalog")
        };
    }

    public CatalogReceipt Replace(Guid product, Guid operation, int expectedRevision, CatalogObservation observation, string actor)
    {
        if (operation == Guid.Empty || expectedRevision < 0) throw new ArgumentException("invalid_operation");
        var digest = Convert.ToHexString(SHA256.HashData(JsonSerializer.SerializeToUtf8Bytes(new { actor, expectedRevision, observation }, CatalogJson.Options)));
        using var db = Open();
        using var tx = db.BeginTransaction(deferred: false);
        using var cmd = db.CreateCommand();
        cmd.Transaction = tx;
        cmd.Parameters.AddWithValue("$id", product.ToString());
        cmd.Parameters.AddWithValue("$op", operation.ToString());
        if (Find(cmd, digest) is { } prior) return prior;
        var snapshot = Read(cmd);
        CatalogReceipt receipt;
        try
        {
            var next = snapshot.Replace(expectedRevision, observation);
            cmd.CommandText = "INSERT INTO product_catalog VALUES ($id,$snapshot) ON CONFLICT(product_id) DO UPDATE SET snapshot=excluded.snapshot";
            cmd.Parameters.AddWithValue("$snapshot", JsonSerializer.Serialize(next, CatalogJson.Options));
            cmd.ExecuteNonQuery();
            receipt = new(product, operation, next.Revision, true, 200, null);
        }
        catch (Exception e) when (e is ArgumentException or CatalogConflict)
        {
            receipt = new(product, operation, snapshot.Revision, false, e is CatalogConflict ? 409 : 400, e.Message);
        }
        cmd.CommandText = "INSERT INTO catalog_operations VALUES ($id,$op,$digest,$receipt)";
        cmd.Parameters.AddWithValue("$digest", digest);
        cmd.Parameters.AddWithValue("$receipt", JsonSerializer.Serialize(receipt, CatalogJson.Options));
        cmd.ExecuteNonQuery();
        tx.Commit();
        return receipt;
    }

    public CatalogReceipt? Find(Guid product, Guid operation)
    {
        using var db = Open();
        using var cmd = db.CreateCommand();
        cmd.Parameters.AddWithValue("$id", product.ToString());
        cmd.Parameters.AddWithValue("$op", operation.ToString());
        return Find(cmd, null);
    }

    private static CatalogReceipt? Find(SqliteCommand cmd, string? digest)
    {
        cmd.CommandText = "SELECT digest,receipt FROM catalog_operations WHERE product_id=$id AND operation_id=$op";
        using var reader = cmd.ExecuteReader();
        if (!reader.Read()) return null;
        if (digest is not null && reader.GetString(0) != digest) throw new CatalogConflict("operation_payload_conflict");
        return JsonSerializer.Deserialize<CatalogReceipt>(reader.GetString(1), CatalogJson.Options);
    }
}
