using System.Net;
using System.Text;
using System.Text.Json;
using SourceObservation.Applications.Sprints;
using SprintSources.Http;
using Xunit;

namespace SourceObservation.Tests;

public sealed class SprintTransportTests
{
    private const string FakePat = "SYNTHETIC-DO-NOT-LOG";

    [Fact]
    public async Task Default_team_uses_the_project_iteration_route_without_an_empty_path_segment()
    {
        using var transport = GivenResponses("""{"value":[]}""");
        var source = new AzureBoards(Settings with { Team = "" }, FakePat, transport);
        Assert.Empty(await source.IterationsAsync(TestContext.Current.CancellationToken));
        var call = Assert.Single(transport.Calls);
        Assert.Equal("GET", call.Method);
        Assert.Equal(Settings.Collection + "/Board%20A/_apis/work/teamsettings/iterations?api-version=7.0", call.Url);
    }

    [Fact]
    public async Task Before_saving_a_profile_only_the_chosen_project_is_queried_for_teams()
    {
        const string id = "11111111-1111-4111-8111-111111111111";
        using var transport = GivenResponses(
            """{"value":[{"id":"11111111-1111-4111-8111-111111111111","name":"雲端 A","url":"https://untrusted.invalid"}]}""",
            """{"value":[{"id":"22222222-2222-4222-8222-222222222222","name":"開發二組"}]}""");
        var token = TestContext.Current.CancellationToken;
        var draft = Settings with { Project = "", Team = "" };
        var project = Assert.Single(await AzureDirectory.ListAsync(draft, FakePat, null, transport, null, token));
        var team = Assert.Single(await AzureDirectory.ListAsync(draft, FakePat, project.Id, transport, null, token));
        Assert.Equal("雲端 A", project.Name);
        Assert.Equal("開發二組", team.Name);
        Assert.Equal(2, transport.Calls.Count);
        Assert.StartsWith(Settings.Collection + "/_apis/projects?", transport.Calls[0].Url);
        Assert.StartsWith(Settings.Collection + "/_apis/projects/" + id + "/teams?", transport.Calls[1].Url);
        Assert.All(transport.Calls, c =>
        {
            Assert.Equal("GET", c.Method);
            Assert.Equal("Basic " + Convert.ToBase64String(Encoding.UTF8.GetBytes(":" + FakePat)), c.Auth);
            Assert.Contains("api-version=7.0", c.Url);
            Assert.DoesNotContain(FakePat, c.Url);
        });
    }

    [Fact]
    public async Task Discovery_rejects_an_unsafe_destination_and_never_returns_a_partial_repeated_page()
    {
        var token = TestContext.Current.CancellationToken;
        using var transport = GivenResponses(JsonSerializer.Serialize(new { value = Enumerable.Range(0, 100)
            .Select(i => new { id = Guid.NewGuid(), name = $"Project {i}" }) }));
        Task List(AzureSettings s) => AzureDirectory.ListAsync(s, FakePat, null, transport, null, token);
        await Assert.ThrowsAsync<SprintFault>(() => List(Settings with { Collection = "http://example.invalid/tfs" }));
        await Assert.ThrowsAsync<SprintFault>(() => List(Settings with { Mode = "Mock" }));
        Assert.Empty(transport.Calls);
        await Assert.ThrowsAsync<SprintFault>(() => List(Settings));
        Assert.Equal(2, transport.Calls.Count);
        Assert.Contains("$skip=100", transport.Calls[1].Url);
    }
    private static readonly AzureSettings Settings = new("Write", "https://example.invalid:8443/tfs/v2/Collection", "Board A", "Team B");
    private static readonly TaskFields TaskRow = new("dev", "[BE] 開發", "BE", "example\\sam", @"Board A\Sprint 24",
        @"Board A\API", 1.5m, "Development", "<b>example</b>");

    [Fact]
    public async Task One_snapshot_expands_a_bug_template_and_skips_a_closed_task_from_a_different_sprint()
    {
        const string bug = """{"id":1,"rev":8,"fields":{"System.TeamProject":"Board A","System.WorkItemType":"Bug","System.Title":"Example","System.State":"Active","System.AreaPath":"Board A\\API","System.IterationPath":"Board A\\Backlog","System.AssignedTo":{"uniqueName":"example\\sam"}},"relations":[{"rel":"System.LinkTypes.Hierarchy-Forward","url":"https://example.invalid/tfs/v2/Collection/_apis/wit/workItems/77"}]}""";
        const string children = """{"value":[{"id":77,"rev":2,"fields":{"System.TeamProject":"Board A","System.WorkItemType":"Task","System.Title":"  [be] 開發 ","System.State":"Closed","System.AreaPath":"Board A","System.IterationPath":"Board A\\Old"}}]}""";
        using var transport = GivenResponses(bug, children, bug, children,
            """{"fields":{"System.WorkItemType":"Task"}}""", bug, children, """{"id":78}""");
        var temp = Directory.CreateTempSubdirectory("sprint-plan-");
        try
        {
            var profile = new SprintProfile(temp.FullName);
            var service = profile.Tasks(new AzureBoards(Settings, FakePat, transport));
            var template = profile.Templates().Single();
            TaskFields[] Select(AzureItem item) => TaskTemplates.Expand(template, item, @"Board A\Sprint 24");
            var token = TestContext.Current.CancellationToken;
            var plan = await service.PreviewAsync(1, Select, token);
            Assert.Equal(2, transport.Calls.Count);
            var results = await service.ApplyAsync(1, Select, plan.Confirmation, token);
            ThenOnlyTestingWasValidatedAndCreated(results, transport);
        }
        finally { temp.Delete(true); }
    }

