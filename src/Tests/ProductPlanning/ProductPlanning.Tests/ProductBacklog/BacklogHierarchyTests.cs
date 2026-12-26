using ProductPlanning.Tests.TestSupport;
using ProductBacklog.Applications;
using ProductBacklog.Domains;
using ProductRegistry.Applications;
using Xunit;

namespace ProductPlanning.Tests.ProductBacklog;

public sealed class BacklogHierarchyTests : IDisposable
{
    private readonly TemporaryBoardDatabase _db = new();

    public void Dispose() => _db.Dispose();

    public static IEnumerable<object?[]> AllKindParentCombinations()
    {
        string?[] parentKinds = [null, "Epic", "Feature", "User Story", "Task", "Bug"];
        foreach (var childKind in PlanningOracles.AllItemKinds)
        {
            foreach (var parentKind in parentKinds)
            {
                yield return [childKind, parentKind];
            }
        }
    }

    [Theory]
    [MemberData(nameof(AllKindParentCombinations))]
    public void Should_enforce_typed_hierarchy_matrix_against_spec_oracle_in_real_sqlite(
        string childKind, string? parentKind)
    {
        var backlog = GivenCompleteBacklog("稻禾預約");

        var receipt = WhenCreatingItem(backlog, childKind, parentKind);

        ThenCreationMatchesHierarchyOracle(backlog, receipt, childKind, parentKind);
    }

    [Fact]
    public void Should_reject_cross_product_parent_and_cross_product_bug_story_link_in_real_sqlite()
    {
        var product = GivenRegisteredProduct("產品 A");
        var other = GivenEpicAndStoryInAnotherProduct();

        var feature = WhenParentingFeatureUnderAnotherProduct(product, other.Epic);
        var bug = WhenRelatingBugToAnotherProduct(product, other.Story);

        ThenNeitherItemIsCreated(product, feature, bug);
    }

    [Fact]
    public void Should_require_bug_behaviors_and_story_only_links_and_forbid_bug_fields_on_other_kinds()
    {
        var backlog = GivenCompleteBacklog("醫療排程");

        var missingExpected = WhenReportingBug(backlog, "  ", "實際");
        var missingActual = WhenReportingBug(backlog, "預期", "");
        ThenBothBugBehaviorsAreRequired(missingExpected, missingActual);

        var (epic, feature) = WhenGivingBugFieldsToOtherKinds(backlog);
        ThenBugFieldsAreRejected(epic, feature);

        var taskLink = WhenRelatingBugToTask(backlog);
        ThenBugCannotReferToTask(taskLink);

        var linked = WhenRelatingBugToStory(backlog);
        ThenBugStaysAtRootAndRefersToStory(backlog, linked);

        var cleared = WhenClearingStoryLink(backlog, linked.Revision);
        ThenBugStaysAtRootWithoutStory(backlog, cleared);
    }

    [Fact]
    public void Should_reorder_within_same_parent_only_and_preserve_sibling_order_and_children()
    {
        var order = GivenTwoEpicsWithOrderedFeaturesAndARootBug();

        var root = WhenMovingBefore(order, order.First, order.Epic);
        var other = WhenMovingBefore(order, order.First, order.OtherFeature);
        ThenMovingAcrossParentsIsRejected(root, other);
        ThenSiblingOrderIsUnchanged(order);

        WhenReorderingSiblings(order, order.Bug, order.Epic);
        WhenReorderingSiblings(order, order.Last, order.First);
        ThenLastFeatureIsFirst(order);

        WhenReorderingSiblings(order, order.Last, before: null);
        WhenReorderingSiblings(order, order.First, order.First);
        ThenReopenedOrderKeepsBothFamiliesAndAdvancesTheMovedItem(order);
    }

    private sealed record Backlog(Guid ProductId, int Revision, Dictionary<string, Guid> Ids);

    private Backlog GivenCompleteBacklog(string name)
    {
        var productId = GivenRegisteredProduct(name);
        var (revision, ids) = GivenCompleteFourLayerAndBugItems(_db.CreateBacklogService(), productId);
        return new Backlog(productId, revision, ids);
    }

