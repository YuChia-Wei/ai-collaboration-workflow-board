using BoardPlanning.Tests.TestSupport;
using ProductBacklog.Applications;
using ProductBacklog.Domains;
using ProductRegistry.Applications;
using Xunit;

namespace BoardPlanning.Tests.ProductBacklog;

public sealed class StoryCreationTests : IDisposable
{
    private readonly TemporaryBoardDatabase _db = new();
    private readonly Guid _product = Guid.NewGuid();
    private readonly ProductBacklogService _service;
    private readonly CreateStoryWithParents _story = new(
        Guid.NewGuid(), " 挑選時段 ", Guid.NewGuid(), " 顯示時段 ", Guid.NewGuid(), " 線上預約 ", "看到可預約時段");

    public StoryCreationTests()
    {
        var registered = _db.CreateRegistryService().Change(
            new ProductChange(_product, Guid.NewGuid(), 0, "線上服務", RegistrationAction.Create));
        Assert.True(registered.Accepted);
        _service = _db.CreateBacklogService();
    }

    public void Dispose() => _db.Dispose();

    private BacklogOperation Operation(int expectedRevision, PlanningChange change) =>
        new(_product, Guid.NewGuid(), expectedRevision, "planner", change);

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void One_revision_creates_missing_parents_and_assigns_only_the_story(bool existingEpic)
    {
        var sprint = Guid.NewGuid();
        Assert.True(_service.Execute(Operation(0,
            new CreateSprint(sprint, "第一期", new DateOnly(2026, 12, 28)))).Accepted);
        if (existingEpic)
        {
            var epic = new CreateBacklogItem(_story.EpicId, "Epic", "既有預約服務");
            Assert.True(_service.Execute(Operation(0, epic)).Accepted);
        }

        var request = _story with { EpicTitle = existingEpic ? null : _story.EpicTitle, SprintId = sprint };
        var operation = Operation(existingEpic ? 1 : 0, request);
        var receipt = _service.Execute(operation);
        Assert.True(receipt.Accepted);
        var expectedRevision = existingEpic ? 2 : 1;
        Assert.Equal(expectedRevision, receipt.Revision);
        var restarted = _db.Reopen().CreateBacklogService();
        Assert.Equal(receipt, restarted.FindReceipt(_product, operation.OperationId));
        Assert.Equal(receipt, restarted.Execute(operation));
        Assert.Throws<BacklogConflict>(() =>
            restarted.Execute(operation with { Change = request with { FeatureTitle = "另一個功能" } }));

        var after = restarted.GetBacklog(_product);
        Assert.Equal(expectedRevision, after.Revision);
        Assert.Equal(1, after.CalendarRevision);
        Assert.Equal(sprint, Assert.Single(after.Sprints).Id);
        Assert.Equal(3, after.Items.Count);
        var epicItem = after.Items.Single(i => i.Id == _story.EpicId);
        var feature = after.Items.Single(i => i.Id == _story.FeatureId);
        var story = after.Items.Single(i => i.Id == _story.ItemId);
        Assert.Equal("Epic", epicItem.Kind);
        Assert.Equal(existingEpic ? "既有預約服務" : "線上預約", epicItem.Title);
        Assert.Null(epicItem.ParentId);
        Assert.Null(epicItem.SprintId);
        Assert.Equal("1", epicItem.SourceVersion);
        Assert.Equal(1, Assert.Single(epicItem.History).Revision);
        Assert.Equal("Feature", feature.Kind);
        Assert.Equal("顯示時段", feature.Title);
        Assert.Equal(_story.EpicId, feature.ParentId);
        Assert.Null(feature.SprintId);
        Assert.Equal("User Story", story.Kind);
        Assert.Equal("挑選時段", story.Title);
        Assert.Equal(_story.Description, story.Description);
        Assert.Equal(_story.FeatureId, story.ParentId);
        Assert.Equal(sprint, story.SprintId?.Value);
        Assert.Equal(feature.UpdatedAt, story.UpdatedAt);
        foreach (var item in new[] { feature, story })
        {
            Assert.Equal(existingEpic ? "2" : "1", item.SourceVersion);
            var initial = Assert.Single(item.History);
            Assert.Equal(expectedRevision, initial.Revision);
            Assert.Equal("planner", initial.Actor);
        }
    }

    [Theory]
    [InlineData("missing", 400)]
    [InlineData("wrong-kind", 400)]
    [InlineData("duplicate", 409)]
    public void An_invalid_epic_cannot_leave_a_feature_behind(string reason, int expectedStatus)
    {
        var existing = reason == "wrong-kind"
            ? new CreateBacklogItem(_story.EpicId, "Bug", "錯誤", ExpectedBehavior: "正常", ActualBehavior: "失敗")
            : new CreateBacklogItem(Guid.NewGuid(), "Epic", "現有需求");
        Assert.True(_service.Execute(Operation(0, existing)).Accepted);
        var command = reason == "duplicate"
            ? _story with { EpicId = existing.ItemId }
            : _story with { EpicTitle = null };
        var operation = Operation(1, command);
        var rejected = _service.Execute(operation);
        Assert.Equal(expectedStatus, rejected.Status);
        Assert.False(rejected.Accepted);
        var restarted = _db.Reopen().CreateBacklogService();
        Assert.Equal(rejected, restarted.Execute(operation));
        var after = restarted.GetBacklog(_product);
        Assert.Equal(1, after.Revision);
        Assert.Equal(existing.ItemId, Assert.Single(after.Items).Id);
    }

    [Theory]
    [InlineData("title", 400)]
    [InlineData("duplicate", 409)]
    [InlineData("sprint", 404)]
    public void An_invalid_final_story_rolls_back_both_new_parents_and_replays_its_rejection(string reason, int expectedStatus)
    {
        var invalid = reason switch
        {
            "title" => _story with { Title = " " },
            "duplicate" => _story with { ItemId = _story.FeatureId },
            "sprint" => _story with { SprintId = Guid.NewGuid() },
            _ => throw new InvalidOperationException()
        };
        var operation = Operation(0, invalid);
        var rejected = _service.Execute(operation);
        Assert.False(rejected.Accepted);
        Assert.Equal(expectedStatus, rejected.Status);
        Assert.Equal(0, rejected.Revision);
        var restarted = _db.Reopen().CreateBacklogService();
        var after = restarted.GetBacklog(_product);
        Assert.Empty(after.Items);
        Assert.Equal(0, after.Revision);
        Assert.Equal(0, after.CalendarRevision);
        Assert.Equal(rejected, restarted.FindReceipt(_product, operation.OperationId));
        Assert.True(restarted.Execute(Operation(0, _story)).Accepted);
        Assert.Equal(rejected, restarted.Execute(operation));
        var corrected = restarted.GetBacklog(_product);
        Assert.Equal(1, corrected.Revision);
        Assert.Equal(3, corrected.Items.Count);
        Assert.All(corrected.Items, item => Assert.Null(item.SprintId));
    }
}