    private static void ThenOnlyTestingWasValidatedAndCreated(TaskResult[] results, FakeClient transport)
    {
        Assert.Equal(new[] { "existing", "created" }, results.Select(r => r.Status));
        Assert.Equal(new int?[] { 77, 78 }, results.Select(r => r.Id));
        var changes = transport.Calls.Where(c => c.MediaType == "application/json-patch+json").ToArray();
        Assert.Equal(2, changes.Length);
        Assert.Contains("validateOnly=true", changes[0].Url);
        Assert.DoesNotContain("validateOnly", changes[1].Url);
        Assert.Equal(changes[0].Body, changes[1].Body);
        var fields = JsonSerializer.Deserialize<JsonElement[]>(changes[1].Body)!
            .ToDictionary(p => p.GetProperty("path").GetString()!, p => p.GetProperty("value"));
        Assert.Equal("[BE] 測試", fields["/fields/System.Title"].GetString());
        Assert.Equal("BE", fields["/fields/System.Tags"].GetString());
        Assert.Equal(@"example\sam", fields["/fields/System.AssignedTo"].GetString());
        Assert.Equal(@"Board A\API", fields["/fields/System.AreaPath"].GetString());
        Assert.Equal(@"Board A\Sprint 24", fields["/fields/System.IterationPath"].GetString());
        Assert.EndsWith("/_apis/wit/workItems/1", fields["/relations/-"].GetProperty("url").GetString());
    }

    [Fact]
    public async Task Removing_write_access_between_validation_and_creation_stops_the_old_window()
    {
        using var transport = GivenResponses("""{"fields":{"System.WorkItemType":"Task"}}""");
        bool active = true;
        var source = new AzureBoards(Settings, FakePat, transport, stillConfigured: () => active);
        await source.ValidateAsync(102, TaskRow, TestContext.Current.CancellationToken);
        active = false;
        var failure = await WhenCreateFails(source);
        ThenOnlyValidationWasSent(transport, failure);
    }

    private static void ThenOnlyValidationWasSent(FakeClient transport, SprintFault failure)
    {
        Assert.False(failure.Uncertain);
        Assert.Contains("validateOnly=true", Assert.Single(transport.Calls).Url);
    }

    [Fact]
    public async Task Server_uses_the_collection_path_version_and_PAT_and_validates_the_same_patch_it_creates()
    {
        using var transport = GivenResponses("""{"fields":{"System.WorkItemType":"Task"}}""", """{"id":733}""");
        var id = await WhenValidatingAndCreating(new AzureBoards(Settings, FakePat, transport));
        ThenBothRequestsAreBoundToTheSameParent(transport, id);
    }

    private static async Task<int> WhenValidatingAndCreating(IAzureBoards source)
    {
        await source.ValidateAsync(102, TaskRow, default);
        return await source.CreateAsync(102, TaskRow, default);
    }

    private static void ThenBothRequestsAreBoundToTheSameParent(FakeClient transport, int id)
    {
        Assert.Equal(733, id);
        Assert.Equal(2, transport.Calls.Count);
        Assert.Equal("https://example.invalid:8443/tfs/v2/Collection/Board%20A/_apis/wit/workitems/$Task?validateOnly=true&api-version=7.0",
            transport.Calls[0].Url);
        Assert.Equal("https://example.invalid:8443/tfs/v2/Collection/Board%20A/_apis/wit/workitems/$Task?api-version=7.0",
            transport.Calls[1].Url);
        Assert.Equal(transport.Calls[0].Body, transport.Calls[1].Body);
        Assert.All(transport.Calls, call =>
        {
            Assert.Equal("POST", call.Method);
            Assert.Equal("application/json-patch+json", call.MediaType);
            Assert.Equal("Basic " + Convert.ToBase64String(Encoding.UTF8.GetBytes(":" + FakePat)), call.Auth);
            Assert.DoesNotContain(FakePat, call.Body);
        });
        var patch = JsonSerializer.Deserialize<JsonElement[]>(transport.Calls[1].Body)!;
        Assert.All(patch, p => Assert.Equal("add", p.GetProperty("op").GetString()));
        var values = patch.ToDictionary(p => p.GetProperty("path").GetString()!, p => p.GetProperty("value"));
        Assert.Equal(9, values.Count);
        Assert.Equal("[BE] 開發", values["/fields/System.Title"].GetString());
        Assert.Equal("BE", values["/fields/System.Tags"].GetString());
        Assert.Equal("example\\sam", values["/fields/System.AssignedTo"].GetString());
        Assert.Equal(@"Board A\Sprint 24", values["/fields/System.IterationPath"].GetString());
        Assert.Equal(@"Board A\API", values["/fields/System.AreaPath"].GetString());
        Assert.Equal("Development", values["/fields/Microsoft.VSTS.Common.Activity"].GetString());
        Assert.Equal(1.5m, values["/fields/Microsoft.VSTS.Scheduling.RemainingWork"].GetDecimal());
        Assert.Equal("&lt;b&gt;example&lt;/b&gt;", values["/fields/System.Description"].GetString());
        Assert.Equal("System.LinkTypes.Hierarchy-Reverse", values["/relations/-"].GetProperty("rel").GetString());
        Assert.Equal("https://example.invalid:8443/tfs/v2/Collection/_apis/wit/workItems/102",
            values["/relations/-"].GetProperty("url").GetString());
    }

