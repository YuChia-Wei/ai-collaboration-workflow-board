using System.Collections.Immutable;
using ProductPlanning.Tests.TestSupport;
using ProductBacklog.Applications;
using ProductBacklog.Domains;
using ProductRegistry.Applications;
using Xunit;

namespace ProductPlanning.Tests.ProductBacklog;

public sealed class BacklogReopenAndLifecycleTests : IDisposable
{
    private TemporaryBoardDatabase? _database;
    private TemporaryBoardDatabase Database => _database ??= new TemporaryBoardDatabase();

    public void Dispose() => _database?.Dispose();

    [Fact]
    public void Should_match_spec_default_flows_for_all_five_item_kinds()
    {
        var kinds = GivenAllSpecifiedItemKinds();

        var defaults = WhenLoadingDefaultFlows();

        ThenEveryKindHasTheSpecifiedStatesAndTransitions(kinds, defaults);
    }

    [Theory]
    [InlineData("Epic", new[] { "active", "done" })]
    [InlineData("Feature", new[] { "active", "validating", "done" })]
    [InlineData("User Story", new[] { "active", "testing", "done" })]
    [InlineData("Task", new[] { "active", "done" })]
    [InlineData("Bug", new[] { "triaged", "active", "retesting", "done" })]
    public void Should_close_and_reopen_preserving_identity_and_history_for_each_item_kind_in_sqlite(
        string kind, string[] closePath)
    {
        var item = GivenNewItem(kind);

        var shortcut = WhenSkippingStraightToDone(item);
        ThenShortcutIsRejected(shortcut);

        var closed = WhenFollowingClosingPath(item, closePath);
        ThenItemIsClosed(closed);

        var reopened = WhenReopeningForMoreVerification(closed);
        ThenIdentityAndTransitionHistoryArePreserved(reopened, kind, closePath);
    }

    [Fact]
    public void Should_preserve_bug_duplicate_history_and_linked_items_when_reopening_and_reclosing_bug()
    {
        var bug = GivenTriagedBugWithRelatedStoryAndPossibleOriginals();

        var invalid = WhenClosingWithInvalidResolutionOrOriginal(bug);
        ThenAllResolutionsAreRefusedWithoutRevisionChange(bug, invalid);

        WhenClosingAsDuplicate(bug);
        WhenReopeningForDifferentRootCause(bug);
        WhenSendingForRetest(bug);

        var invalidClosure = WhenUsingResolutionOnNormalClosure(bug);
        ThenNormalClosureCannotCarryAResolution(invalidClosure);

        WhenClosingAfterRetest(bug);
        ThenOriginalAndStoryStayOpenAndDuplicateHistoryIsPreserved(bug);
    }

    [Fact]
    public void Should_keep_parent_and_children_states_independent_when_closing_or_reopening()
    {
        var family = GivenOpenEpicWithFeatureStoryAndTask();

        WhenClosingEpic(family);
        ThenAllChildrenRemainOpen(family);

        WhenClosingTaskAndReopeningEpic(family);
        ThenTaskStaysClosedAndFeatureStaysOpen(family);
    }

    [Fact]
    public void Should_enforce_reopen_and_reachability_invariants_in_configure_flow_and_preserve_history_labels()
    {
        var epic = GivenClosedEpic();

        var incomplete = WhenRemovingDirectReopenPaths(epic);
        ThenFlowsAreInvalid(incomplete);

        var invalidStates = WhenAddingReservedOrUnreachableStates(epic);
        ThenFlowsAreInvalid(invalidStates);

        var inUse = WhenReplacingOrReclassifyingAnOccupiedState(epic);
        ThenOccupiedStateIsProtected(inUse);

        WhenRenamingDoneAndAddingReview(epic);
        WhenReopeningAndClosingThroughReview(epic);
        ThenEachTransitionKeepsItsLabelAtTheTime(epic);
    }

    private static string[] GivenAllSpecifiedItemKinds() => PlanningOracles.AllItemKinds;

    private static Dictionary<string, ItemFlow> WhenLoadingDefaultFlows() => ItemFlow.Defaults();

