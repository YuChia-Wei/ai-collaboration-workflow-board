using System.Security.Cryptography;
using System.Text.Json;
using Microsoft.Data.Sqlite;
using SqliteSupport;
using ProductRegistry.Applications;
using ProductRegistry.Domains;

namespace ProductRegistry.Sqlite;

public sealed class SqliteProductRegistry : SqliteRepository, IProductRegistry
{
    // The driver binds object values. Only the fixed, bounded set of legal page sizes is shared.
    private static readonly object[] PageSizes = Enumerable.Range(1, ProductRegistryService.MaximumPageSize)
        .Select(static size => (object)size).ToArray();

    public SqliteProductRegistry(BoardDatabase database) : base(database)
    {
    }

    public static void Initialize(BoardDatabase database)
    {
        using var db = database.Open();
        using var cmd = db.CreateCommand();
        cmd.CommandText = """
            CREATE TABLE IF NOT EXISTS products (
                id TEXT PRIMARY KEY, name TEXT NOT NULL, revision INTEGER NOT NULL DEFAULT 1,
                backlog TEXT NOT NULL DEFAULT '{"Revision":0,"Items":[]}'
            );
            CREATE TABLE IF NOT EXISTS registry_operations (
                product_id TEXT NOT NULL, operation_id TEXT NOT NULL,
                digest TEXT NOT NULL, receipt TEXT NOT NULL,
                PRIMARY KEY (product_id, operation_id)
            );
            CREATE TABLE IF NOT EXISTS registry_pages (
                cursor TEXT PRIMARY KEY, page_size INTEGER NOT NULL, after_id TEXT NOT NULL,
                UNIQUE(page_size, after_id)
            );
            """;
        cmd.ExecuteNonQuery();
    }

    public ProductPage List(int limit, Guid? cursor)
    {
        using var db = Open();
        using var cmd = db.CreateCommand();
        return List(cmd, limit, cursor);
    }

    public static ProductPage List(SqliteTransaction transaction, int limit, Guid? cursor)
    {
        using var cmd = CreateCommand(transaction);
        return List(cmd, limit, cursor);
    }

    private static ProductPage List(SqliteCommand cmd, int limit, Guid? cursor)
    {
        if (limit < 1 || limit > PageSizes.Length) throw new ArgumentOutOfRangeException(nameof(limit));
        cmd.Parameters.AddWithValue("$limit", PageSizes[limit - 1]);
        var afterId = "";
        if (cursor.HasValue)
        {
            cmd.CommandText = "SELECT after_id FROM registry_pages WHERE cursor = $cursor AND page_size = $limit";
            cmd.Parameters.AddWithValue("$cursor", cursor.Value.ToString());
            afterId = cmd.ExecuteScalar() as string ?? throw new ArgumentException("分頁位置無效，請重新開啟產品目錄。");
        }

        cmd.CommandText = "SELECT id, name, revision FROM products WHERE id > $after ORDER BY id LIMIT $limit + 1";
        cmd.Parameters.AddWithValue("$after", afterId);
        var page = new List<ProductSummary>();
        using (var rows = cmd.ExecuteReader())
            while (rows.Read())
                page.Add(ProductSummary.From(ReadProduct(rows)));
        if (page.Count <= limit)
            return new ProductPage(page, null);

        page.RemoveAt(limit);
        cmd.CommandText = """
            INSERT INTO registry_pages(cursor, page_size, after_id) VALUES ($next, $limit, $last)
            ON CONFLICT(page_size, after_id) DO UPDATE SET after_id = excluded.after_id
            RETURNING cursor
            """;
        cmd.Parameters.AddWithValue("$next", Guid.NewGuid().ToString());
        cmd.Parameters.AddWithValue("$last", page[^1].Id.ToString());
        return new ProductPage(page, Guid.Parse((string)cmd.ExecuteScalar()!));
    }

    public Product? Get(Guid id)
    {
        using var db = Open();
        using var cmd = db.CreateCommand();
        cmd.Parameters.AddWithValue("$id", id.ToString());
        return GetProduct(cmd);
    }

    public RegistrationReceipt? FindReceipt(Guid productId, Guid operationId)
    {
        using var db = Open();
        using var cmd = db.CreateCommand();
        BindOperation(cmd, productId, operationId);
        return GetReceipt(cmd, null);
    }