    [Fact]
    public async Task A_shallow_team_list_uses_the_verified_current_id_to_resolve_the_nested_iteration_path()
    {
        using var transport = GivenResponses(
            """{"values":[{"id":"11111111-1111-1111-1111-111111111111","name":"Sprint 1","attributes":{"startDate":null,"finishDate":null}},{"id":"22222222-2222-2222-2222-222222222222","name":"Sprint 2"}]}""",
            """{"values":[{"id":"22222222-2222-2222-2222-222222222222","name":"Sprint 2","url":"https://untrusted.invalid"}]}""",
            """{"id":"22222222-2222-2222-2222-222222222222","path":"Board A\\Release 1\\Sprint 2"}""");
        var iterations = await WhenReadingIterations(transport);
        ThenOnlyTheCurrentPathIsResolved(transport, iterations);
    }

    private static Task<Iteration[]> WhenReadingIterations(FakeClient transport) =>
        new AzureBoards(Settings, FakePat, transport).IterationsAsync(TestContext.Current.CancellationToken);

    private static void ThenOnlyTheCurrentPathIsResolved(FakeClient transport, Iteration[] iterations)
    {
        Assert.Equal(2, iterations.Length);
        Assert.Equal(@"Board A\Release 1\Sprint 2", Assert.Single(iterations, i => i.Current).Path);
        Assert.Equal(3, transport.Calls.Count);
        Assert.All(transport.Calls, c => Assert.StartsWith(Settings.Collection, c.Url));
        Assert.EndsWith("/iterations?$timeframe=current&api-version=7.0", transport.Calls[1].Url);
        Assert.EndsWith("/iterations/22222222-2222-2222-2222-222222222222?api-version=7.0", transport.Calls[2].Url);
    }

    [Fact]
    public async Task A_shallow_iteration_must_not_borrow_the_path_of_a_different_id()
    {
        using var transport = GivenResponses(
            """{"value":[{"id":"22222222-2222-2222-2222-222222222222","name":"Sprint 2","attributes":{"timeFrame":"current"}}]}""",
            """{"id":"11111111-1111-1111-1111-111111111111","path":"Board A\\Release 1\\Sprint 1"}""");
        var error = await Record.ExceptionAsync(() => WhenReadingIterations(transport));
        ThenConfigurationIsRejected(error);
        Assert.Equal(2, transport.Calls.Count);
    }

    private static object Linked(int id, string kind, int? parent, string path = "Board A") => new
    {
        id, rev = 3, fields = new Dictionary<string, object?>
        {
            ["System.Title"] = kind + " " + id, ["System.WorkItemType"] = kind, ["System.TeamProject"] = "Board A",
            ["System.State"] = "Active", ["System.AreaPath"] = @"Board A\Area " + id,
            ["System.IterationPath"] = path, ["System.Parent"] = parent,
            ["System.AssignedTo"] = new { uniqueName = "dev@example.test", displayName = "陳小明" }
        }
    };

    private static string Current(string path) => JsonSerializer.Serialize(new
    {
        value = new[] { new { id = "11111111-1111-1111-1111-111111111111", name = "Sprint 24", path, attributes = new { timeFrame = "current" } } }
    });

    [Fact]
    public async Task Project_sprint_reads_all_areas_and_follows_visible_ancestors_in_batches()
    {
        const string path = @"Board A\Release's\Sprint 24";
        using var transport = GivenResponses(Current(path), """{"workItems":[{"id":17},{"id":18}]}""",
            JsonSerializer.Serialize(new { value = new[] { Linked(17, "User Story", 9, path), Linked(18, "Task", 17, path) } }),
            JsonSerializer.Serialize(new { value = new[] { Linked(9, "Feature", 5) } }),
            JsonSerializer.Serialize(new { value = new[] { Linked(5, "Epic", null) } }));
        var rows = await WhenReadingSprint(new AzureBoards(Settings with { Mode = "ReadOnly", Team = "" }, FakePat, transport));
        Assert.Equal([17, 18, 9, 5], rows.Select(i => i.Id));
        Assert.Equal("陳小明", rows[0].AssignedName);
        var request = transport.Calls[1];
        Assert.Equal("POST", request.Method);
        Assert.EndsWith("/Board%20A/_apis/wit/wiql?$top=10001&api-version=7.0", request.Url);
        var query = JsonSerializer.Deserialize<JsonElement>(request.Body).GetProperty("query").GetString();
        Assert.Contains("[System.TeamProject] = @project", query);
        Assert.Contains(path, query);
        Assert.Equal("Omit", JsonSerializer.Deserialize<JsonElement>(transport.Calls[3].Body).GetProperty("errorPolicy").GetString());
    }