    private static void ThenEveryKindHasTheSpecifiedStatesAndTransitions(string[] kinds, Dictionary<string, ItemFlow> defaults)
    {
        Assert.Equal(
            kinds.OrderBy(k => k, StringComparer.Ordinal),
            defaults.Keys.OrderBy(k => k, StringComparer.Ordinal));

        foreach (var kind in kinds)
        {
            var actual = defaults[kind];
            var expected = PlanningOracles.ExpectedDefaultFlow(kind);

            Assert.Equal(expected.Initial, actual.Initial);
            Assert.Equal(
                expected.OpenStates,
                actual.States.Where(s => s.Category == "open").Select(s => s.Id));
            Assert.Equal(
                expected.ClosedStates,
                actual.States.Where(s => s.Category == "closed").Select(s => s.Id));
            Assert.Equal(
                expected.Transitions.Order(),
                actual.Transitions.Select(t => (t.From, t.To, t.Mode)).Order());
        }
    }

    private sealed record Item(Guid Product, Guid Id, int Revision);

    private Item GivenNewItem(string kind)
    {
        var productId = GivenRegisteredProduct($"Lifecycle-{kind}");
        var service = Database.CreateBacklogService();
        var (revision, itemId) = GivenItemOfKind(service, productId, kind);
        return new Item(productId, itemId, revision);
    }

    private BacklogReceipt WhenSkippingStraightToDone(Item item)
    {
        var service = Database.CreateBacklogService();
        var (productId, itemId, revision) = item;
        return service.Execute(new BacklogOperation(productId, Guid.NewGuid(), revision, "local-owner",
            new TransitionBacklogItem(itemId, "done")));
    }

    private static void ThenShortcutIsRejected(BacklogReceipt skipToDone)
    {
        Assert.False(skipToDone.Accepted);
        Assert.Equal(409, skipToDone.Status);
    }

    private Item WhenFollowingClosingPath(Item item, string[] closePath)
    {
        var service = Database.CreateBacklogService();
        var (productId, itemId, revision) = item;
        foreach (var step in closePath)
        {
            var next = service.Execute(new BacklogOperation(productId, Guid.NewGuid(), revision, "local-owner",
                new TransitionBacklogItem(itemId, step)));
            Assert.True(next.Accepted);
            revision = next.Revision;
        }
        return item with { Revision = revision };
    }

    private void ThenItemIsClosed(Item item)
    {
        var service = Database.CreateBacklogService();
        var (productId, itemId, _) = item;
        var closed = service.GetBacklog(productId).Items.Single(i => i.Id == itemId);
        Assert.Equal("done", closed.StateId);
        Assert.Equal("closed", closed.Status);
    }

    private Item WhenReopeningForMoreVerification(Item item)
    {
        var service = Database.CreateBacklogService();
        var (productId, itemId, revision) = item;
        var reopen = service.Execute(new BacklogOperation(productId, Guid.NewGuid(), revision, "reopener",
            new TransitionBacklogItem(itemId, "active", Reason: "需要追加驗證")));
        Assert.True(reopen.Accepted);
        return item with { Revision = reopen.Revision };
    }

    private void ThenIdentityAndTransitionHistoryArePreserved(Item item, string kind, string[] closePath)
    {
        var (productId, itemId, revision) = item;
        var reopened = Database.Reopen().CreateBacklogService().GetBacklog(productId).Items.Single(i => i.Id == itemId);
        Assert.Equal(itemId, reopened.Id);
        Assert.Equal(kind, reopened.Kind);
        Assert.Equal("active", reopened.StateId);
        Assert.Equal("open", reopened.Status);
        Assert.Equal(revision.ToString(), reopened.SourceVersion);

        // History length = 1 (create) + closePath.Length + 1 (reopen).
        Assert.Equal(1 + closePath.Length + 1, reopened.History.Count);
        Assert.Null(reopened.History[0].From);
        Assert.Equal("new", reopened.History[0].To.Id);

        var lastTransition = reopened.History[^1];
        Assert.NotNull(lastTransition.From);
        Assert.Equal("done", lastTransition.From.Id);
        Assert.Equal("closed", lastTransition.From.Category);
        Assert.Equal("active", lastTransition.To.Id);
        Assert.Equal("open", lastTransition.To.Category);
        Assert.Equal("reopener", lastTransition.Actor);
        Assert.Equal("需要追加驗證", lastTransition.Reason);
        Assert.Null(lastTransition.Resolution);
        Assert.Null(lastTransition.OriginalId);
    }

    private sealed record BugCase(Guid Product, Guid Epic, Guid Story, Guid Original, Guid Duplicate, Guid Foreign)
    {
        public int Revision { get; set; }
    }

