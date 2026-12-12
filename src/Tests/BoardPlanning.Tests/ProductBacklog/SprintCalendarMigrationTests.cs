using System.Security.Cryptography;
using System.Text.Json;
using BoardPlanning.Tests.TestSupport;
using Microsoft.Data.Sqlite;
using ProductBacklog.Applications;
using ProductBacklog.Domains;
using WorkflowBoard.Sqlite;
using Xunit;

namespace BoardPlanning.Tests.ProductBacklog;

public sealed class SprintCalendarMigrationTests : IDisposable
{
    private readonly TemporaryBoardDatabase _fixture = new();
    private readonly Guid _product = Guid.NewGuid();
    private readonly Guid _item = Guid.NewGuid();
    private readonly Guid _sprint = Guid.NewGuid();
    private readonly Guid _operation = Guid.NewGuid();
    private readonly DateOnly _start = new(2026, 12, 28);
    private readonly BoardDatabase _database;
    private readonly SqliteConnection _connection;
    private readonly string _legacy;

    public SprintCalendarMigrationTests()
    {
        var path = Path.ChangeExtension(_fixture.DatabasePath, ".legacy.sqlite");
        _database = new BoardDatabase(path);
        _connection = new SqliteConnection(new SqliteConnectionStringBuilder { DataSource = path }.ToString());
        _connection.Open();

        // Use the old wire and storage shape, independent of the current serializers.
        var period = new { SprintId = _sprint, Name = "年末", StartDate = _start };
        var intent = new { Actor = "planner", ExpectedRevision = 0, Type = "CreateSprint", Data = period };
        var digest = Convert.ToHexString(SHA256.HashData(JsonSerializer.SerializeToUtf8Bytes(intent)));
        var receipt = new { ProductId = _product, OperationId = _operation, Accepted = true, Revision = 1, Status = 200, Error = (string?)null };
        var state = new { Id = "open", Label = "待處理", Category = "open" };
        var at = "2026-12-12T03:00:00+00:00";
        _legacy = JsonSerializer.Serialize(new
        {
            Revision = 3,
            Items = new[] { new
            {
                Id = _item, Kind = "Epic", Title = "年末工作", Description = "", SprintId = _sprint,
                ExpectedBehavior = "", ActualBehavior = "", StateId = "open", Status = "open", UpdatedAt = at, SourceVersion = "2",
                History = new[] { new { Revision = 2, At = at, Actor = "editor", To = state, Reason = "" } }
            } },
            SprintSettings = new { DurationWeeks = 1, StartWeekday = 3 },
            Sprints = new[] { new { Id = _sprint, period.Name, period.StartDate, EndDate = new DateOnly(2027, 1, 10) } }
        });
        using var cmd = _connection.CreateCommand();
        cmd.CommandText = """
            CREATE TABLE backlog_operations (
                product_id TEXT NOT NULL, operation_id TEXT NOT NULL, digest TEXT NOT NULL, receipt TEXT NOT NULL,
                PRIMARY KEY (product_id, operation_id)
            );
            INSERT INTO products(id, name, revision, backlog) VALUES ($product, '測試', 8, $json);
            INSERT INTO backlog_operations VALUES ($product, $operation, $digest, $receipt);
            """;
        cmd.Parameters.AddWithValue("$product", _product.ToString());
        cmd.Parameters.AddWithValue("$operation", _operation.ToString());
        cmd.Parameters.AddWithValue("$json", _legacy);
        cmd.Parameters.AddWithValue("$digest", digest);
        cmd.Parameters.AddWithValue("$receipt", JsonSerializer.Serialize(receipt));
        cmd.ExecuteNonQuery();
    }

    public void Dispose()
    {
        _connection.Dispose();
        _fixture.Dispose();
    }