    [Theory]
    [InlineData(@"Other\Sprint 24")]
    [InlineData("Board A\\a\" OR 1=1")]
    [InlineData("Board A\\a\nb")]
    public async Task A_foreign_or_unsafe_iteration_is_not_put_into_a_query(string path)
    {
        using var transport = GivenResponses(Current(path));
        var source = new AzureBoards(Settings with { Team = "" }, FakePat, transport);
        await Assert.ThrowsAsync<SprintFault>(() => WhenReadingSprint(source));
        Assert.Single(transport.Calls);
    }

    [Fact]
    public async Task Visible_stories_survive_an_inaccessible_or_cross_project_ancestor()
    {
        const string path = @"Board A\Sprint 24";
        using var transport = GivenResponses(Current(path), """{"workItems":[{"id":17},{"id":18}]}""",
            JsonSerializer.Serialize(new { value = new[] { Linked(17, "User Story", 9, path), Linked(18, "Bug", 8, path) } }),
            JsonSerializer.Serialize(new { value = new[] { Linked(8, "Epic", null) } }).Replace("Board A", "Other"));
        var rows = await WhenReadingSprint(new AzureBoards(Settings with { Team = "" }, FakePat, transport));
        Assert.Equal([17, 18], rows.Select(i => i.Id));
        Assert.Equal(4, transport.Calls.Count);
    }

    [Fact]
    public async Task A_portfolio_and_number_lookup_are_read_only_even_when_task_creation_is_enabled()
    {
        var epic = Linked(1, "Epic", null);
        using var transport = GivenResponses("""{"workItems":[{"id":1},{"id":2}]}""",
            JsonSerializer.Serialize(new { value = new[] { epic, Linked(2, "Feature", 1) } }),
            JsonSerializer.Serialize(epic), JsonSerializer.Serialize(epic));
        var source = new AzureBoards(Settings, FakePat, transport);
        var token = TestContext.Current.CancellationToken;
        Assert.Equal(["Epic", "Feature"], (await source.PortfolioAsync(token)).Select(i => i.Type));
        var query = JsonSerializer.Deserialize<JsonElement>(transport.Calls[0].Body).GetProperty("query").GetString();
        Assert.Contains("IN ('Epic', 'Feature')", query);
        Assert.DoesNotContain("IterationPath", query);
        Assert.Equal("Epic", (await source.InspectAsync(1, token)).Item.Type);
        await Assert.ThrowsAsync<SprintFault>(() => source.ParentAsync(1, token));
        Assert.Equal(4, transport.Calls.Count);
    }

    [Fact]
    public async Task Calendar_discovery_resolves_the_selected_project_and_ignores_returned_links()
    {
        using var transport = GivenResponses(
            """{"id":"11111111-1111-1111-1111-111111111111","name":"Board A","url":"https://elsewhere.invalid"}""",
            """{"value":[{"id":"22222222-2222-2222-2222-222222222222","name":"Calendar"}]}""");
        var calendars = await AzureDirectory.ListAsync(Settings, FakePat, null, transport, null, TestContext.Current.CancellationToken, () => true);
        Assert.Equal("Calendar", Assert.Single(calendars).Name);
        Assert.All(transport.Calls, r => Assert.StartsWith(Settings.Collection + "/_apis/projects/", r.Url));
        Assert.EndsWith("/projects/Board%20A?api-version=7.0", transport.Calls[0].Url);
        Assert.Contains("/11111111-1111-1111-1111-111111111111/teams?", transport.Calls[1].Url);
    }

    [Fact]
    public async Task Team_iteration_lookup_batches_at_200_and_keeps_parent_relationships()
    {
        using var transport = GivenIterationWith201Rows();
        var result = await WhenReadingSprint(new AzureBoards(Settings with { Version = "6.0" }, FakePat, transport));
        ThenTheTeamAndLinksMatch(transport, result);
    }

    private static object Item(int id) => new
    {
        id, rev = 3, fields = new Dictionary<string, object>
        {
            ["System.Title"] = "Sensitive title " + id, ["System.WorkItemType"] = id == 1 ? "Bug" : "Task",
            ["System.TeamProject"] = "Board A", ["System.State"] = "Active",
            ["System.AssignedTo"] = new { uniqueName = "sam@example.test" },
            ["System.AreaPath"] = "Board A", ["System.IterationPath"] = @"Board A\Sprint 24"
        }
    };

    private static FakeClient GivenIterationWith201Rows() => GivenResponses(
        """{"value":[{"id":"11111111-1111-1111-1111-111111111111","name":"Sprint 24","path":"Board A\\Sprint 24","attributes":{"timeFrame":"current"}}]}""",
        JsonSerializer.Serialize(new { workItemRelations = Enumerable.Range(2, 200).Select(n =>
            new { source = new { id = 1 }, target = new { id = n }, rel = "System.LinkTypes.Hierarchy-Forward" }) }),
        JsonSerializer.Serialize(new { value = Enumerable.Range(1, 200).Select(Item) }),
        JsonSerializer.Serialize(new { value = new[] { Item(201) } }));

    private static async Task<AzureItem[]> WhenReadingSprint(IAzureBoards source)
    {
        var current = (await source.IterationsAsync(default)).Single(i => i.Current);
        return await source.SprintAsync(current.Id, default);
    }

