using BoardPlanning.Tests.TestSupport;
using ProductBacklog.Applications;
using ProductBacklog.Domains;
using ProductRegistry.Applications;
using Xunit;

namespace BoardPlanning.Tests.ProductBacklog;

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
        var productId = GivenRegisteredProduct("稻禾預約");
        var service = _db.CreateBacklogService();
        var (revision, idsByKind) = GivenCompleteFourLayerAndBugItems(service, productId);
        Guid? parentId = parentKind is null ? null : idsByKind[parentKind];

        var receipt = WhenCreatingItem(service, productId, revision, childKind, parentId);

        var expectedAllowed = PlanningOracles.IsAllowedParent(childKind, parentKind);
        ThenCreationMatchesHierarchyOracle(service, productId, revision, receipt, expectedAllowed);
    }

    [Fact]
    public void Should_reject_cross_product_parent_and_cross_product_bug_story_link_in_real_sqlite()
    {
        var productA = GivenRegisteredProduct("產品 A");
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

        // Product A attempts to parent a Feature under Product B's Epic.
        var crossParent = service.Execute(new BacklogOperation(productA, Guid.NewGuid(), 0, "local-owner",
            new CreateBacklogItem(Guid.NewGuid(), "Feature", "跨產品 Feature", ParentId: epicB)));
        Assert.False(crossParent.Accepted);
        Assert.Equal(400, crossParent.Status);
        Assert.Equal(0, crossParent.Revision);

        // Product A attempts to link a Bug to Product B's User Story.
        var crossStoryBug = service.Execute(new BacklogOperation(productA, Guid.NewGuid(), 0, "local-owner",
            new CreateBacklogItem(Guid.NewGuid(), "Bug", "跨產品 Bug",
                RelatedStoryId: storyB, ExpectedBehavior: "預期", ActualBehavior: "實際")));
        Assert.False(crossStoryBug.Accepted);
        Assert.Equal(400, crossStoryBug.Status);
        Assert.Equal(0, crossStoryBug.Revision);
        Assert.Empty(service.GetBacklog(productA).Items);
    }

    [Fact]
    public void Should_require_bug_behaviors_and_story_only_links_and_forbid_bug_fields_on_other_kinds()
    {
        var productId = GivenRegisteredProduct("醫療排程");
        var service = _db.CreateBacklogService();
        var (revision, ids) = GivenCompleteFourLayerAndBugItems(service, productId);

        // Bug missing expected or actual behavior -> 400
        var missingExpected = service.Execute(new BacklogOperation(productId, Guid.NewGuid(), revision, "local-owner",
            new CreateBacklogItem(Guid.NewGuid(), "Bug", "缺預期", ExpectedBehavior: "  ", ActualBehavior: "實際")));
        Assert.False(missingExpected.Accepted);
        Assert.Equal(400, missingExpected.Status);

        var missingActual = service.Execute(new BacklogOperation(productId, Guid.NewGuid(), revision, "local-owner",
            new CreateBacklogItem(Guid.NewGuid(), "Bug", "缺實際", ExpectedBehavior: "預期", ActualBehavior: "")));
        Assert.False(missingActual.Accepted);
        Assert.Equal(400, missingActual.Status);

        // Non-Bug item with Bug fields -> 400
        var nonBugWithExpected = service.Execute(new BacklogOperation(productId, Guid.NewGuid(), revision, "local-owner",
            new CreateBacklogItem(Guid.NewGuid(), "Epic", "誤填預期", ExpectedBehavior: "預期")));
        var nonBugWithStory = service.Execute(new BacklogOperation(productId, Guid.NewGuid(), revision, "local-owner",
            new CreateBacklogItem(Guid.NewGuid(), "Feature", "誤連 Story", ParentId: ids["Epic"], RelatedStoryId: ids["User Story"])));
        Assert.Equal(400, nonBugWithExpected.Status);
        Assert.Equal(400, nonBugWithStory.Status);

        // Bug linking to non-Story (e.g., Task or Epic) -> 400; linking to User Story -> 200; clearing -> 200
        var bugId = ids["Bug"];
        var bugItem = service.GetBacklog(productId).Items.Single(i => i.Id == bugId);

        var linkToTask = service.Execute(new BacklogOperation(productId, Guid.NewGuid(), revision, "local-owner",
            new EditBacklogItem(bugId, bugItem.Title, bugItem.Description, ids["Task"],
                bugItem.ExpectedBehavior, bugItem.ActualBehavior, null, false)));
        Assert.False(linkToTask.Accepted);
        Assert.Equal(400, linkToTask.Status);

        var linkToStory = service.Execute(new BacklogOperation(productId, Guid.NewGuid(), revision, "local-owner",
            new EditBacklogItem(bugId, "週日停診邊界", "補充說明", ids["User Story"],
                "週日停診", "週日仍可選取", null, false)));
        Assert.True(linkToStory.Accepted);
        revision = linkToStory.Revision;

        var linkedBug = service.GetBacklog(productId).Items.Single(i => i.Id == bugId);
        Assert.Equal(ids["User Story"], linkedBug.RelatedStoryId);
        Assert.Null(linkedBug.ParentId);
        Assert.Equal(revision.ToString(), linkedBug.SourceVersion);

        // Clearing RelatedStoryId keeps Bug at root.
        var unlinked = service.Execute(new BacklogOperation(productId, Guid.NewGuid(), revision, "local-owner",
            new EditBacklogItem(bugId, linkedBug.Title, linkedBug.Description, null,
                linkedBug.ExpectedBehavior, linkedBug.ActualBehavior, null, false)));
        Assert.True(unlinked.Accepted);
        var clearedBug = service.GetBacklog(productId).Items.Single(i => i.Id == bugId);
        Assert.Null(clearedBug.RelatedStoryId);
        Assert.Null(clearedBug.ParentId);
    }

    [Fact]
    public void Should_reorder_within_same_parent_only_and_preserve_sibling_order_and_children()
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

        // Cross-parent moves must fail with 409 and preserve existing order.
        var crossToRoot = service.Execute(new BacklogOperation(productId, Guid.NewGuid(), rev, "local-owner",
            new MoveBacklogItem(feat1A, epic1)));
        var crossToOtherEpic = service.Execute(new BacklogOperation(productId, Guid.NewGuid(), rev, "local-owner",
            new MoveBacklogItem(feat1A, feat2A)));
        Assert.Equal(409, crossToRoot.Status);
        Assert.Equal(409, crossToOtherEpic.Status);

        // Move root Bug before Epic 1 -> root order becomes [bug, epic1, epic2].
        var moveRoot = service.Execute(new BacklogOperation(productId, Guid.NewGuid(), rev, "local-owner",
            new MoveBacklogItem(bug, epic1)));
        Assert.True(moveRoot.Accepted);
        rev = moveRoot.Revision;

        // Move feat1C before feat1A -> Epic 1 children become [feat1C, feat1A, feat1B].
        var moveFeature = service.Execute(new BacklogOperation(productId, Guid.NewGuid(), rev, "local-owner",
            new MoveBacklogItem(feat1C, feat1A)));
        Assert.True(moveFeature.Accepted);
        rev = moveFeature.Revision;

        // Move feat1C to end (beforeId: null) -> Epic 1 children become [feat1A, feat1B, feat1C].
        var moveToEnd = service.Execute(new BacklogOperation(productId, Guid.NewGuid(), rev, "local-owner",
            new MoveBacklogItem(feat1C, null)));
        Assert.True(moveToEnd.Accepted);
        rev = moveToEnd.Revision;

        // Move feat1A before itself -> order preserved, SourceVersion bumped.
        var moveSelf = service.Execute(new BacklogOperation(productId, Guid.NewGuid(), rev, "local-owner",
            new MoveBacklogItem(feat1A, feat1A)));
        Assert.True(moveSelf.Accepted);
        rev = moveSelf.Revision;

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

    private static BacklogReceipt WhenCreatingItem(
        ProductBacklogService service, Guid productId, int expectedRevision, string kind, Guid? parentId)
    {
        var itemId = Guid.NewGuid();
        var change = kind == "Bug"
            ? new CreateBacklogItem(itemId, kind, $"New {kind}", ParentId: parentId,
                ExpectedBehavior: "Expected", ActualBehavior: "Actual")
            : new CreateBacklogItem(itemId, kind, $"New {kind}", ParentId: parentId);

        return service.Execute(new BacklogOperation(productId, Guid.NewGuid(), expectedRevision, "local-owner", change));
    }

    private static void ThenCreationMatchesHierarchyOracle(
        ProductBacklogService service, Guid productId, int priorRevision, BacklogReceipt receipt, bool expectedAllowed)
    {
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
