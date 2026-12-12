using System.Collections.Immutable;
using BoardPlanning.Tests.TestSupport;
using ProductBacklog.Applications;
using ProductBacklog.Domains;
using ProductRegistry.Applications;
using Xunit;

namespace BoardPlanning.Tests.ProductBacklog;

public sealed class BacklogReopenAndLifecycleTests : IDisposable
{
    private readonly TemporaryBoardDatabase _db = new();

    public void Dispose() => _db.Dispose();

    [Fact]
    public void Should_match_spec_default_flows_for_all_five_item_kinds()
    {
        var defaults = ItemFlow.Defaults();
        Assert.Equal(
            PlanningOracles.AllItemKinds.OrderBy(k => k, StringComparer.Ordinal),
            defaults.Keys.OrderBy(k => k, StringComparer.Ordinal));

        foreach (var kind in PlanningOracles.AllItemKinds)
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

    [Theory]
    [InlineData("Epic", new[] { "active", "done" })]
    [InlineData("Feature", new[] { "active", "validating", "done" })]
    [InlineData("User Story", new[] { "active", "testing", "done" })]
    [InlineData("Task", new[] { "active", "done" })]
    [InlineData("Bug", new[] { "triaged", "active", "retesting", "done" })]
    public void Should_close_and_reopen_preserving_identity_and_history_for_each_item_kind_in_sqlite(
        string kind, string[] closePath)
    {
        var productId = GivenRegisteredProduct($"Lifecycle-{kind}");
        var service = _db.CreateBacklogService();
        var (revision, itemId) = GivenItemOfKind(service, productId, kind);

        // Skipping straight from initial "new" to "done" is rejected by all default flows.
        var skipToDone = service.Execute(new BacklogOperation(productId, Guid.NewGuid(), revision, "local-owner",
            new TransitionBacklogItem(itemId, "done")));
        Assert.False(skipToDone.Accepted);
        Assert.Equal(409, skipToDone.Status);

        foreach (var step in closePath)
        {
            var next = service.Execute(new BacklogOperation(productId, Guid.NewGuid(), revision, "local-owner",
                new TransitionBacklogItem(itemId, step)));
            Assert.True(next.Accepted);
            revision = next.Revision;
        }

        var closed = service.GetBacklog(productId).Items.Single(i => i.Id == itemId);
        Assert.Equal("done", closed.StateId);
        Assert.Equal("closed", closed.Status);

        // When reopening from closed "done" to open "active".
        var reopen = service.Execute(new BacklogOperation(productId, Guid.NewGuid(), revision, "reopener",
            new TransitionBacklogItem(itemId, "active", Reason: "需要追加驗證")));
        Assert.True(reopen.Accepted);
        revision = reopen.Revision;

        var reopened = _db.Reopen().CreateBacklogService().GetBacklog(productId).Items.Single(i => i.Id == itemId);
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

    [Fact]
    public void Should_preserve_bug_duplicate_history_and_linked_items_when_reopening_and_reclosing_bug()
    {
        var productId = GivenRegisteredProduct("Bug 重開驗證");
        var otherProductId = GivenRegisteredProduct("鄰近產品");
        var service = _db.CreateBacklogService();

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

        // Invalid bug_resolution cases must be rejected with 400 and leave revision unchanged.
        Assert.Equal(400, service.Execute(new BacklogOperation(productId, Guid.NewGuid(), rev, "triage-actor",
            new TransitionBacklogItem(duplicateBugId, "done", "自我重複", "duplicate", duplicateBugId))).Status);
        Assert.Equal(400, service.Execute(new BacklogOperation(productId, Guid.NewGuid(), rev, "triage-actor",
            new TransitionBacklogItem(duplicateBugId, "done", "指向 Epic", "duplicate", epicId))).Status);
        Assert.Equal(400, service.Execute(new BacklogOperation(productId, Guid.NewGuid(), rev, "triage-actor",
            new TransitionBacklogItem(duplicateBugId, "done", "跨產品原單", "duplicate", otherProductBugId))).Status);
        Assert.Equal(400, service.Execute(new BacklogOperation(productId, Guid.NewGuid(), rev, "triage-actor",
            new TransitionBacklogItem(duplicateBugId, "done", "不修不可帶原單", "wont_fix", originalBugId))).Status);
        Assert.Equal(400, service.Execute(new BacklogOperation(productId, Guid.NewGuid(), rev, "triage-actor",
            new TransitionBacklogItem(duplicateBugId, "done", "   ", "wont_fix", null))).Status);

        // Close via bug_resolution = duplicate.
        var dupClose = service.Execute(new BacklogOperation(productId, Guid.NewGuid(), rev, "triage-actor",
            new TransitionBacklogItem(duplicateBugId, "done", "相同問題", "duplicate", originalBugId)));
        Assert.True(dupClose.Accepted);
        rev = dupClose.Revision;

        // Reopen duplicate Bug -> active.
        var reopen = service.Execute(new BacklogOperation(productId, Guid.NewGuid(), rev, "dev-actor",
            new TransitionBacklogItem(duplicateBugId, "active", "其實是不同根因")));
        Assert.True(reopen.Accepted);
        rev = reopen.Revision;

        // Re-close via retesting -> done; passing resolution on a normal edge must fail (400).
        rev = service.Execute(new BacklogOperation(productId, Guid.NewGuid(), rev, "dev-actor",
            new TransitionBacklogItem(duplicateBugId, "retesting"))).Revision;
        var invalidResolutionOnNormalEdge = service.Execute(new BacklogOperation(productId, Guid.NewGuid(), rev, "qa-actor",
            new TransitionBacklogItem(duplicateBugId, "done", "誤帶處置", "wont_fix", null)));
        Assert.False(invalidResolutionOnNormalEdge.Accepted);
        Assert.Equal(400, invalidResolutionOnNormalEdge.Status);

        var normalClose = service.Execute(new BacklogOperation(productId, Guid.NewGuid(), rev, "qa-actor",
            new TransitionBacklogItem(duplicateBugId, "done", "複測通過")));
        Assert.True(normalClose.Accepted);

        var backlog = _db.Reopen().CreateBacklogService().GetBacklog(productId);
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

    [Fact]
    public void Should_keep_parent_and_children_states_independent_when_closing_or_reopening()
    {
        var productId = GivenRegisteredProduct("父子獨立狀態");
        var service = _db.CreateBacklogService();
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

        // Close Epic while children are still open.
        rev = service.Execute(new BacklogOperation(productId, Guid.NewGuid(), rev, "local-owner",
            new TransitionBacklogItem(epicId, "active"))).Revision;
        rev = service.Execute(new BacklogOperation(productId, Guid.NewGuid(), rev, "local-owner",
            new TransitionBacklogItem(epicId, "done"))).Revision;

        var afterEpicClosed = service.GetBacklog(productId).Items;
        Assert.Equal("closed", afterEpicClosed.Single(i => i.Id == epicId).Status);
        Assert.Equal("open", afterEpicClosed.Single(i => i.Id == featureId).Status);
        Assert.Equal("open", afterEpicClosed.Single(i => i.Id == storyId).Status);
        Assert.Equal("open", afterEpicClosed.Single(i => i.Id == taskId).Status);

        // Close Task, then reopen Epic -> Task stays closed and Feature stays open.
        rev = service.Execute(new BacklogOperation(productId, Guid.NewGuid(), rev, "local-owner",
            new TransitionBacklogItem(taskId, "active"))).Revision;
        rev = service.Execute(new BacklogOperation(productId, Guid.NewGuid(), rev, "local-owner",
            new TransitionBacklogItem(taskId, "done"))).Revision;
        rev = service.Execute(new BacklogOperation(productId, Guid.NewGuid(), rev, "local-owner",
            new TransitionBacklogItem(epicId, "active"))).Revision;

        var afterEpicReopened = service.GetBacklog(productId).Items;
        Assert.Equal("open", afterEpicReopened.Single(i => i.Id == epicId).Status);
        Assert.Equal("open", afterEpicReopened.Single(i => i.Id == featureId).Status);
        Assert.Equal("closed", afterEpicReopened.Single(i => i.Id == taskId).Status);
        Assert.Equal("done", afterEpicReopened.Single(i => i.Id == taskId).StateId);
    }

    [Fact]
    public void Should_enforce_reopen_and_reachability_invariants_in_configure_flow_and_preserve_history_labels()
    {
        var productId = GivenRegisteredProduct("流程配置");
        var service = _db.CreateBacklogService();
        var epicId = Guid.NewGuid();

        var rev = service.Execute(new BacklogOperation(productId, Guid.NewGuid(), 0, "local-owner",
            new CreateBacklogItem(epicId, "Epic", "核心成果"))).Revision;
        rev = service.Execute(new BacklogOperation(productId, Guid.NewGuid(), rev, "local-owner",
            new TransitionBacklogItem(epicId, "active"))).Revision;
        rev = service.Execute(new BacklogOperation(productId, Guid.NewGuid(), rev, "local-owner",
            new TransitionBacklogItem(epicId, "done"))).Revision;

        var baseFlow = service.GetBacklog(productId).Flows["Epic"];

        // 1. Removing reopen transition from "done" -> 400.
        var withoutReopen = baseFlow with
        {
            Transitions = baseFlow.Transitions.Where(t => t.From != "done").ToImmutableList()
        };
        Assert.Equal(400, service.Execute(new BacklogOperation(productId, Guid.NewGuid(), rev, "local-owner",
            new ConfigureFlow("Epic", withoutReopen))).Status);

        // 2. Adding a second closed state "archived" without a direct reopen edge -> 400.
        var multiClosedMissingReopen = baseFlow with
        {
            States = baseFlow.States.Add(new FlowState("archived", "封存", "closed")),
            Transitions = baseFlow.Transitions.Add(new FlowTransition("done", "archived", "normal"))
        };
        Assert.Equal(400, service.Execute(new BacklogOperation(productId, Guid.NewGuid(), rev, "local-owner",
            new ConfigureFlow("Epic", multiClosedMissingReopen))).Status);

        // 3. Reserved state IDs ("prototype", "constructor") or unreachable state -> 400.
        var reservedId = baseFlow with
        {
            States = baseFlow.States.Add(new FlowState("prototype", "Reserved", "open")),
            Transitions = baseFlow.Transitions
                .Add(new FlowTransition("active", "prototype", "normal"))
                .Add(new FlowTransition("prototype", "done", "normal"))
        };
        Assert.Equal(400, service.Execute(new BacklogOperation(productId, Guid.NewGuid(), rev, "local-owner",
            new ConfigureFlow("Epic", reservedId))).Status);

        var unreachable = baseFlow with
        {
            States = baseFlow.States.Add(new FlowState("orphan", "孤立", "open")),
            Transitions = baseFlow.Transitions.Add(new FlowTransition("orphan", "done", "normal"))
        };
        Assert.Equal(400, service.Execute(new BacklogOperation(productId, Guid.NewGuid(), rev, "local-owner",
            new ConfigureFlow("Epic", unreachable))).Status);

        // 4. Replacing in-use "done" state ID or changing its category while Epic is in "done" -> 409.
        var replacedInUseId = new ItemFlow(
            baseFlow.Initial,
            baseFlow.States.Select(s => s.Id == "done" ? s with { Id = "complete" } : s).ToImmutableList(),
            baseFlow.Transitions.Select(t => new FlowTransition(
                t.From == "done" ? "complete" : t.From,
                t.To == "done" ? "complete" : t.To,
                t.Mode)).ToImmutableList());
        Assert.Equal(409, service.Execute(new BacklogOperation(productId, Guid.NewGuid(), rev, "local-owner",
            new ConfigureFlow("Epic", replacedInUseId))).Status);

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
        Assert.Equal(409, service.Execute(new BacklogOperation(productId, Guid.NewGuid(), rev, "local-owner",
            new ConfigureFlow("Epic", flippedCategory))).Status);

        // 5. Valid custom flow: rename "done" label to "已確認" and add "review" state, then reopen & re-close.
        var validCustomFlow = new ItemFlow(
            baseFlow.Initial,
            baseFlow.States
                .Select(s => s.Id == "done" ? s with { Label = "已確認" } : s)
                .Append(new FlowState("review", "複核", "open"))
                .ToImmutableList(),
            baseFlow.Transitions
                .Add(new FlowTransition("active", "review", "normal"))
                .Add(new FlowTransition("review", "done", "normal")));

        var configureReceipt = service.Execute(new BacklogOperation(productId, Guid.NewGuid(), rev, "local-owner",
            new ConfigureFlow("Epic", validCustomFlow)));
        Assert.True(configureReceipt.Accepted);
        rev = configureReceipt.Revision;

        // Reopen Epic (done -> active), go through review -> done.
        rev = service.Execute(new BacklogOperation(productId, Guid.NewGuid(), rev, "local-owner",
            new TransitionBacklogItem(epicId, "active"))).Revision;
        rev = service.Execute(new BacklogOperation(productId, Guid.NewGuid(), rev, "local-owner",
            new TransitionBacklogItem(epicId, "review"))).Revision;
        rev = service.Execute(new BacklogOperation(productId, Guid.NewGuid(), rev, "local-owner",
            new TransitionBacklogItem(epicId, "done"))).Revision;

        var epic = _db.Reopen().CreateBacklogService().GetBacklog(productId).Items.Single(i => i.Id == epicId);
        // Historical pre-rename transition retains "Done"; post-rename transitions record "已確認".
        Assert.Equal("Done", epic.History[2].To.Label);
        Assert.Equal("已確認", epic.History[3].From?.Label);
        Assert.Equal("已確認", epic.History[^1].To.Label);
    }

    private Guid GivenRegisteredProduct(string name)
    {
        var productId = Guid.NewGuid();
        var receipt = _db.CreateRegistryService().Change(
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