    private static void ThenTheTeamAndLinksMatch(FakeClient transport, AzureItem[] items)
    {
        Assert.Equal(201, items.Length);
        Assert.Equal("sam@example.test", items[0].AssignedTo);
        Assert.Equal(1, items[^1].Parent);
        Assert.EndsWith("/Board%20A/Team%20B/_apis/work/teamsettings/iterations?api-version=6.0", transport.Calls[0].Url);
        Assert.EndsWith("/iterations/11111111-1111-1111-1111-111111111111/workitems?api-version=6.0", transport.Calls[1].Url);
        Assert.Equal(new[] { 200, 1 }, transport.Calls.Skip(2)
            .Select(r => JsonSerializer.Deserialize<JsonElement>(r.Body).GetProperty("ids").GetArrayLength()));
    }

    [Fact]
    public async Task A_child_link_is_never_a_request_destination_and_an_incomplete_batch_blocks_preview()
    {
        using var transport = GivenResponses(
            """{"id":1,"rev":3,"fields":{"System.Title":"One","System.WorkItemType":"Bug","System.State":"Active","System.AreaPath":"Board A","System.IterationPath":"Board A","System.TeamProject":"Board A"},"relations":[{"rel":"System.LinkTypes.Hierarchy-Forward","url":"https://untrusted.invalid/12"}]}""",
            """{"value":[]}""");
        var error = await WhenReadingParent(new AzureBoards(Settings, FakePat, transport));
        ThenReadFailsWithoutFollowingLinks(transport, error);
    }

    private static ValueTask<Exception?> WhenReadingParent(IAzureBoards source) => Record.ExceptionAsync(() => source.ParentAsync(1, default));

    private static void ThenReadFailsWithoutFollowingLinks(FakeClient transport, Exception? error)
    {
        Assert.IsType<SprintFault>(error);
        Assert.Equal(2, transport.Calls.Count);
        Assert.All(transport.Calls, r => Assert.StartsWith(Settings.Collection, r.Url));
    }

    [Theory]
    [InlineData(401, false)]
    [InlineData(403, false)]
    [InlineData(302, false)]
    [InlineData(503, true)]
    [InlineData(200, true)]
    public async Task Failure_and_diagnostics_disclose_neither_the_request_nor_the_source_response(int status, bool uncertain)
    {
        using var transport = GivenResponses("sensitive.response " + FakePat);
        transport.Status = (HttpStatusCode)status;
        var temp = Directory.CreateTempSubdirectory("sprint-log-");
        try
        {
            var log = new SprintProfile(temp.FullName).Log;
            var first = await WhenCreateFails(new AzureBoards(Settings, FakePat, transport, log));
            Assert.False(File.Exists(log.FilePath));
            log.Enabled = true;
            var error = await WhenCreateFails(new AzureBoards(Settings, FakePat, transport, log));
            ThenFailureIsSafe(first, error, File.ReadAllText(log.FilePath), status, uncertain);
        }
        finally { temp.Delete(true); }
    }

    private static Task<SprintFault> WhenCreateFails(IAzureBoards source) =>
        Assert.ThrowsAsync<SprintFault>(() => source.CreateAsync(102, TaskRow, default));

    [Fact]
    public async Task Diagnostic_rotation_limits_the_two_files_and_reports_an_invalid_created_id()
    {
        using var transport = GivenResponses("""{"unexpected":true}""");
        var folder = Directory.CreateTempSubdirectory("sprint-diagnostics-");
        try
        {
            var log = new SprintProfile(folder.FullName).Log;
            log.Enabled = true;
            File.WriteAllText(log.FilePath, new string('x', 256 * 1024));
            File.WriteAllText(log.FilePath + ".1", "older");
            var failure = await WhenCreateFails(new AzureBoards(Settings, FakePat, transport, log));
            ThenOnlyTheLatestDiagnosticIsActive(log, failure);
        }
        finally { folder.Delete(true); }
    }

    private static void ThenOnlyTheLatestDiagnosticIsActive(SprintLog log, SprintFault failure)
    {
        Assert.True(failure.Uncertain);
        Assert.Equal(256 * 1024, new FileInfo(log.FilePath + ".1").Length);
        Assert.False(File.Exists(log.FilePath + ".2"));
        var active = File.ReadAllText(log.FilePath);
        Assert.Contains("MissingTaskId", active);
        Assert.DoesNotContain(FakePat, active);
        Assert.DoesNotContain("unexpected", active);
    }

    private static void ThenFailureIsSafe(SprintFault first, SprintFault second, string log, int status, bool uncertain)
    {
        Assert.Equal(first.Message, second.Message);
        Assert.Equal(uncertain, second.Uncertain);
        Assert.Contains("AzureCreate", log);
        Assert.Contains("\"http\":" + status, log);
        foreach (var secret in new[] { FakePat, "sensitive.response", "example.invalid", "sam", "Board A", "開發", "SYNTHETIC" })
            Assert.DoesNotContain(secret, log + second.Message);
    }

    [Theory]
    [InlineData("http://example.invalid/tfs/collection")]
    [InlineData("https://token@example.invalid/tfs/collection")]
    [InlineData("https://example.invalid/tfs/collection?pat=private")]
    public void Invalid_collection_is_refused_before_creating_any_request(string collection)
    {
        var settings = Settings with { Collection = collection };
        var error = WhenResolvingCollection(settings);
        ThenConfigurationIsRejected(error);
    }

