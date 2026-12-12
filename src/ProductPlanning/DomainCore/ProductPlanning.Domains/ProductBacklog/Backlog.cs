using System.Collections.Immutable;
using System.Globalization;
using ArchPrecept.Contracts.Domain;

namespace ProductBacklog.Domains;

public sealed record Backlog : IAggregateRoot<Guid>
{
    private Backlog(Guid productId, int revision, IImmutableList<Item> items, IImmutableDictionary<string, ItemFlow> flows)
    {
        if (productId == Guid.Empty || revision < 0)
            throw new ArgumentException("待辦需要有效的產品識別碼與修訂。");
        Id = productId;
        Revision = revision;
        Items = items;
        Flows = flows;
    }

    public Guid Id { get; }
    public int Revision { get; private init; }
    int IAggregateRoot<Guid>.Version => Revision;
    public IImmutableList<Item> Items { get; private init; }
    public IImmutableDictionary<string, ItemFlow> Flows { get; private init; }

    public static Backlog Restore(Guid productId, int revision, IImmutableList<Item> items,
        IImmutableDictionary<string, ItemFlow>? flows) =>
        new(productId, revision, items, flows ?? ItemFlow.Defaults().ToImmutableDictionary());

    public Backlog Apply(int expectedRevision, BacklogChange change, DateTimeOffset at, string actor,
        ScheduledSprint? selection = null)
    {
        if (Revision != expectedRevision)
            throw new BacklogConflict("待辦已更新，請重新讀取。");
        var revision = checked(Revision + 1);
        var changed = change switch
        {
            CreateBacklogItem create => CreateItem(create, revision, at, actor, selection),
            CreateStoryWithParents story => CreateStory(story, revision, at, actor, selection),
            EditBacklogItem edit => EditItem(edit, revision, at, selection),
            MoveBacklogItem move => MoveItem(move, revision, at),
            TransitionBacklogItem transition => TransitionItem(transition, revision, at, actor),
            ConfigureFlow configure => Configure(configure),
            _ => throw new ArgumentException("不支援的待辦操作。")
        };
        return changed with { Revision = revision };
    }

    private SprintId? Resolve(Guid? requested, ScheduledSprint? selection)
    {
        if (requested is null) return null;
        if (selection is null || selection.ProductId != Id || selection.SprintId.Value != requested)
            throw new KeyNotFoundException("找不到此產品的 Sprint。");
        return selection.SprintId;
    }

    private Backlog CreateStory(CreateStoryWithParents c, int revision, DateTimeOffset at, string actor, ScheduledSprint? selection)
    {
        // Name each missing parent explicitly. A failure leaves the original immutable tree intact.
        var root = c.EpicTitle is null ? this :
            CreateItem(new CreateBacklogItem(c.EpicId, "Epic", c.EpicTitle), revision, at, actor, null);
        var withFeature = root.CreateItem(new CreateBacklogItem(c.FeatureId, "Feature", c.FeatureTitle, ParentId: c.EpicId),
            revision, at, actor, null);
        return withFeature.CreateItem(new CreateBacklogItem(c.ItemId, "User Story", c.Title, c.Description,
            ParentId: c.FeatureId, SprintId: c.SprintId), revision, at, actor, selection);
    }

    private Backlog CreateItem(CreateBacklogItem c, int revision, DateTimeOffset at, string actor, ScheduledSprint? selection)
    {
        if (c.ItemId == Guid.Empty || !Flows.TryGetValue(c.Kind, out var flow))
            throw new ArgumentException("工作項目需要識別碼及有效的類型。");
        if (Items.Any(i => i.Id == c.ItemId))
            throw new BacklogConflict("工作項目識別碼已使用。");
        var parentKind = c.Kind switch
        {
            "Feature" => "Epic",
            "User Story" => "Feature",
            "Task" => "User Story",
            _ => null
        };
        if (parentKind is null ? c.ParentId is not null : !Items.Any(i => i.Id == c.ParentId && i.Kind == parentKind))
            throw new ArgumentException("請選擇同一產品中符合類型的父項目。");
        ValidateFields(c.Kind, c.Title, c.Description, c.ExpectedBehavior, c.ActualBehavior, c.RelatedStoryId);
        var sprintId = Resolve(c.SprintId, selection);
        var initial = flow.States.Single(s => s.Id == flow.Initial);
        var history = new StateChange(revision, at, actor, null, initial, "", null, null);
        var item = new Item(c.ItemId, c.Kind, c.Title.Trim(), c.Description, c.ParentId, c.RelatedStoryId,
            c.ExpectedBehavior, c.ActualBehavior, sprintId, initial.Id, initial.Category, Version(revision), at,
            ImmutableList.Create(history));
        return this with { Items = Items.Add(item) };
    }

