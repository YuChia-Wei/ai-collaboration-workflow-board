using System.Collections.Immutable;
using ArchPrecept.Contracts.Domain;

namespace ProductBacklog.Domains;

// Only a product-scoped reference crosses into the backlog.
public sealed class ScheduledSprint
{
    internal ScheduledSprint(Guid productId, SprintId sprintId)
    {
        ProductId = productId;
        SprintId = sprintId;
    }

    public Guid ProductId { get; }
    public SprintId SprintId { get; }
}

public sealed class SprintCalendar : IAggregateRoot<Guid>
{
    private SprintCalendar(Guid productId, int revision, SprintSettings settings, IImmutableList<Sprint> sprints)
    {
        if (productId == Guid.Empty || revision < 0)
            throw new ArgumentException("行事曆需要有效的產品識別碼與修訂。");
        Id = productId;
        Revision = revision;
        SprintSettings = settings;
        Sprints = sprints;
    }

    public Guid Id { get; }
    public int Revision { get; }
    int IAggregateRoot<Guid>.Version => Revision;
    public SprintSettings SprintSettings { get; }
    public IImmutableList<Sprint> Sprints { get; }

    public static SprintCalendar Create(Guid productId) =>
        new(productId, 0, new SprintSettings(2, 1), ImmutableList<Sprint>.Empty);

    public static SprintCalendar Restore(Guid productId, int revision, SprintSettings settings, IImmutableList<Sprint> sprints)
    {
        // Stored periods are historical facts. The current default need not match any of them.
        var identities = new HashSet<Guid>();
        Sprint? previous = null;
        foreach (var sprint in sprints)
        {
            if (!identities.Add(sprint.Id) || previous?.EndDate >= sprint.StartDate)
                throw new ArgumentException("行事曆包含重複識別或順序不正確的期間。");
            previous = sprint;
        }
        return new SprintCalendar(productId, revision, settings, sprints);
    }

    public ScheduledSprint? Find(Guid sprintId) =>
        Sprints.FirstOrDefault(s => s.Id == sprintId) is { } sprint ? new ScheduledSprint(Id, sprint.Identity) : null;

    public SprintCalendar Apply(int expectedRevision, CalendarChange change)
    {
        if (expectedRevision != Revision)
            throw new BacklogConflict("Sprint 行事曆已更新，請重新讀取。");
        var next = checked(Revision + 1);
        return change switch
        {
            ConfigureSprints c => new SprintCalendar(Id, next, new SprintSettings(c.DurationWeeks, c.StartWeekday), Sprints),
            CreateSprint c => Schedule(c, next),
            RescheduleSprint c => Reschedule(c, next),
            _ => throw new ArgumentException("不支援的行事曆操作。")
        };
    }

    private SprintCalendar Schedule(CreateSprint command, int revision)
    {
        var settings = (command.DurationWeeks, command.StartWeekday) switch
        {
            (int weeks, int day) => new SprintSettings(weeks, day),
            (null, null) when !command.SaveAsDefault => SprintSettings,
            _ => throw new ArgumentException("指定 Sprint 週期或更新產品預設時，請一併提供週數與起始星期。")
        };
        if (command.Following is { Count: > 51 })
            throw new ArgumentException("一次最多建立 52 期 Sprint。");

        var identities = Sprints.Select(s => s.Id).ToHashSet();
        var additions = new List<Sprint>();
        void Add(Guid id, string name, DateOnly start)
        {
            var sprint = new Sprint(id, name, start, settings.EndDateFor(start));
            if (!identities.Add(id))
                throw new BacklogConflict("Sprint 識別碼已使用。");
            if (Sprints.Any(s => s.Period.Overlaps(sprint.Period)))
                throw new BacklogConflict("Sprint 日期重疊。");
            additions.Add(sprint);
        }

        Add(command.SprintId, command.Name, command.StartDate);
        if (command.Following is { } following)
        {
            foreach (var entry in following)
            {
                if (entry is null) throw new ArgumentException("後續 Sprint 需要識別碼與名稱。");
                Add(entry.SprintId, entry.Name, NextStart(additions[^1]));
            }
        }
        return new SprintCalendar(Id, revision, command.SaveAsDefault ? settings : SprintSettings,
            Sprints.AddRange(additions).OrderBy(s => s.StartDate).ToImmutableList());
    }

    private SprintCalendar Reschedule(RescheduleSprint command, int revision)
    {
        if (command.SprintId == Guid.Empty)
            throw new ArgumentException("Sprint 需要識別碼。");
        var periods = Sprints.ToArray();
        var first = Array.FindIndex(periods, s => s.Id == command.SprintId);
        if (first < 0)
            throw new KeyNotFoundException("找不到此產品的 Sprint。");
        var settings = new SprintSettings(command.DurationWeeks, command.StartWeekday);
        if (first > 0 && command.StartDate <= periods[first - 1].EndDate)
            throw new BacklogConflict("開始日期必須晚於前一期的結束日。");

        // Preserve the existing order and references, even when the original periods had gaps.
        var last = command.IncludeFollowing ? periods.Length - 1 : first;
        for (var i = first; i <= last; i++)
        {
            var start = i == first ? command.StartDate : NextStart(periods[i - 1]);
            periods[i] = new Sprint(periods[i].Id, periods[i].Name, start, settings.EndDateFor(start));
        }
        if (last + 1 < periods.Length && periods[last].EndDate >= periods[last + 1].StartDate)
            throw new BacklogConflict("結束日期必須早於下一期的開始日，或選擇一併調整後續各期。");
        return new SprintCalendar(Id, revision, command.IncludeFollowing ? settings : SprintSettings,
            periods.ToImmutableList());
    }

    private static DateOnly NextStart(Sprint previous) =>
        previous.EndDate == DateOnly.MaxValue ? throw new ArgumentException("後續 Sprint 超出有效日期範圍。")
                                              : previous.EndDate.AddDays(1);
}
