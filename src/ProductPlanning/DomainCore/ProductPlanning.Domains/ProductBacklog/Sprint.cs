using ArchPrecept.Contracts.Domain;

namespace ProductBacklog.Domains;

public sealed record SprintId : IValueObject
{
    public SprintId(Guid value)
    {
        if (value == Guid.Empty) throw new ArgumentException("Sprint 需要識別碼。");
        Value = value;
    }

    public Guid Value { get; }
}

public sealed record SprintPeriod : IValueObject
{
    public SprintPeriod(DateOnly startDate, DateOnly endDate)
    {
        var days = endDate.DayNumber - startDate.DayNumber + 1;
        if (days is < 7 or > 28 || days % 7 != 0)
            throw new ArgumentException("Sprint 期間須為 1–4 個整週。");
        StartDate = startDate;
        EndDate = endDate;
    }

    public DateOnly StartDate { get; }
    public DateOnly EndDate { get; }
    public bool Overlaps(SprintPeriod other) => StartDate <= other.EndDate && other.StartDate <= EndDate;
}

public sealed record Sprint : IDomainEntity<Guid>
{
    internal SprintId Identity { get; }
    internal SprintPeriod Period { get; }
    public Guid Id => Identity.Value;
    public string Name { get; }
    public DateOnly StartDate => Period.StartDate;
    public DateOnly EndDate => Period.EndDate;

    public Sprint(Guid id, string name, DateOnly startDate, DateOnly endDate)
    {
        if (string.IsNullOrWhiteSpace(name) || name.Length > 160)
            throw new ArgumentException("Sprint 需要不超過 160 字的名稱。");
        Identity = new SprintId(id);
        Name = name.Trim();
        Period = new SprintPeriod(startDate, endDate);
    }
}

public sealed record SprintSettings : IValueObject
{
    public int DurationWeeks { get; }
    public int StartWeekday { get; }

    public SprintSettings(int durationWeeks, int startWeekday)
    {
        if (durationWeeks is < 1 or > 4 || startWeekday is < 1 or > 7)
            throw new ArgumentException("Sprint 週數須為 1–4，起始星期須為 1–7。");
        DurationWeeks = durationWeeks;
        StartWeekday = startWeekday;
    }

    internal DateOnly EndDateFor(DateOnly startDate)
    {
        var weekday = startDate.DayOfWeek == DayOfWeek.Sunday ? 7 : (int)startDate.DayOfWeek;
        if (weekday != StartWeekday)
            throw new ArgumentException("Sprint 開始日期與起始星期不一致。");
        var days = 7 * DurationWeeks - 1;
        if (startDate.DayNumber > DateOnly.MaxValue.DayNumber - days)
            throw new ArgumentException("Sprint 結束日期超出有效範圍。");
        return startDate.AddDays(days);
    }
}