    private BugCase GivenTriagedBugWithRelatedStoryAndPossibleOriginals()
    {
        var productId = GivenRegisteredProduct("Bug 重開驗證");
        var otherProductId = GivenRegisteredProduct("鄰近產品");
        var service = Database.CreateBacklogService();

        var epicId = Guid.NewGuid();
        var featureId = Guid.NewGuid();
        var storyId = Guid.NewGuid();
        var originalBugId = Guid.NewGuid();
        var duplicateBugId = Guid.NewGuid();
        var otherProductBugId = Guid.NewGuid();

        Assert.True(service.Execute(new BacklogOperation(otherProductId, Guid.NewGuid(), 0, "local-owner",
            new CreateBacklogItem(otherProductBugId, "Bug", "他產品 Bug", ExpectedBehavior: "E", ActualBehavior: "A"))).Accepted);

        BacklogChange[] setup =
        [
            new CreateBacklogItem(epicId, "Epic", "E"),
            new CreateBacklogItem(featureId, "Feature", "F", ParentId: epicId),
            new CreateBacklogItem(storyId, "User Story", "S", ParentId: featureId),
            new CreateBacklogItem(originalBugId, "Bug", "原單 Bug", ExpectedBehavior: "E1", ActualBehavior: "A1"),
            new CreateBacklogItem(duplicateBugId, "Bug", "重複單 Bug", RelatedStoryId: storyId,
                ExpectedBehavior: "E2", ActualBehavior: "A2")
        ];
        var rev = 0;
        foreach (var change in setup)
        {
            var r = service.Execute(new BacklogOperation(productId, Guid.NewGuid(), rev, "local-owner", change));
            Assert.True(r.Accepted);
            rev = r.Revision;
        }

        // Move duplicateBugId to triaged.
        rev = service.Execute(new BacklogOperation(productId, Guid.NewGuid(), rev, "triage-actor",
            new TransitionBacklogItem(duplicateBugId, "triaged"))).Revision;
        return new BugCase(productId, epicId, storyId, originalBugId, duplicateBugId, otherProductBugId) { Revision = rev };
    }

    private BacklogReceipt[] WhenClosingWithInvalidResolutionOrOriginal(BugCase bug) =>
    [
        CloseBug(bug, "自我重複", "duplicate", bug.Duplicate),
        CloseBug(bug, "指向 Epic", "duplicate", bug.Epic),
        CloseBug(bug, "跨產品原單", "duplicate", bug.Foreign),
        CloseBug(bug, "不修不可帶原單", "wont_fix", bug.Original),
        CloseBug(bug, "   ", "wont_fix", null)
    ];

    private BacklogReceipt CloseBug(BugCase bug, string reason, string resolution, Guid? original) =>
        Transition(bug, "triage-actor", new TransitionBacklogItem(bug.Duplicate, "done", reason, resolution, original));

    private BacklogReceipt Transition(BugCase bug, string actor, TransitionBacklogItem change) =>
        Database.CreateBacklogService().Execute(new BacklogOperation(bug.Product, Guid.NewGuid(), bug.Revision, actor, change));

    private void ThenAllResolutionsAreRefusedWithoutRevisionChange(BugCase bug, BacklogReceipt[] rejected)
    {
        Assert.All(rejected, result =>
        {
            Assert.False(result.Accepted);
            Assert.Equal(400, result.Status);
            Assert.Equal(bug.Revision, result.Revision);
        });
        Assert.Equal(bug.Revision, Database.CreateBacklogService().GetBacklog(bug.Product).Revision);
    }

    private void WhenClosingAsDuplicate(BugCase bug)
    {
        var closure = CloseBug(bug, "相同問題", "duplicate", bug.Original);
        Assert.True(closure.Accepted);
        bug.Revision = closure.Revision;
    }

    private void WhenReopeningForDifferentRootCause(BugCase bug)
    {
        var result = Transition(bug, "dev-actor", new TransitionBacklogItem(bug.Duplicate, "active", "其實是不同根因"));
        Assert.True(result.Accepted);
        bug.Revision = result.Revision;
    }

    private void WhenSendingForRetest(BugCase bug)
    {
        var result = Transition(bug, "dev-actor", new TransitionBacklogItem(bug.Duplicate, "retesting"));
        Assert.True(result.Accepted);
        bug.Revision = result.Revision;
    }

    private void WhenClosingAfterRetest(BugCase bug)
    {
        var result = Transition(bug, "qa-actor", new TransitionBacklogItem(bug.Duplicate, "done", "複測通過"));
        Assert.True(result.Accepted);
        bug.Revision = result.Revision;
    }