    private (Guid Epic, Guid Story) GivenEpicAndStoryInAnotherProduct()
    {
        var productB = GivenRegisteredProduct("產品 B");
        var service = _db.CreateBacklogService();

        var epicB = Guid.NewGuid();
        var featureB = Guid.NewGuid();
        var storyB = Guid.NewGuid();
        Assert.True(service.Execute(new BacklogOperation(productB, Guid.NewGuid(), 0, "local-owner",
            new CreateBacklogItem(epicB, "Epic", "B Epic"))).Accepted);
        Assert.True(service.Execute(new BacklogOperation(productB, Guid.NewGuid(), 1, "local-owner",
            new CreateBacklogItem(featureB, "Feature", "B Feature", ParentId: epicB))).Accepted);
        Assert.True(service.Execute(new BacklogOperation(productB, Guid.NewGuid(), 2, "local-owner",
            new CreateBacklogItem(storyB, "User Story", "B Story", ParentId: featureB))).Accepted);
        return (epicB, storyB);
    }

    private BacklogReceipt WhenParentingFeatureUnderAnotherProduct(Guid productA, Guid epicB)
    {
        var service = _db.CreateBacklogService();
        return service.Execute(new BacklogOperation(productA, Guid.NewGuid(), 0, "local-owner",
            new CreateBacklogItem(Guid.NewGuid(), "Feature", "跨產品 Feature", ParentId: epicB)));
    }

    private BacklogReceipt WhenRelatingBugToAnotherProduct(Guid productA, Guid storyB)
    {
        var service = _db.CreateBacklogService();
        return service.Execute(new BacklogOperation(productA, Guid.NewGuid(), 0, "local-owner",
            new CreateBacklogItem(Guid.NewGuid(), "Bug", "跨產品 Bug",
                RelatedStoryId: storyB, ExpectedBehavior: "預期", ActualBehavior: "實際")));
    }

    private void ThenNeitherItemIsCreated(Guid productA, BacklogReceipt crossParent, BacklogReceipt crossStoryBug)
    {
        var service = _db.CreateBacklogService();
        Assert.False(crossParent.Accepted);
        Assert.Equal(400, crossParent.Status);
        Assert.Equal(0, crossParent.Revision);
        Assert.False(crossStoryBug.Accepted);
        Assert.Equal(400, crossStoryBug.Status);
        Assert.Equal(0, crossStoryBug.Revision);
        Assert.Empty(service.GetBacklog(productA).Items);
    }

    private BacklogReceipt WhenReportingBug(Backlog backlog, string expected, string actual) =>
        Submit(backlog, new CreateBacklogItem(Guid.NewGuid(), "Bug", "行為缺漏", ExpectedBehavior: expected, ActualBehavior: actual));

    private static void ThenBothBugBehaviorsAreRequired(BacklogReceipt missingExpected, BacklogReceipt missingActual)
    {
        Assert.False(missingExpected.Accepted);
        Assert.Equal(400, missingExpected.Status);
        Assert.False(missingActual.Accepted);
        Assert.Equal(400, missingActual.Status);
    }

    private (BacklogReceipt Epic, BacklogReceipt Feature) WhenGivingBugFieldsToOtherKinds(Backlog backlog)
    {
        var epic = Submit(backlog, new CreateBacklogItem(Guid.NewGuid(), "Epic", "誤填預期", ExpectedBehavior: "預期"));
        var feature = Submit(backlog, new CreateBacklogItem(Guid.NewGuid(), "Feature", "誤連 Story",
            ParentId: backlog.Ids["Epic"], RelatedStoryId: backlog.Ids["User Story"]));
        return (epic, feature);
    }

    private static void ThenBugFieldsAreRejected(BacklogReceipt nonBugWithExpected, BacklogReceipt nonBugWithStory)
    {
        Assert.Equal(400, nonBugWithExpected.Status);
        Assert.Equal(400, nonBugWithStory.Status);
    }

    private BacklogReceipt Submit(Backlog backlog, BacklogChange change) =>
        _db.CreateBacklogService().Execute(new BacklogOperation(backlog.ProductId, Guid.NewGuid(), backlog.Revision, "local-owner", change));

    private BacklogReceipt WhenRelatingBugToTask(Backlog backlog)
    {
        var bugId = backlog.Ids["Bug"];
        var bugItem = _db.CreateBacklogService().GetBacklog(backlog.ProductId).Items.Single(i => i.Id == bugId);
        return Submit(backlog, new EditBacklogItem(bugId, bugItem.Title, bugItem.Description, backlog.Ids["Task"],
            bugItem.ExpectedBehavior, bugItem.ActualBehavior, null, false));
    }

    private static void ThenBugCannotReferToTask(BacklogReceipt linkToTask)
    {
        Assert.False(linkToTask.Accepted);
        Assert.Equal(400, linkToTask.Status);
    }

    private BacklogReceipt WhenRelatingBugToStory(Backlog backlog) =>
        Submit(backlog, new EditBacklogItem(backlog.Ids["Bug"], "週日停診邊界", "補充說明", backlog.Ids["User Story"],
            "週日停診", "週日仍可選取", null, false));

