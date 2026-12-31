using SourceObservation.Applications.Sprints;
using SprintSources.Http;
using Xunit;

namespace SourceObservation.Tests;

public sealed class QuickTaskTests : IDisposable
{
    private readonly DirectoryInfo _folder = Directory.CreateTempSubdirectory("quick-tasks-");
    public void Dispose() => _folder.Delete(true);
    private SprintProfile Profile() => new(_folder.FullName);
    private static readonly TaskFields[] Fields =
    [
        new("dev", "[BE] 開發", "BE", "sam", "current", "api", null, null, null),
        new("test", "[BE] 測試", "BE", "sam", "current", "api", null, null, null)
    ];

    [Theory]
    [InlineData(101, "User Story", "created", "created")]
    [InlineData(102, "Bug", "created", "created")]
    [InlineData(103, "User Story", "existing", "created")]
    public async Task Reopening_a_parent_in_a_different_process_profile_skips_existing_titles(int id, string type, string first, string second)
    {
        var draft = await GivenDefaultTemplateAsync(id);
        var preview = await WhenPreviewingAsync(draft);
        ThenPreviewMatchesCurrentIteration(preview, type);
        var results = await WhenApplyingAsync(preview);
        await ThenOnlyMissingChildrenWereCreatedAsync(id, results, first, second);
        var replay = await WhenPreviewingAsync(draft);
        var skipped = await WhenApplyingAsync(replay);
        await ThenOnlyMissingChildrenWereCreatedAsync(id, skipped, "existing", "existing");
    }

    private async Task<(int Id, TaskFields[] Fields)> GivenDefaultTemplateAsync(int id)
    {
        var profile = Profile();
        var source = profile.OpenAzure();
        var parent = await source.ParentAsync(id, default);
        var current = (await source.IterationsAsync(default)).Single(i => i.Current);
        return (id, TaskTemplates.Expand(profile.Templates().Single(), parent.Item, current.Path));
    }

    private Task<TaskPlan> WhenPreviewingAsync((int Id, TaskFields[] Fields) draft)
    {
        var profile = Profile();
        return profile.Tasks(profile.OpenAzure()).PreviewAsync(draft.Id, draft.Fields);
    }

    private static void ThenPreviewMatchesCurrentIteration(TaskPlan plan, string type)
    {
        Assert.Equal(type, plan.Parent.Type);
        Assert.Equal(new[] { "[BE] 開發", "[BE] 測試" }, plan.Tasks.Select(t => t.Fields.Title));
        Assert.All(plan.Tasks, t =>
        {
            Assert.Equal("BE", t.Fields.Tags);
            Assert.Equal(@"澄河\Sprint 24", t.Fields.Iteration);
            Assert.Equal(@"澄河\預約服務", t.Fields.Area);
            Assert.Equal(plan.Parent.AssignedTo, t.Fields.AssignedTo);
        });
    }

    private Task<TaskResult[]> WhenApplyingAsync(TaskPlan plan)
    {
        var profile = Profile();
        return profile.Tasks(profile.OpenAzure()).ApplyAsync(plan.Parent.Id, plan.Tasks.Select(t => t.Fields).ToArray(), plan.Confirmation, TestContext.Current.CancellationToken);
    }

    private async Task ThenOnlyMissingChildrenWereCreatedAsync(int id, TaskResult[] result, string first, string second)
    {
        Assert.Equal(new[] { first, second }, result.Select(r => r.Status));
        var parent = await Profile().OpenAzure().ParentAsync(id, default);
        Assert.Equal(2, parent.Children.Count(i => i.Tags == "BE"));
        Assert.All(result, r => Assert.Single(parent.Children, i => i.Id == r.Id && i.Title == r.Title));
        if (id == 101) Assert.Contains(parent.Children, i => i.Title == "[FE] 時段選擇器");
    }

    [Fact]
    public async Task Validation_of_the_whole_batch_precedes_any_creation()
    {
        var source = GivenProject();
        source.Invalid = "test";
        var failure = await WhenTheBatchFails(source);
        ThenNoCreationWasSent(source, failure);
    }