    private Backlog EditItem(EditBacklogItem c, int revision, DateTimeOffset at, ScheduledSprint? selection)
    {
        var item = Find(c.ItemId);
        if (c.Status is not null && c.Status != item.Status)
            throw new BacklogConflict("工作階段須以轉換操作變更。");
        var sprintId = c.SetSprint ? Resolve(c.SprintId, selection) : item.SprintId;
        ValidateFields(item.Kind, c.Title, c.Description, c.ExpectedBehavior, c.ActualBehavior, c.RelatedStoryId);
        var next = item with
        {
            Title = c.Title.Trim(), Description = c.Description, RelatedStoryId = c.RelatedStoryId,
            ExpectedBehavior = c.ExpectedBehavior, ActualBehavior = c.ActualBehavior, SprintId = sprintId,
            UpdatedAt = at, SourceVersion = Version(revision)
        };
        return this with { Items = Items.Replace(item, next) };
    }

    private void ValidateFields(string kind, string title, string description, string expected, string actual,
        Guid? storyId)
    {
        if (string.IsNullOrWhiteSpace(title) || title.Length > 300 || description is not { Length: <= 4000 } ||
            expected is not { Length: <= 4000 } || actual is not { Length: <= 4000 })
            throw new ArgumentException("請提供標題（最多 300 字），其餘文字各限 4000 字。");
        if (kind == "Bug")
        {
            if (string.IsNullOrWhiteSpace(expected) || string.IsNullOrWhiteSpace(actual))
                throw new ArgumentException("Bug 需要預期及實際行為。");
            if (storyId.HasValue && !Items.Any(i => i.Id == storyId && i.Kind == "User Story"))
                throw new ArgumentException("請選擇此產品的 User Story。");
        }
        else if (expected.Length != 0 || actual.Length != 0 || storyId.HasValue)
            throw new ArgumentException("僅 Bug 可填寫預期、實際行為與關聯 Story。");
    }

    private Backlog MoveItem(MoveBacklogItem c, int revision, DateTimeOffset at)
    {
        var item = Find(c.ItemId);
        var moved = item with { SourceVersion = Version(revision), UpdatedAt = at };
        if (c.BeforeId == c.ItemId) return this with { Items = Items.Replace(item, moved) };
        var rest = Items.Remove(item);
        var index = rest.Count;
        if (c.BeforeId is Guid beforeId)
        {
            var before = Find(beforeId);
            if (before.ParentId != item.ParentId)
                throw new BacklogConflict("只能移至同一父項目下的另一張卡之前。");
            index = rest.IndexOf(before);
        }
        return this with { Items = rest.Insert(index, moved) };
    }

    private Backlog TransitionItem(TransitionBacklogItem c, int revision, DateTimeOffset at, string actor)
    {
        var item = Find(c.ItemId);
        var flow = Flows[item.Kind];
        var from = flow.States.Single(s => s.Id == item.StateId);
        var to = flow.States.FirstOrDefault(s => s.Id == c.ToState)
            ?? throw new ArgumentException("找不到指定的工作階段。");
        var edge = flow.Transitions.FirstOrDefault(e => e.From == from.Id && e.To == to.Id)
            ?? throw new BacklogConflict("此階段不允許指定的轉換。");
        if (c.Reason is not { Length: <= 4000 })
            throw new ArgumentException("處置原因最多 4000 字。");
        if (edge.Mode == "bug_resolution")
        {
            if (string.IsNullOrWhiteSpace(c.Reason) || c.Resolution is not ("duplicate" or "wont_fix"))
                throw new ArgumentException("Bug 分流結案需指定處置及原因。");
            if (c.Resolution == "duplicate" && (c.OriginalId == item.Id || !Items.Any(i => i.Id == c.OriginalId && i.Kind == "Bug")))
                throw new ArgumentException("請指定此產品的另一張 Bug 作為原單。");
            if (c.Resolution == "wont_fix" && c.OriginalId.HasValue)
                throw new ArgumentException("不修處置不可指定原單。");
        }
        else if (c.Resolution is not null || c.OriginalId.HasValue)
            throw new ArgumentException("此轉換不接受 Bug 分流處置。");
        var history = new StateChange(revision, at, actor, from, to, c.Reason, c.Resolution, c.OriginalId);
        var next = item with
        {
            StateId = to.Id, Status = to.Category, History = item.History.Add(history),
            SourceVersion = Version(revision), UpdatedAt = at
        };
        return this with { Items = Items.Replace(item, next) };
    }

    private Backlog Configure(ConfigureFlow c)
    {
        if (c.Flow is null || !Flows.ContainsKey(c.Kind))
            throw new ArgumentException("請指定有效的工作類型與流程。");
        c.Flow.Validate(c.Kind, Items.Where(i => i.Kind == c.Kind));
        return this with { Flows = Flows.SetItem(c.Kind, c.Flow) };
    }

    private Item Find(Guid id) => Items.FirstOrDefault(i => i.Id == id)
        ?? throw new KeyNotFoundException("找不到此產品的工作項目。");

    private static string Version(int revision) => revision.ToString(CultureInfo.InvariantCulture);
}