    private static Exception? WhenResolvingCollection(AzureSettings settings) => Record.Exception(() => settings.Root());
    private static void ThenConfigurationIsRejected(Exception? error) => Assert.IsType<SprintFault>(error);

    [Fact]
    public async Task GitHub_joins_by_node_id_across_project_pages_and_excludes_pull_requests()
    {
        using var transport = GivenGitHubPages();
        var board = await WhenReadingProject(transport);
        ThenOnlyMatchingIssuesHaveProjectState(transport, board);
    }

    private static FakeClient GivenGitHubPages() => GivenResponses(
        """[{"number":11,"node_id":"A","title":"One","state":"open","assignees":[{"login":"demo"}]},{"number":12,"node_id":"B","title":"Two","state":"closed","assignees":[]},{"number":13,"pull_request":{}}]""",
        """{"data":{"owner":{"projectV2":{"title":"Test","items":{"pageInfo":{"hasNextPage":true,"endCursor":"p2"},"nodes":[{"content":{"id":"otherrepo"},"status":{"name":"Closed"}}]}}}}}""",
        """{"data":{"owner":{"projectV2":{"title":"Test","items":{"pageInfo":{"hasNextPage":false},"nodes":[{"content":{"id":"A"},"status":{"name":"Working"},"sprint":{"title":"Sprint 24"}}]}}}}}""");

    private static Task<GitHubBoard> WhenReadingProject(FakeClient transport) =>
        new GitHubBoards(new("ReadOnly", "example/demo", "https://github.com/orgs/example/projects/8"), FakePat, transport)
            .ReadAsync(default);

    private static void ThenOnlyMatchingIssuesHaveProjectState(FakeClient transport, GitHubBoard board)
    {
        Assert.False(board.Partial);
        Assert.Equal(2, board.Issues.Length);
        var first = Assert.Single(board.Issues, i => i.InProject);
        Assert.Equal(11, first.Number);
        Assert.Equal("open", first.State);
        Assert.Equal("Working", first.ProjectStatus);
        Assert.Equal("Sprint 24", first.Iteration);
        Assert.Equal("demo", first.Assignees);
        Assert.All(transport.Calls, r => Assert.Equal("Bearer " + FakePat, r.Auth));
        Assert.StartsWith("https://api.github.com/repos/example/demo/issues?", transport.Calls[0].Url);
        Assert.Contains("organization(login:", transport.Calls[1].Body);
        Assert.Contains("\"after\":\"p2\"", transport.Calls[2].Body);
        Assert.DoesNotContain("mutation", transport.Calls[2].Body);
    }

    [Fact]
    public async Task Opening_a_bug_reads_safe_text_and_pages_only_the_selected_items_discussion()
    {
        var token = TestContext.Current.CancellationToken;
        using var transport = GivenResponses(
            """{"id":17,"rev":4,"fields":{"System.TeamProject":"Board A","System.WorkItemType":"Bug","System.Title":"取消預約","System.State":"Active","System.AreaPath":"Board A","System.IterationPath":"Board A","System.Description":"<p>取消 &amp; 重試</p><div>空位 &lt; 1</div><img src='https://invalid.example/image'>","Microsoft.VSTS.TCM.ReproSteps":"A<br>B"}}""",
            """{"comments":[{"workItemId":17,"text":"<div>請確認</div>","createdBy":{"displayName":"阿明"},"createdDate":"2026-10-01T01:15:00Z"},{"workItemId":17,"isDeleted":true,"text":"隱藏"}],"continuationToken":"x&y#z","nextPage":"https://invalid.example/unsafe"}""",
            """{"comments":[{"workItemId":18,"text":"禁止越界"}]}""");
        var source = new AzureBoards(Settings with { Mode = "ReadOnly" }, FakePat, transport);
        var card = await source.CardAsync(17, token);
        Assert.Equal("取消 & 重試\n空位 < 1", card.Description);
        Assert.Equal("A\nB", card.ReproSteps);
        var page = await source.CommentsAsync(17, null, token);
        Assert.Equal("阿明", Assert.Single(page.Comments).Author);
        Assert.Equal("請確認", page.Comments[0].Text);
        await Assert.ThrowsAsync<SprintFault>(() => source.CommentsAsync(17, page.Next, token));
        Assert.Equal(3, transport.Calls.Count);
        Assert.All(transport.Calls, c => Assert.Equal("GET", c.Method));
        Assert.Contains("Board%20A/_apis/wit/workitems/17/comments?", transport.Calls[2].Url);
        Assert.Contains("continuationToken=x%26y%23z", transport.Calls[2].Url);
        Assert.Contains("api-version=7.0-preview.3", transport.Calls[2].Url);
    }

