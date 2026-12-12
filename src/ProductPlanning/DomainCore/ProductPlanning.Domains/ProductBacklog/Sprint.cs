using ArchPrecept.Contracts.Domain;

namespace ProductBacklog.Domains;

public sealed record Sprint(Guid Id, string Name, DateOnly StartDate, DateOnly EndDate) : IDomainEntity<Guid>;

public sealed record SprintSettings(int DurationWeeks, int StartWeekday) : IValueObject
{
    public static SprintSettings Create(int durationWeeks, int startWeekday)
    {
        if (durationWeeks is < 1 or > 4 || startWeekday is < 1 or > 7)
            throw new ArgumentException("Sprint 週數須為 1–4，起始星期須為 1–7。");
        return new SprintSettings(durationWeeks, startWeekday);
    }

    public Sprint Schedule(CreateSprint command, IReadOnlyList<Sprint> existing)
    {
        if (command.SprintId == Guid.Empty || string.IsNullOrWhiteSpace(command.Name) || command.Name.Length > 160)
            throw new ArgumentException("Sprint 需要識別碼與不超過 160 字的名稱。");
        var weekday = command.StartDate.DayOfWeek == DayOfWeek.Sunday ? 7 : (int)command.StartDate.DayOfWeek;
        if (weekday != StartWeekday)
            throw new ArgumentException("開始日期不符合本產品設定的起始星期。");
        var days = 7 * DurationWeeks - 1;
        if (command.StartDate.DayNumber > DateOnly.MaxValue.DayNumber - days)
            throw new ArgumentException("Sprint 結束日期超出有效範圍。");
        var end = command.StartDate.AddDays(days);
        if (existing.Any(s => s.Id == command.SprintId))
            throw new BacklogConflict("Sprint 識別碼已使用。");
        if (existing.Any(s => s.StartDate <= end && command.StartDate <= s.EndDate))
            throw new BacklogConflict("Sprint 日期重疊。");
        return new Sprint(command.SprintId, command.Name.Trim(), command.StartDate, end);
    }
}