    private void ThenBugStaysAtRootAndRefersToStory(Backlog backlog, BacklogReceipt linkToStory)
    {
        Assert.True(linkToStory.Accepted);
        var linkedBug = _db.CreateBacklogService().GetBacklog(backlog.ProductId).Items.Single(i => i.Id == backlog.Ids["Bug"]);
        Assert.Equal(backlog.Ids["User Story"], linkedBug.RelatedStoryId);
        Assert.Null(linkedBug.ParentId);
        Assert.Equal(linkToStory.Revision.ToString(), linkedBug.SourceVersion);
    }

    private BacklogReceipt WhenClearingStoryLink(Backlog backlog, int revision)
    {
        var bugId = backlog.Ids["Bug"];
        var linkedBug = _db.CreateBacklogService().GetBacklog(backlog.ProductId).Items.Single(i => i.Id == bugId);
        return Submit(backlog with { Revision = revision }, new EditBacklogItem(bugId, linkedBug.Title, linkedBug.Description, null,
            linkedBug.ExpectedBehavior, linkedBug.ActualBehavior, null, false));
    }

    private void ThenBugStaysAtRootWithoutStory(Backlog backlog, BacklogReceipt unlinked)
    {
        Assert.True(unlinked.Accepted);
        var clearedBug = _db.CreateBacklogService().GetBacklog(backlog.ProductId).Items.Single(i => i.Id == backlog.Ids["Bug"]);
        Assert.Null(clearedBug.RelatedStoryId);
        Assert.Null(clearedBug.ParentId);
    }

    private sealed record FamilyOrder(Guid Product, Guid Epic, Guid OtherEpic, Guid Bug,
        Guid First, Guid Middle, Guid Last, Guid OtherFeature)
    {
        public int Revision { get; set; }
    }

    private FamilyOrder GivenTwoEpicsWithOrderedFeaturesAndARootBug()
    {
        var productId = GivenRegisteredProduct("排序驗證");
        var service = _db.CreateBacklogService();

        var epic1 = Guid.NewGuid();
        var epic2 = Guid.NewGuid();
        var bug = Guid.NewGuid();
        var feat1A = Guid.NewGuid();
        var feat1B = Guid.NewGuid();
        var feat1C = Guid.NewGuid();
        var feat2A = Guid.NewGuid();

        BacklogChange[] setup =
        [
            new CreateBacklogItem(epic1, "Epic", "Epic 1"),
            new CreateBacklogItem(epic2, "Epic", "Epic 2"),
            new CreateBacklogItem(bug, "Bug", "Root Bug", ExpectedBehavior: "預期", ActualBehavior: "實際"),
            new CreateBacklogItem(feat1A, "Feature", "F1-A", ParentId: epic1),
            new CreateBacklogItem(feat1B, "Feature", "F1-B", ParentId: epic1),
            new CreateBacklogItem(feat1C, "Feature", "F1-C", ParentId: epic1),
            new CreateBacklogItem(feat2A, "Feature", "F2-A", ParentId: epic2)
        ];

        var rev = 0;
        foreach (var change in setup)
        {
            var r = service.Execute(new BacklogOperation(productId, Guid.NewGuid(), rev, "local-owner", change));
            Assert.True(r.Accepted);
            rev = r.Revision;
        }
        return new FamilyOrder(productId, epic1, epic2, bug, feat1A, feat1B, feat1C, feat2A) { Revision = rev };
    }

    private BacklogReceipt WhenMovingBefore(FamilyOrder order, Guid id, Guid? before) =>
        _db.CreateBacklogService().Execute(new BacklogOperation(order.Product, Guid.NewGuid(), order.Revision, "local-owner",
            new MoveBacklogItem(id, before)));

    private void WhenReorderingSiblings(FamilyOrder order, Guid id, Guid? before)
    {
        var move = WhenMovingBefore(order, id, before);
        Assert.True(move.Accepted);
        order.Revision = move.Revision;
    }

    private static void ThenMovingAcrossParentsIsRejected(BacklogReceipt crossToRoot, BacklogReceipt crossToOtherEpic)
    {
        Assert.Equal(409, crossToRoot.Status);
        Assert.Equal(409, crossToOtherEpic.Status);
    }

    private void ThenSiblingOrderIsUnchanged(FamilyOrder order)
    {
        var current = _db.CreateBacklogService().GetBacklog(order.Product);
        Assert.Equal(order.Revision, current.Revision);
        Assert.Equal(new[] { order.First, order.Middle, order.Last }, current.Items.Where(i => i.ParentId == order.Epic).Select(i => i.Id));
    }