    [Fact]
    public async Task A_move_checks_the_card_revision_and_validates_the_same_patch_before_writing()
    {
        var token = TestContext.Current.CancellationToken;
        var card = JsonSerializer.Serialize(Item(1));
        using var transport = GivenResponses(card, card, """{"id":1,"rev":4}""", """{"id":1,"rev":4}""");
        var source = new AzureBoards(Settings, FakePat, transport);
        var before = (await source.CardAsync(1, token)).Parent.Item;
        await source.MoveAsync(before, new SetState("Closed"), token);
        Assert.Equal(4, transport.Calls.Count);
        var validate = transport.Calls[2];
        var write = transport.Calls[3];
        Assert.Equal("PATCH", validate.Method);
        Assert.Equal("PATCH", write.Method);
        Assert.EndsWith("workitems/1?validateOnly=true&api-version=7.0", validate.Url);
        Assert.EndsWith("workitems/1?api-version=7.0", write.Url);
        Assert.Equal("application/json-patch+json", write.MediaType);
        Assert.Equal(validate.Body, write.Body);
        var patch = JsonSerializer.Deserialize<JsonElement>(write.Body);
        Assert.Equal("test", patch[0].GetProperty("op").GetString());
        Assert.Equal("/rev", patch[0].GetProperty("path").GetString());
        Assert.Equal(3, patch[0].GetProperty("value").GetInt32());
        Assert.Equal("/fields/System.State", patch[1].GetProperty("path").GetString());
        Assert.Equal("Closed", patch[1].GetProperty("value").GetString());
    }

    [Fact]
    public async Task A_read_only_move_or_a_stale_revision_sends_no_patch()
    {
        var token = TestContext.Current.CancellationToken;
        using var transport = GivenResponses(JsonSerializer.Serialize(Item(1)));
        var viewer = new AzureBoards(Settings with { Mode = "ReadOnly" }, FakePat, transport);
        var writer = new AzureBoards(Settings, FakePat, transport);
        var item = (await viewer.CardAsync(1, token)).Parent.Item;
        await Assert.ThrowsAsync<SprintFault>(() => viewer.MoveAsync(item, new SetState("Closed"), token));
        Assert.Single(transport.Calls);
        await Assert.ThrowsAsync<SprintFault>(() => writer.MoveAsync(item with { Revision = 2 }, new SetState("Closed"), token));
        Assert.All(transport.Calls, call => Assert.Equal("GET", call.Method));
    }

    [Fact]
    public async Task Mock_moves_persist_state_order_parent_and_iteration_without_moving_the_children()
    {
        var folder = Directory.CreateTempSubdirectory("mock-moves-");
        try
        {
            var token = TestContext.Current.CancellationToken;
            var source = new SprintProfile(folder.FullName).OpenAzure();
            async Task<AzureItem> Read(int id) => (await source.CardAsync(id, token)).Parent.Item;
            var iterations = await source.IterationsAsync(token);
            var bug = await Read(102);
            await source.MoveAsync(bug, new SetState("Resolved"), token);
            await Assert.ThrowsAsync<SprintFault>(() => source.MoveAsync(bug, new SetState("Closed"), token));
            Assert.Equal("Resolved", (await Read(102)).State);
            await source.MoveAsync(await Read(103), new SetOrder(iterations[0], await Read(102), false), token);
            int[] ids = (await source.SprintAsync(iterations[0].Id, token)).Select(i => i.Id).ToArray();
            Assert.True(Array.IndexOf(ids, 103) < Array.IndexOf(ids, 102));
            var child = await Read(202);
            await Assert.ThrowsAsync<SprintFault>(() => source.MoveAsync(child, new SetParent(bug), token));
            await source.MoveAsync(await Read(202), new SetParent(await Read(102)), token);
            await source.MoveAsync(await Read(102), new SetIteration(iterations[1]), token);
            var fresh = new SprintProfile(folder.FullName).OpenAzure();
            var task = (await fresh.CardAsync(202, token)).Parent.Item;
            Assert.Equal(102, task.Parent);
            Assert.Equal(iterations[0].Path, task.Iteration);
            Assert.Equal(iterations[1].Path, (await fresh.CardAsync(102, token)).Parent.Item.Iteration);
        }
        finally { folder.Delete(true); }
    }

    [Fact]
    public async Task Changing_parent_keeps_unrelated_links_and_uses_only_the_configured_collection()
    {
        var token = TestContext.Current.CancellationToken;
        var work = JsonSerializer.SerializeToNode(Linked(5, "Task", 2))!;
        work["relations"] = JsonSerializer.SerializeToNode(new[] {
            new { rel = "AttachedFile", url = "https://other.invalid/file" },
            new { rel = "System.LinkTypes.Hierarchy-Reverse", url = "https://other.invalid/_apis/wit/workItems/2" } });
        var target = JsonSerializer.Serialize(Linked(3, "Bug", null));
        using var transport = GivenResponses(work.ToJsonString(), target, work.ToJsonString(), target, """{"id":5}""", """{"id":5}""");
        var source = new AzureBoards(Settings, FakePat, transport);
        var before = (await source.InspectAsync(5, token)).Item;
        var parent = (await source.InspectAsync(3, token)).Item;
        await source.MoveAsync(before, new SetParent(parent), token);
        var patch = JsonSerializer.Deserialize<JsonElement>(transport.Calls[^1].Body);
        Assert.Equal("/relations/1", patch[1].GetProperty("path").GetString());
        Assert.Equal("remove", patch[1].GetProperty("op").GetString());
        Assert.Equal("https://example.invalid:8443/tfs/v2/Collection/_apis/wit/workItems/3",
            patch[2].GetProperty("value").GetProperty("url").GetString());
        Assert.All(transport.Calls, c => Assert.DoesNotContain("other.invalid", c.Url));
    }