    private BacklogReceipt WhenUsingResolutionOnNormalClosure(BugCase bug) =>
        Transition(bug, "qa-actor", new TransitionBacklogItem(bug.Duplicate, "done", "誤帶處置", "wont_fix", null));

    private static void ThenNormalClosureCannotCarryAResolution(BacklogReceipt invalidResolutionOnNormalEdge)
    {
        Assert.False(invalidResolutionOnNormalEdge.Accepted);
        Assert.Equal(400, invalidResolutionOnNormalEdge.Status);
    }

    private void ThenOriginalAndStoryStayOpenAndDuplicateHistoryIsPreserved(BugCase example)
    {
        var (productId, _, storyId, originalBugId, duplicateBugId, _) = example;
        var backlog = Database.Reopen().CreateBacklogService().GetBacklog(productId);
        var bug = backlog.Items.Single(i => i.Id == duplicateBugId);
        var originalBug = backlog.Items.Single(i => i.Id == originalBugId);
        var story = backlog.Items.Single(i => i.Id == storyId);

        // Related Story and Original Bug stay unaffected in their initial open states.
        Assert.Equal("new", originalBug.StateId);
        Assert.Equal("open", originalBug.Status);
        Assert.Equal("new", story.StateId);
        Assert.Equal("open", story.Status);
        Assert.Equal(storyId, bug.RelatedStoryId);

        // Historical duplicate closure remains preserved alongside reopen and normal re-close.
        Assert.Equal("done", bug.StateId);
        Assert.Equal("closed", bug.Status);
        Assert.Contains(bug.History, h =>
            h.From?.Id == "triaged" && h.To.Id == "done" &&
            h.Resolution == "duplicate" && h.OriginalId == originalBugId && h.Reason == "相同問題");
        Assert.Contains(bug.History, h =>
            h.From?.Id == "done" && h.To.Id == "active" &&
            h.Resolution is null && h.OriginalId is null && h.Reason == "其實是不同根因");
        Assert.Equal("retesting", bug.History[^1].From?.Id);
        Assert.Equal("done", bug.History[^1].To.Id);
        Assert.Null(bug.History[^1].Resolution);
    }

    private sealed record Family(Guid Product, Guid Epic, Guid Feature, Guid Story, Guid Task)
    {
        public int Revision { get; set; }
    }

    private Family GivenOpenEpicWithFeatureStoryAndTask()
    {
        var productId = GivenRegisteredProduct("父子獨立狀態");
        var service = Database.CreateBacklogService();
        var epicId = Guid.NewGuid();
        var featureId = Guid.NewGuid();
        var storyId = Guid.NewGuid();
        var taskId = Guid.NewGuid();

        var rev = 0;
        foreach (var cmd in new BacklogChange[]
        {
            new CreateBacklogItem(epicId, "Epic", "E"),
            new CreateBacklogItem(featureId, "Feature", "F", ParentId: epicId),
            new CreateBacklogItem(storyId, "User Story", "S", ParentId: featureId),
            new CreateBacklogItem(taskId, "Task", "T", ParentId: storyId)
        })
        {
            rev = service.Execute(new BacklogOperation(productId, Guid.NewGuid(), rev, "local-owner", cmd)).Revision;
        }
        return new Family(productId, epicId, featureId, storyId, taskId) { Revision = rev };
    }

    private void WhenClosingEpic(Family family)
    {
        Advance(family, family.Epic, "active");
        Advance(family, family.Epic, "done");
    }

    private void Advance(Family family, Guid id, string state)
    {
        var receipt = Database.CreateBacklogService().Execute(new BacklogOperation(family.Product, Guid.NewGuid(), family.Revision,
            "local-owner", new TransitionBacklogItem(id, state)));
        Assert.True(receipt.Accepted);
        family.Revision = receipt.Revision;
    }

    private void ThenAllChildrenRemainOpen(Family family)
    {
        var service = Database.CreateBacklogService();
        var (productId, epicId, featureId, storyId, taskId) = family;
        var afterEpicClosed = service.GetBacklog(productId).Items;
        Assert.Equal("closed", afterEpicClosed.Single(i => i.Id == epicId).Status);
        Assert.Equal("open", afterEpicClosed.Single(i => i.Id == featureId).Status);
        Assert.Equal("open", afterEpicClosed.Single(i => i.Id == storyId).Status);
        Assert.Equal("open", afterEpicClosed.Single(i => i.Id == taskId).Status);
    }