    [Fact]
    public void Split_preserves_card_version_dates_and_receipt_then_restarts_without_resetting_either_revision()
    {
        SqliteProductBacklog.Initialize(_database);
        var service = new ProductBacklogService(new SqliteProductBacklog(_database));
        var replay = service.Execute(new BacklogOperation(_product, _operation, 0, "planner",
            new CreateSprint(_sprint, "年末", _start)));
        Assert.True(replay.Accepted);
        Assert.Equal(1, replay.Revision);
        var view = service.GetBacklog(_product);
        Assert.Equal(3, view.Revision);
        Assert.Equal(3, view.CalendarRevision);
        Assert.Equal(new SprintSettings(1, 3), view.SprintSettings);
        Assert.Equal(new Sprint(_sprint, "年末", _start, new DateOnly(2027, 1, 10)), Assert.Single(view.Sprints));
        var item = Assert.Single(view.Items);
        Assert.Equal(_item, item.Id);
        Assert.Equal(_sprint, item.SprintId?.Value);
        Assert.Equal("2", item.SourceVersion);
        Assert.Equal(2, Assert.Single(item.History).Revision);
        using var cmd = _connection.CreateCommand();
        cmd.CommandText = "SELECT backlog FROM products";
        using var json = JsonDocument.Parse((string)cmd.ExecuteScalar()!);
        Assert.False(json.RootElement.TryGetProperty("SprintSettings", out _));
        Assert.False(json.RootElement.TryGetProperty("Sprints", out _));

        Assert.True(service.Execute(new BacklogOperation(_product, Guid.NewGuid(), 3, "planner",
            new ConfigureSprints(4, 4))).Accepted);
        SqliteProductBacklog.Initialize(_database);
        var reopened = service.GetBacklog(_product);
        Assert.Equal(4, reopened.CalendarRevision);
        Assert.Equal(3, reopened.Revision);
        Assert.Equal(new SprintSettings(4, 4), reopened.SprintSettings);
        Assert.Equal(_sprint, Assert.Single(reopened.Items).SprintId?.Value);
        Assert.Equal(replay, service.FindReceipt(_product, _operation));
        cmd.CommandText = "SELECT revision FROM products";
        Assert.Equal(8L, cmd.ExecuteScalar());
    }

    [Fact]
    public void A_previous_writer_cannot_silently_reintroduce_a_second_calendar()
    {
        SqliteProductBacklog.Initialize(_database);
        using var cmd = _connection.CreateCommand();
        cmd.CommandText = "UPDATE products SET backlog = $json";
        cmd.Parameters.AddWithValue("$json", _legacy);
        var failure = Assert.Throws<SqliteException>(() => cmd.ExecuteNonQuery());
        Assert.Contains("sprint_calendar_upgrade_required", failure.Message);
        var view = new SqliteProductBacklog(_database).Get(_product);
        Assert.Equal(_sprint, Assert.Single(view.Sprints).Id);
        Assert.Equal(_sprint, Assert.Single(view.Items).SprintId?.Value);
    }

    [Fact]
    public void A_dangling_legacy_assignment_aborts_the_split_without_removing_any_history()
    {
        using var cmd = _connection.CreateCommand();
        cmd.CommandText = "UPDATE products SET backlog = json_remove(backlog, '$.Sprints')";
        cmd.ExecuteNonQuery();
        cmd.CommandText = "SELECT backlog FROM products";
        var before = cmd.ExecuteScalar();
        Assert.Throws<InvalidDataException>(() => SqliteProductBacklog.Initialize(_database));
        Assert.Equal(before, cmd.ExecuteScalar());
        cmd.CommandText = "SELECT count(*) FROM sqlite_schema WHERE name='sprint_calendars'";
        Assert.Equal(0L, cmd.ExecuteScalar());
    }

    [Fact]
    public void A_skipped_backlog_update_rolls_back_the_entire_split_and_can_be_retried()
    {
        using var cmd = _connection.CreateCommand();
        cmd.CommandText = "CREATE TRIGGER skip_split BEFORE UPDATE OF backlog ON products BEGIN SELECT RAISE(IGNORE); END";
        cmd.ExecuteNonQuery();
        Assert.Throws<InvalidOperationException>(() => SqliteProductBacklog.Initialize(_database));
        cmd.CommandText = "SELECT backlog FROM products";
        Assert.Equal(_legacy, cmd.ExecuteScalar());
        cmd.CommandText = "SELECT count(*) FROM sqlite_schema WHERE name='sprint_calendars'";
        Assert.Equal(0L, cmd.ExecuteScalar());
        cmd.CommandText = "DROP TRIGGER skip_split";
        cmd.ExecuteNonQuery();
        SqliteProductBacklog.Initialize(_database);
        var view = new SqliteProductBacklog(_database).Get(_product);
        Assert.Equal(_sprint, Assert.Single(view.Sprints).Id);
        Assert.Equal(3, view.CalendarRevision);
    }
}