    private void ThenLastFeatureIsFirst(FamilyOrder order)
    {
        var current = _db.CreateBacklogService().GetBacklog(order.Product);
        Assert.Equal(new[] { order.Last, order.First, order.Middle }, current.Items.Where(i => i.ParentId == order.Epic).Select(i => i.Id));
    }

    private void ThenReopenedOrderKeepsBothFamiliesAndAdvancesTheMovedItem(FamilyOrder order)
    {
        var (productId, epic1, epic2, bug, feat1A, feat1B, feat1C, feat2A) = order;
        var rev = order.Revision;
        var reopened = _db.Reopen().CreateBacklogService().GetBacklog(productId);
        Assert.Equal(rev, reopened.Revision);
        Assert.Equal(new[] { bug, epic1, epic2 }, reopened.Items.Where(i => i.ParentId == null).Select(i => i.Id));
        Assert.Equal(new[] { feat1A, feat1B, feat1C }, reopened.Items.Where(i => i.ParentId == epic1).Select(i => i.Id));
        Assert.Equal(new[] { feat2A }, reopened.Items.Where(i => i.ParentId == epic2).Select(i => i.Id));
        Assert.Equal(rev.ToString(), reopened.Items.Single(i => i.Id == feat1A).SourceVersion);
    }

    private Guid GivenRegisteredProduct(string name)
    {
        var productId = Guid.NewGuid();
        var receipt = _db.CreateRegistryService().Change(
            new ProductChange(productId, Guid.NewGuid(), 0, name, RegistrationAction.Create));
        Assert.True(receipt.Accepted);
        return productId;
    }

    private static (int Revision, Dictionary<string, Guid> IdsByKind) GivenCompleteFourLayerAndBugItems(
        ProductBacklogService service, Guid productId)
    {
        var epicId = Guid.NewGuid();
        var featureId = Guid.NewGuid();
        var storyId = Guid.NewGuid();
        var taskId = Guid.NewGuid();
        var bugId = Guid.NewGuid();

        BacklogChange[] items =
        [
            new CreateBacklogItem(epicId, "Epic", "線上預約"),
            new CreateBacklogItem(featureId, "Feature", "挑選時段", ParentId: epicId),
            new CreateBacklogItem(storyId, "User Story", "看到可約時段", ParentId: featureId),
            new CreateBacklogItem(taskId, "Task", "列出週末邊界", ParentId: storyId),
            new CreateBacklogItem(bugId, "Bug", "週日顯示可預約", ExpectedBehavior: "週日停診", ActualBehavior: "週日可選")
        ];

        var revision = 0;
        foreach (var item in items)
        {
            var receipt = service.Execute(new BacklogOperation(productId, Guid.NewGuid(), revision, "local-owner", item));
            Assert.True(receipt.Accepted);
            revision = receipt.Revision;
        }

        return (revision, new Dictionary<string, Guid>
        {
            ["Epic"] = epicId,
            ["Feature"] = featureId,
            ["User Story"] = storyId,
            ["Task"] = taskId,
            ["Bug"] = bugId
        });
    }

    private BacklogReceipt WhenCreatingItem(Backlog backlog, string kind, string? parentKind)
    {
        Guid? parentId = parentKind is null ? null : backlog.Ids[parentKind];
        var itemId = Guid.NewGuid();
        var change = kind == "Bug"
            ? new CreateBacklogItem(itemId, kind, $"New {kind}", ParentId: parentId,
                ExpectedBehavior: "Expected", ActualBehavior: "Actual")
            : new CreateBacklogItem(itemId, kind, $"New {kind}", ParentId: parentId);

        return Submit(backlog, change);
    }

    private void ThenCreationMatchesHierarchyOracle(Backlog backlog, BacklogReceipt receipt, string childKind, string? parentKind)
    {
        var expectedAllowed = PlanningOracles.IsAllowedParent(childKind, parentKind);
        var (productId, priorRevision, _) = backlog;
        var service = _db.CreateBacklogService();
        if (expectedAllowed)
        {
            Assert.True(receipt.Accepted);
            Assert.Equal(200, receipt.Status);
            Assert.Equal(priorRevision + 1, receipt.Revision);
            Assert.Null(receipt.Error);
            Assert.Equal(priorRevision + 1, service.GetBacklog(productId).Revision);
        }
        else
        {
            Assert.False(receipt.Accepted);
            Assert.Equal(400, receipt.Status);
            Assert.Equal(priorRevision, receipt.Revision);
            Assert.NotNull(receipt.Error);
            Assert.Equal(priorRevision, service.GetBacklog(productId).Revision);
        }
    }
}