    private void WhenClosingTaskAndReopeningEpic(Family family)
    {
        Advance(family, family.Task, "active");
        Advance(family, family.Task, "done");
        Advance(family, family.Epic, "active");
    }

    private void ThenTaskStaysClosedAndFeatureStaysOpen(Family family)
    {
        var service = Database.CreateBacklogService();
        var (productId, epicId, featureId, _, taskId) = family;
        var afterEpicReopened = service.GetBacklog(productId).Items;
        Assert.Equal("open", afterEpicReopened.Single(i => i.Id == epicId).Status);
        Assert.Equal("open", afterEpicReopened.Single(i => i.Id == featureId).Status);
        Assert.Equal("closed", afterEpicReopened.Single(i => i.Id == taskId).Status);
        Assert.Equal("done", afterEpicReopened.Single(i => i.Id == taskId).StateId);
    }

    private sealed record ClosedEpic(Guid Product, Guid Id, ItemFlow Flow)
    {
        public int Revision { get; set; }
    }

    private ClosedEpic GivenClosedEpic()
    {
        var productId = GivenRegisteredProduct("流程配置");
        var service = Database.CreateBacklogService();
        var epicId = Guid.NewGuid();

        var rev = service.Execute(new BacklogOperation(productId, Guid.NewGuid(), 0, "local-owner",
            new CreateBacklogItem(epicId, "Epic", "核心成果"))).Revision;
        rev = service.Execute(new BacklogOperation(productId, Guid.NewGuid(), rev, "local-owner",
            new TransitionBacklogItem(epicId, "active"))).Revision;
        rev = service.Execute(new BacklogOperation(productId, Guid.NewGuid(), rev, "local-owner",
            new TransitionBacklogItem(epicId, "done"))).Revision;

        var baseFlow = service.GetBacklog(productId).Flows["Epic"];
        return new ClosedEpic(productId, epicId, baseFlow) { Revision = rev };
    }

    private BacklogReceipt Configure(ClosedEpic epic, ItemFlow flow) =>
        Database.CreateBacklogService().Execute(new BacklogOperation(epic.Product, Guid.NewGuid(), epic.Revision, "local-owner",
            new ConfigureFlow("Epic", flow)));

    private BacklogReceipt[] WhenRemovingDirectReopenPaths(ClosedEpic epic)
    {
        var baseFlow = epic.Flow;
        var withoutReopen = baseFlow with
        {
            Transitions = baseFlow.Transitions.Where(t => t.From != "done").ToImmutableList()
        };
        var multiClosedMissingReopen = baseFlow with
        {
            States = baseFlow.States.Add(new FlowState("archived", "封存", "closed")),
            Transitions = baseFlow.Transitions.Add(new FlowTransition("done", "archived", "normal"))
        };
        return [Configure(epic, withoutReopen), Configure(epic, multiClosedMissingReopen)];
    }

    private BacklogReceipt[] WhenAddingReservedOrUnreachableStates(ClosedEpic epic)
    {
        var baseFlow = epic.Flow;
        var reservedId = baseFlow with
        {
            States = baseFlow.States.Add(new FlowState("prototype", "Reserved", "open")),
            Transitions = baseFlow.Transitions
                .Add(new FlowTransition("active", "prototype", "normal"))
                .Add(new FlowTransition("prototype", "done", "normal"))
        };
        var unreachable = baseFlow with
        {
            States = baseFlow.States.Add(new FlowState("orphan", "孤立", "open")),
            Transitions = baseFlow.Transitions.Add(new FlowTransition("orphan", "done", "normal"))
        };
        return [Configure(epic, reservedId), Configure(epic, unreachable)];
    }

    private BacklogReceipt[] WhenReplacingOrReclassifyingAnOccupiedState(ClosedEpic epic)
    {
        var baseFlow = epic.Flow;
        var replacedInUseId = new ItemFlow(
            baseFlow.Initial,
            baseFlow.States.Select(s => s.Id == "done" ? s with { Id = "complete" } : s).ToImmutableList(),
            baseFlow.Transitions.Select(t => new FlowTransition(
                t.From == "done" ? "complete" : t.From,
                t.To == "done" ? "complete" : t.To,
                t.Mode)).ToImmutableList());
        var flippedCategory = baseFlow with
        {
            States = baseFlow.States
                .Select(s => s.Id == "done" ? s with { Category = "open" } : s)
                .Append(new FlowState("closed_final", "Final", "closed"))
                .ToImmutableList(),
            Transitions = baseFlow.Transitions
                .Add(new FlowTransition("done", "closed_final", "normal"))
                .Add(new FlowTransition("closed_final", "active", "normal"))
        };
        return [Configure(epic, replacedInUseId), Configure(epic, flippedCategory)];
    }