    [Fact]
    public async Task Sorting_uses_the_sprint_rank_not_batch_order_and_sends_an_iteration_patch()
    {
        var token = TestContext.Current.CancellationToken;
        const string path = @"Board A\Sprint 24";
        var batch = JsonSerializer.Serialize(new { value = new[] { Item(2), Item(3), Item(4) } });
        using var transport = GivenResponses(JsonSerializer.Serialize(Item(2)), JsonSerializer.Serialize(Item(4)), Current(path),
            """{"workItems":[{"id":3},{"id":4},{"id":2}]}""", batch, """{"value":[{"id":2,"order":8}]}""");
        var source = new AzureBoards(Settings, FakePat, transport);
        var before = (await source.InspectAsync(2, token)).Item;
        var neighbor = (await source.InspectAsync(4, token)).Item;
        var sprint = new Iteration("11111111-1111-1111-1111-111111111111", "Sprint 24", path, true);
        await source.MoveAsync(before, new SetOrder(sprint, neighbor, false), token);
        var request = transport.Calls[^1];
        Assert.Equal("PATCH", request.Method);
        Assert.Equal("application/json", request.MediaType);
        Assert.EndsWith("/Team%20B/_apis/work/iterations/" + sprint.Id + "/workitemsorder?api-version=7.0", request.Url);
        var body = JsonSerializer.Deserialize<JsonElement>(request.Body);
        Assert.Equal(3, body.GetProperty("previousId").GetInt32());
        Assert.Equal(4, body.GetProperty("nextId").GetInt32());
        Assert.Equal(2, body.GetProperty("ids")[0].GetInt32());
    }

    [Fact]
    public async Task An_unranked_custom_process_remains_readable_but_cannot_be_reordered()
    {
        var token = TestContext.Current.CancellationToken;
        const string path = @"Board A\Sprint 24";
        var batch = JsonSerializer.Serialize(new { value = new[] { Item(2), Item(4) } });
        const string ids = """{"workItems":[{"id":4},{"id":2}]}""";
        var handler = new FakeHandler([Current(path), "{}", "{}", ids, batch, Current(path), "{}", "{}", ids, batch,
            """{"value":[{"id":2}]}"""]) { NoRankFields = true };
        using var transport = new FakeClient(handler);
        var source = new AzureBoards(Settings with { Team = "" }, FakePat, transport);
        var sprint = Assert.Single(await source.IterationsAsync(token));
        var rows = await source.SprintAsync(sprint.Id, token);
        Assert.Equal(new[] { 4, 2 }, rows.Select(item => item.Id));
        var error = await Assert.ThrowsAsync<SprintFault>(() => source.MoveAsync(rows[1], new SetOrder(sprint, rows[0], false), token));
        Assert.Contains("排序欄位", error.Message);
        Assert.DoesNotContain(transport.Calls, call => call.Method == "PATCH");
    }

    [Fact]
    public async Task The_sprint_must_still_exist_and_a_failed_validation_never_commits_a_move()
    {
        var token = TestContext.Current.CancellationToken;
        var original = JsonSerializer.Serialize(Item(1));
        var target = new Iteration("11111111-1111-1111-1111-111111111111", "Sprint 24", @"Board A\Next", true);
        using var transport = GivenResponses(original, original, Current("Board A"), original, Current(target.Path), """{"id":99}""");
        var source = new AzureBoards(Settings, FakePat, transport);
        var before = (await source.InspectAsync(1, token)).Item;
        await Assert.ThrowsAsync<SprintFault>(() => source.MoveAsync(before, new SetIteration(target), token));
        await Assert.ThrowsAsync<SprintFault>(() => source.MoveAsync(before, new SetIteration(target), token));
        var request = Assert.Single(transport.Calls, c => c.Method == "PATCH");
        Assert.Contains("validateOnly=true", request.Url);
        Assert.Contains("/fields/System.IterationPath", request.Body);
    }

    private static FakeClient GivenResponses(params string[] json) => new(new FakeHandler(json));

    private sealed record Call(string Method, string Url, string Auth, string MediaType, string Body);
    private sealed class FakeClient(FakeHandler handler) : HttpClient(handler)
    {
        public List<Call> Calls => handler.Calls;
        public HttpStatusCode Status { set => handler.Status = value; }
    }
    private sealed class FakeHandler(string[] json) : HttpMessageHandler
    {
        internal HttpStatusCode Status = HttpStatusCode.OK;
        internal bool NoRankFields { get; init; }
        internal List<Call> Calls { get; } = [];
        protected override async Task<HttpResponseMessage> SendAsync(HttpRequestMessage request, CancellationToken token)
        {
            var content = request.Content == null ? "" : await request.Content.ReadAsStringAsync(token);
            Calls.Add(new Call(request.Method.Method, request.RequestUri!.AbsoluteUri, request.Headers.Authorization!.ToString(),
                request.Content?.Headers.ContentType?.MediaType ?? "", content));
            var status = NoRankFields && content.Contains("ORDER BY", StringComparison.Ordinal) ? HttpStatusCode.BadRequest : Status;
            return new HttpResponseMessage(status) { Content = new StringContent(json[Math.Min(Calls.Count, json.Length) - 1]) };
        }
    }
}