    [Fact]
    public async Task Read_only_authority_overrides_an_otherwise_valid_confirmation()
    {
        var source = GivenProject();
        source.CanWrite = false;
        var failure = await WhenTheBatchFails(source);
        ThenNoCreationWasSent(source, failure);
        Assert.Empty(source.Validated);
    }

    [Fact]
    public async Task Read_back_after_a_lost_response_prevents_a_second_creation()
    {
        var source = GivenProject();
        source.LostResponse = "dev";
        var attempt = await WhenSubmittingCurrentPlan(source);
        ThenOnlyFirstIsUncertain(attempt);
        var retry = await WhenSubmittingCurrentPlan(source);
        ThenOnlyTheMissingTaskWasSubmitted(source, retry);
    }

    [Fact]
    public async Task A_rejected_second_creation_preserves_the_first_and_can_be_retried_separately()
    {
        var source = GivenProject();
        source.Reject = "test";
        var partial = await WhenSubmittingCurrentPlan(source);
        ThenOnlyDevelopmentExists(partial, source);
        source.Reject = null;
        var final = await WhenSubmittingCurrentPlan(source);
        ThenOnlyTestingWasRetried(source, final);
    }

    private static void ThenOnlyDevelopmentExists(TaskResult[] results, Project source)
    {
        Assert.Equal(new[] { "created", "rejected" }, results.Select(r => r.Status));
        Assert.Equal("[BE] 開發", Assert.Single(source.Children).Title);
        Assert.Equal(11, results[0].Id);
    }

    private static void ThenOnlyTestingWasRetried(Project source, TaskResult[] results)
    {
        Assert.Equal(new[] { "dev", "test", "test" }, source.Sent);
        Assert.Equal(new[] { "existing", "created" }, results.Select(r => r.Status));
        Assert.Equal(new[] { "[BE] 開發", "[BE] 測試" }, source.Children.Select(c => c.Title));
    }

    [Fact]
    public async Task An_unknown_result_survives_reopen_until_a_human_confirms_absence()
    {
        var source = GivenProject();
        source.LostResponse = "dev";
        source.NotPersisted = true;
        var attempt = await WhenSubmittingCurrentPlan(source);
        ThenOnlyFirstIsUncertain(attempt);
        var failed = await WhenTheBatchFails(source);
        ThenUnconfirmedRetryIsBlocked(source, failed);
        var plan = await Profile().Tasks(source).PreviewAsync(1, Fields, TestContext.Current.CancellationToken);
        await Profile().Tasks(source).ConfirmAbsentAsync(plan, "dev", TestContext.Current.CancellationToken);
        Assert.Single(source.Sent);
        source.LostResponse = "";
        var final = await WhenSubmittingCurrentPlan(source);
        Assert.All(final, row => Assert.Equal("created", row.Status));
    }

    [Fact]
    public async Task Changed_revision_and_changed_fields_both_invalidate_confirmation()
    {
        var source = GivenProject();
        var service = Profile().Tasks(source);
        var plan = await service.PreviewAsync(1, Fields, TestContext.Current.CancellationToken);
        var changed = await Record.ExceptionAsync(() => service.ApplyAsync(1, [Fields[0] with { AssignedTo = "someone" }], plan.Confirmation, TestContext.Current.CancellationToken));
        ThenNoCreationWasSent(source, changed);
        source.Revision++;
        var stale = await Record.ExceptionAsync(() => service.ApplyAsync(1, Fields, plan.Confirmation, TestContext.Current.CancellationToken));
        ThenNoCreationWasSent(source, stale);
    }

    [Fact]
    public async Task The_same_profile_excludes_a_concurrent_writer()
    {
        var source = GivenProject();
        using var held = new TaskAttempts(_folder.FullName).Acquire();
        var failed = await WhenTheBatchFails(source);
        ThenNoCreationWasSent(source, failed);
    }