    public RegistrationReceipt Change(ProductChange command, Func<Product?, RegistrationReceipt> decide)
    {
        var digest = Convert.ToHexString(SHA256.HashData(JsonSerializer.SerializeToUtf8Bytes(command)));
        using var db = Open();
        using var tx = db.BeginTransaction(deferred: false);
        using var cmd = db.CreateCommand();
        cmd.Transaction = tx;
        BindOperation(cmd, command.ProductId, command.OperationId);
        var previous = GetReceipt(cmd, digest);
        if (previous is not null)
            return previous;

        var current = GetProduct(cmd);
        var receipt = decide(current);
        if (receipt.Product is { } product)
            WriteProduct(cmd, product, current is null);
        cmd.CommandText = "INSERT INTO registry_operations VALUES ($id, $op, $digest, $receipt)";
        cmd.Parameters.AddWithValue("$digest", digest);
        cmd.Parameters.AddWithValue("$receipt", JsonSerializer.Serialize(receipt));
        if (cmd.ExecuteNonQuery() != 1) throw new InvalidDataException("registry_receipt_not_saved");
        tx.Commit();
        return receipt;
    }

    public static ProductSummary? Find(SqliteTransaction transaction, Guid id)
    {
        using var cmd = CreateCommand(transaction);
        cmd.Parameters.AddWithValue("$id", id.ToString());
        return GetProduct(cmd) is { } product ? ProductSummary.From(product) : null;
    }

    // The caller owns the transaction and the operation receipt. The registry
    // still makes the decision and is the only writer of product identity.
    public static (int Revision, string? Error) Register(SqliteTransaction transaction, Guid id,
        RegistrationAction action, long expectedRevision, string name)
    {
        using var cmd = CreateCommand(transaction);
        cmd.Parameters.AddWithValue("$id", id.ToString());
        var current = GetProduct(cmd);
        try
        {
            var decision = ProductRegistryService.Decide(id, action, expectedRevision, name, current);
            if (decision.Product is not { } product)
                return (current?.Revision ?? 0, decision.Error);

            WriteProduct(cmd, product, action == RegistrationAction.Create);
            return (product.Revision, null);
        }
        catch (ArgumentException)
        {
            return (current?.Revision ?? 0, "invalid_name");
        }
    }

    private static void WriteProduct(SqliteCommand cmd, ProductSummary product, bool create)
    {
        cmd.CommandText = create
            ? "INSERT INTO products(id, name, revision) VALUES ($id,$name,$revision)"
            : "UPDATE products SET name = $name, revision = $revision WHERE id = $id AND revision = $previous";
        if (!create) cmd.Parameters.AddWithValue("$previous", product.Revision - 1);
        cmd.Parameters.AddWithValue("$name", product.Name);
        cmd.Parameters.AddWithValue("$revision", product.Revision);
        if (cmd.ExecuteNonQuery() != 1) throw new InvalidDataException("registry_change_not_saved");
    }

    private static Product ReadProduct(SqliteDataReader reader) =>
        Product.Restore(Guid.Parse(reader.GetString(0)), reader.GetString(1), reader.GetInt32(2));

    private static Product? GetProduct(SqliteCommand cmd)
    {
        cmd.CommandText = "SELECT id, name, revision FROM products WHERE id = $id";
        using var reader = cmd.ExecuteReader();
        return reader.Read() ? ReadProduct(reader) : null;
    }

    private static void BindOperation(SqliteCommand cmd, Guid productId, Guid operationId)
    {
        cmd.Parameters.AddWithValue("$id", productId.ToString());
        cmd.Parameters.AddWithValue("$op", operationId.ToString());
    }

    private static RegistrationReceipt? GetReceipt(SqliteCommand cmd, string? digest)
    {
        cmd.CommandText = "SELECT digest, receipt FROM registry_operations WHERE product_id = $id AND operation_id = $op";
        using var reader = cmd.ExecuteReader();
        if (!reader.Read())
            return null;
        if (digest is not null && reader.GetString(0) != digest)
            throw new ProductIdentityConflict("operation_payload_conflict");
        return JsonSerializer.Deserialize<RegistrationReceipt>(reader.GetString(1))!;
    }
}
