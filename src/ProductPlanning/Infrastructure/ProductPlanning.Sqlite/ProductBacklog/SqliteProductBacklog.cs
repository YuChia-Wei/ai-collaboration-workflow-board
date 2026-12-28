using System.Collections.Immutable;
using System.Security.Cryptography;
using System.Text.Json;
using System.Text.Json.Nodes;
using Microsoft.Data.Sqlite;
using SqliteSupport;
using ProductBacklog.Applications;
using ProductBacklog.Domains;

namespace ProductBacklog.Sqlite;

public sealed class SqliteProductBacklog : SqliteRepository, IProductBacklog
{
    private static readonly JsonSerializerOptions CardJson = new() { Converters = { new SprintIdJsonConverter() } };
    private sealed record BacklogState(int Revision, IImmutableList<Item> Items, IImmutableDictionary<string, ItemFlow>? Flows);

    public SqliteProductBacklog(BoardDatabase database) : base(database)
    {
    }

    public static void Initialize(BoardDatabase database)
    {
        using var db = database.Open();
        using var tx = db.BeginTransaction(deferred: false);
        using var cmd = db.CreateCommand();
        cmd.Transaction = tx;
        cmd.CommandText = """
            CREATE TABLE IF NOT EXISTS backlog_operations (
                product_id TEXT NOT NULL, operation_id TEXT NOT NULL, digest TEXT NOT NULL, receipt TEXT NOT NULL,
                PRIMARY KEY (product_id, operation_id)
            )
            """;
        cmd.ExecuteNonQuery();
        cmd.CommandText = "SELECT 1 FROM sqlite_schema WHERE type='table' AND name='sprint_calendars'";
        if (cmd.ExecuteScalar() is null)
            SplitExistingCalendars(cmd);
        // A previous Board binary must not silently recreate a second calendar on downgrade.
        cmd.CommandText = """
            CREATE TRIGGER IF NOT EXISTS prevent_embedded_calendar
            BEFORE UPDATE OF backlog ON products
            WHEN json_type(NEW.backlog, '$.Sprints') IS NOT NULL
              OR json_type(NEW.backlog, '$.SprintSettings') IS NOT NULL
            BEGIN
                SELECT RAISE(ABORT, 'sprint_calendar_upgrade_required');
            END
            """;
        cmd.ExecuteNonQuery();
        tx.Commit();
    }

    // Creation of the table is the migration marker. DDL, extraction and removal commit together.
    private static void SplitExistingCalendars(SqliteCommand cmd)
    {
        cmd.CommandText = """
            CREATE TABLE sprint_calendars (
                product_id TEXT PRIMARY KEY REFERENCES products(id), body TEXT NOT NULL
            )
            """;
        cmd.ExecuteNonQuery();
        cmd.CommandText = "SELECT id FROM products";
        var keys = new List<string>();
        using (var reader = cmd.ExecuteReader())
            while (reader.Read()) keys.Add(reader.GetString(0));

        foreach (var key in keys)
        {
            cmd.Parameters.Clear();
            cmd.Parameters.AddWithValue("$id", key);
            cmd.CommandText = "SELECT backlog FROM products WHERE id = $id";
            var json = (string)cmd.ExecuteScalar()!;
            var source = JsonNode.Parse(json)!.AsObject();
            var revision = source["Revision"]!.GetValue<int>();
            var stored = JsonSerializer.Deserialize<BacklogState>(json, CardJson)!;
            if (revision == 0 && stored.Items.Count == 0 && !source.ContainsKey("SprintSettings") && !source.ContainsKey("Sprints")) continue;

            // The former shared revision is the last observed version of BOTH sets of facts.
            var settings = source["SprintSettings"]?.Deserialize<SprintSettings>() ?? new SprintSettings(2, 1);
            var periods = source["Sprints"]?.Deserialize<ImmutableList<Sprint>>() ?? ImmutableList<Sprint>.Empty;
            var calendar = SprintCalendar.Restore(Guid.Parse(key), revision, settings, periods);
            var scheduled = periods.Select(s => s.Id).ToHashSet();
            if (stored.Items.Any(item => item.SprintId is { } id && !scheduled.Contains(id.Value)))
                throw new InvalidDataException("待辦項目參照了不存在的 Sprint，已取消轉換。");
            SqliteSprintCalendar.Write(cmd, calendar);
            source.Remove("SprintSettings");
            source.Remove("Sprints");
            WriteBacklog(cmd, source.ToJsonString());
        }
    }