    private static void ThenFlowsAreInvalid(BacklogReceipt[] attempts) =>
        Assert.All(attempts, result => Assert.Equal(400, result.Status));

    private static void ThenOccupiedStateIsProtected(BacklogReceipt[] attempts) =>
        Assert.All(attempts, result => Assert.Equal(409, result.Status));

    private void WhenRenamingDoneAndAddingReview(ClosedEpic epic)
    {
        var baseFlow = epic.Flow;
        var validCustomFlow = new ItemFlow(
            baseFlow.Initial,
            baseFlow.States
                .Select(s => s.Id == "done" ? s with { Label = "已確認" } : s)
                .Append(new FlowState("review", "複核", "open"))
                .ToImmutableList(),
            baseFlow.Transitions
                .Add(new FlowTransition("active", "review", "normal"))
                .Add(new FlowTransition("review", "done", "normal")));
        var result = Configure(epic, validCustomFlow);
        Assert.True(result.Accepted);
        epic.Revision = result.Revision;
    }

    private void WhenReopeningAndClosingThroughReview(ClosedEpic epic)
    {
        var service = Database.CreateBacklogService();
        foreach (var state in new[] { "active", "review", "done" })
        {
            var result = service.Execute(new BacklogOperation(epic.Product, Guid.NewGuid(), epic.Revision, "local-owner",
                new TransitionBacklogItem(epic.Id, state)));
            Assert.True(result.Accepted);
            epic.Revision = result.Revision;
        }
    }

    private void ThenEachTransitionKeepsItsLabelAtTheTime(ClosedEpic example)
    {
        var (productId, epicId, _) = example;
        var epic = Database.Reopen().CreateBacklogService().GetBacklog(productId).Items.Single(i => i.Id == epicId);
        // Historical pre-rename transition retains "Done"; post-rename transitions record "已確認".
        Assert.Equal("Done", epic.History[2].To.Label);
        Assert.Equal("已確認", epic.History[3].From?.Label);
        Assert.Equal("已確認", epic.History[^1].To.Label);
    }

    private Guid GivenRegisteredProduct(string name)
    {
        var productId = Guid.NewGuid();
        var receipt = Database.CreateRegistryService().Change(
            new ProductChange(productId, Guid.NewGuid(), 0, name, RegistrationAction.Create));
        Assert.True(receipt.Accepted);
        return productId;
    }

    private static (int Revision, Guid ItemId) GivenItemOfKind(ProductBacklogService service, Guid productId, string kind)
    {
        var rev = 0;
        Guid? parentId = null;

        if (kind is "Feature" or "User Story" or "Task")
        {
            var epicId = Guid.NewGuid();
            rev = service.Execute(new BacklogOperation(productId, Guid.NewGuid(), rev, "local-owner",
                new CreateBacklogItem(epicId, "Epic", "E"))).Revision;
            parentId = epicId;
        }
        if (kind is "User Story" or "Task")
        {
            var featureId = Guid.NewGuid();
            rev = service.Execute(new BacklogOperation(productId, Guid.NewGuid(), rev, "local-owner",
                new CreateBacklogItem(featureId, "Feature", "F", ParentId: parentId))).Revision;
            parentId = featureId;
        }
        if (kind is "Task")
        {
            var storyId = Guid.NewGuid();
            rev = service.Execute(new BacklogOperation(productId, Guid.NewGuid(), rev, "local-owner",
                new CreateBacklogItem(storyId, "User Story", "US", ParentId: parentId))).Revision;
            parentId = storyId;
        }

        var itemId = Guid.NewGuid();
        var create = kind == "Bug"
            ? new CreateBacklogItem(itemId, kind, "Target Bug", ExpectedBehavior: "Expected", ActualBehavior: "Actual")
            : new CreateBacklogItem(itemId, kind, $"Target {kind}", ParentId: parentId);

        var receipt = service.Execute(new BacklogOperation(productId, Guid.NewGuid(), rev, "local-owner", create));
        Assert.True(receipt.Accepted);
        return (receipt.Revision, itemId);
    }
}
