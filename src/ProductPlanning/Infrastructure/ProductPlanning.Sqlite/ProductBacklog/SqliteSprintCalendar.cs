using System.Collections.Immutable;
using System.Text.Json;
using Microsoft.Data.Sqlite;
using ProductBacklog.Domains;

namespace ProductBacklog.Sqlite;

internal static class SqliteSprintCalendar
{
    private sealed record CalendarState(int Revision, SprintSettings SprintSettings, IImmutableList<Sprint> Sprints);

    internal static SprintCalendar Read(SqliteCommand cmd)
    {
        cmd.CommandText = """
            SELECT c.body FROM products p
            LEFT JOIN sprint_calendars c ON c.product_id = p.id WHERE p.id = $id
            """;
        var result = cmd.ExecuteScalar() ?? throw new KeyNotFoundException("找不到產品。");
        var productId = Guid.Parse((string)cmd.Parameters["$id"].Value!);
        if (result is DBNull) return SprintCalendar.Create(productId);
        var stored = JsonSerializer.Deserialize<CalendarState>((string)result)!;
        return SprintCalendar.Restore(productId, stored.Revision, stored.SprintSettings, stored.Sprints);
    }

    internal static void Write(SqliteCommand cmd, SprintCalendar calendar)
    {
        cmd.CommandText = """
            INSERT INTO sprint_calendars(product_id, body) VALUES ($id, $calendar)
            ON CONFLICT(product_id) DO UPDATE SET body = excluded.body
            """;
        var state = new CalendarState(calendar.Revision, calendar.SprintSettings, calendar.Sprints);
        cmd.Parameters.AddWithValue("$calendar", JsonSerializer.Serialize(state));
        if (cmd.ExecuteNonQuery() != 1)
            throw new InvalidOperationException("Sprint 行事曆未寫入，已中止提交。");
    }
}