    public BacklogView Get(Guid productId)
    {
        using var db = Open();
        using var cmd = db.CreateCommand();
        using var tx = db.BeginTransaction(deferred: true);
        cmd.Transaction = tx;
        cmd.Parameters.AddWithValue("$id", productId.ToString());
        var backlog = Read(cmd);
        var calendar = SqliteSprintCalendar.Read(cmd);
        tx.Commit();
        return new BacklogView(backlog.Revision, backlog.Items, backlog.Flows,
            calendar.Revision, calendar.SprintSettings, calendar.Sprints);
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

        var receipt = operation.Change switch
        {
            CalendarChange change => ApplyCalendar(cmd, operation, change),
            BacklogChange change => ApplyBacklog(cmd, operation, change, at),
            _ => throw new ArgumentException("不支援的規劃操作。")
        };
        cmd.CommandText = """
            INSERT INTO backlog_operations(product_id, operation_id, digest, receipt)
            VALUES ($id, $op, $digest, $receipt)
            """;
        cmd.Parameters.AddWithValue("$digest", digest);
        cmd.Parameters.AddWithValue("$receipt", JsonSerializer.Serialize(receipt));
        if (cmd.ExecuteNonQuery() != 1)
            throw new InvalidOperationException("待辦操作回條未寫入，已中止提交。");
        transaction.Commit();
        return receipt;
    }

    private static BacklogReceipt ApplyCalendar(SqliteCommand cmd, BacklogOperation op, CalendarChange change)
    {
        var calendar = SqliteSprintCalendar.Read(cmd);
        SprintCalendar next;
        try
        {
            next = calendar.Apply(op.ExpectedRevision, change);
        }
        catch (Exception error) when (error is BacklogConflict or ArgumentException or KeyNotFoundException)
        {
            return Rejected(op, calendar.Revision, error);
        }
        SqliteSprintCalendar.Write(cmd, next);
        return new BacklogReceipt(op.ProductId, op.OperationId, true, next.Revision, 200, null);
    }

    private static BacklogReceipt ApplyBacklog(SqliteCommand cmd, BacklogOperation op, BacklogChange change, DateTimeOffset at)
    {
        var backlog = Read(cmd);
        var selection = op.RequestedSprint is Guid sprintId ? SqliteSprintCalendar.Read(cmd).Find(sprintId) : null;
        Backlog next;
        try
        {
            next = backlog.Apply(op.ExpectedRevision, change, at, op.Actor, selection);
        }
        catch (Exception error) when (error is BacklogConflict or ArgumentException or KeyNotFoundException)
        {
            return Rejected(op, backlog.Revision, error);
        }
        WriteBacklog(cmd, JsonSerializer.Serialize(new BacklogState(next.Revision, next.Items, next.Flows), CardJson));
        return new BacklogReceipt(op.ProductId, op.OperationId, true, next.Revision, 200, null);
    }

    private static BacklogReceipt Rejected(BacklogOperation op, int revision, Exception error)
    {
        var status = error switch { BacklogConflict => 409, KeyNotFoundException => 404, _ => 400 };
        return new BacklogReceipt(op.ProductId, op.OperationId, false, revision, status, error.Message);
    }

    private static void WriteBacklog(SqliteCommand cmd, string json)
    {
        cmd.CommandText = "UPDATE products SET backlog = $backlog WHERE id = $id";
        cmd.Parameters.AddWithValue("$backlog", json);
        if (cmd.ExecuteNonQuery() != 1)
            throw new InvalidOperationException("產品待辦未寫入，已中止提交。");
    }

    public static IReadOnlyList<Item> ReadItems(SqliteTransaction transaction, Guid productId)
    {
        using var cmd = CreateCommand(transaction);
        cmd.Parameters.AddWithValue("$id", productId.ToString());
        return Read(cmd).Items;
    }

    private static Backlog Read(SqliteCommand cmd)
    {
        cmd.CommandText = "SELECT backlog FROM products WHERE id = $id";
        if (cmd.ExecuteScalar() is not string json)
            throw new KeyNotFoundException("找不到產品。");
        var stored = JsonSerializer.Deserialize<BacklogState>(json, CardJson)!;
        return Backlog.Restore(Guid.Parse((string)cmd.Parameters["$id"].Value!), stored.Revision, stored.Items, stored.Flows);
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