    [Fact]
    public async Task Custom_templates_expand_per_parent_and_preserve_a_previous_valid_file_when_invalid()
    {
        var profile = Profile();
        profile.SaveTemplates("""[{"id":"qa","name":"重現","parentTypes":["Bug"],"tasks":[{"key":"qa","title":"重現 #{id} {title}","tags":"BUG","remainingWork":1}]}]""");
        var failure = Record.Exception(() => profile.SaveTemplates("[]"));
        Assert.Contains("重現", profile.TemplateText());
        var parent = await profile.OpenAzure().ParentAsync(102, TestContext.Current.CancellationToken);
        var result = TaskTemplates.Expand(Profile().Templates().Single(), parent.Item, "now", "area", "sam");
        ThenNewTemplateRemains(result, failure);
    }

    private static void ThenNewTemplateRemains(TaskFields[] result, Exception? error)
    {
        Assert.IsType<SprintFault>(error);
        Assert.Equal(new TaskFields("qa", "重現 #102 取消預約後仍占用名額", "BUG", "sam", "now", "area", 1, null, null), Assert.Single(result));
    }

    private static Project GivenProject() => new();
    private async Task<TaskResult[]> WhenSubmittingCurrentPlan(Project source)
    {
        var service = Profile().Tasks(source);
        var plan = await service.PreviewAsync(1, Fields, TestContext.Current.CancellationToken);
        return await service.ApplyAsync(1, Fields, plan.Confirmation, TestContext.Current.CancellationToken);
    }

    private ValueTask<Exception?> WhenTheBatchFails(Project source) => Record.ExceptionAsync(() => WhenSubmittingCurrentPlan(source));

    private static void ThenNoCreationWasSent(Project source, Exception? error)
    {
        Assert.IsType<SprintFault>(error);
        Assert.Empty(source.Sent);
        Assert.Empty(source.Children);
    }

    private static void ThenOnlyFirstIsUncertain(TaskResult[] result) =>
        Assert.Equal(new[] { "unknown", "notSent" }, result.Select(r => r.Status));

    private static void ThenUnconfirmedRetryIsBlocked(Project source, Exception? error)
    {
        Assert.True(Assert.IsType<SprintFault>(error).Uncertain);
        Assert.Single(source.Sent);
    }

    private static void ThenOnlyTheMissingTaskWasSubmitted(Project source, TaskResult[] results)
    {
        Assert.Equal(new[] { "existing", "created" }, results.Select(r => r.Status));
        Assert.Equal(new[] { "dev", "test" }, source.Sent);
        Assert.Equal(2, source.Children.Count);
    }

    private sealed class Project : IAzureBoards
    {
        public string Scope => "mock://local";
        public bool CanWrite { get; set; } = true;
        public string? Invalid, LostResponse, Reject;
        public int Revision = 1;
        public bool NotPersisted;
        public readonly List<string> Sent = [], Validated = [];
        public readonly List<AzureItem> Children = [];

        public Task<AzureParent> ParentAsync(int id, CancellationToken token) => Task.FromResult(new AzureParent(
            new(id, Revision, "Bug", "case", "New", "sam", "current", "api"), [.. Children]));
        public Task<Iteration[]> IterationsAsync(CancellationToken token) => throw new NotSupportedException();
        public Task<AzureItem[]> PortfolioAsync(CancellationToken token) => throw new NotSupportedException();
        public Task<AzureParent> InspectAsync(int id, CancellationToken token) => throw new NotSupportedException();
        public Task<AzureItem[]> SprintAsync(string iterationId, CancellationToken token) => throw new NotSupportedException();
        public Task ValidateAsync(int parentId, TaskFields task, CancellationToken token)
        {
            Validated.Add(task.Key);
            if (Invalid == task.Key) throw new SprintFault("invalid");
            return Task.CompletedTask;
        }
        public Task<int> CreateAsync(int parentId, TaskFields task, CancellationToken token)
        {
            Sent.Add(task.Key);
            if (Reject == task.Key) throw new SprintFault("no permission");
            int id = Sent.Count + 10;
            if (!NotPersisted || LostResponse != task.Key)
                Children.Add(new(id, 1, "Task", task.Title, "New", task.AssignedTo, task.Iteration, task.Area, task.Tags, parentId));
            if (LostResponse == task.Key) throw new SprintFault("lost", true);
            return Task.FromResult(id);
        }
    }
}
