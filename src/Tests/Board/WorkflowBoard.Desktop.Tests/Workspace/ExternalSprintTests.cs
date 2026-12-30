using Avalonia.Controls;
using Avalonia.Headless;
using Avalonia.VisualTree;
using SprintSources.Http;
using Xunit;

namespace WorkflowBoard.Desktop.Tests;

public sealed partial class DesktopJourneyTests
{
    private static async Task ExerciseExternalSprintsAsync()
    {
        var directory = Directory.CreateTempSubdirectory("sprint-window-");
        try
        {
            using var workspace = DesktopWorkspace.Open(directory.FullName);
            var window = new MainWindow(workspace);
            window.Show();
            await Until(() => Find<Button>(window, "NewProduct")?.IsEffectivelyEnabled == true);
            var sprint = await GivenOfflineSprintAsync(window);
            await ExerciseWorkItemFiltersAsync(sprint);
            await WhenPreviewingAsync(sprint);
            await ThenDesktopAndCliShareTheCreatedTasksAsync(sprint, workspace.SprintFolder);
            await WhenOpeningGitHubAsync(sprint);
            ThenGitHubShowsDistinctStates(sprint);
            sprint.Close();
            await Until(() => !sprint.IsVisible);
            await ExerciseKeyboardPagingAsync(Path.Combine(directory.FullName, "paging"));
            await ExerciseAzurePickerAsync(Path.Combine(directory.FullName, "picker"));
            var configured = workspace.SprintWindowProfile();
            configured.Save(new AzureSettings("ReadOnly", "https://example.invalid/tfs/collection", "P"), "fake-only");
            var reopened = workspace.SprintWindowProfile();
            Assert.True(reopened.HasSession(false));
            Assert.False(reopened.OpenAzure().CanWrite);
            Assert.Throws<SourceObservation.Applications.Sprints.SprintFault>(() => new SprintProfile(workspace.SprintFolder).OpenAzure());
            reopened.ClearSession(false);
            Assert.False(configured.HasSession(false));
            Assert.Empty(await workspace.ListProductsAsync());
            window.Close();
        }
        finally
        {
            using var db = new Microsoft.Data.Sqlite.SqliteConnection("Data Source=" + Path.Combine(directory.FullName, "workflow-board.sqlite"));
            Microsoft.Data.Sqlite.SqliteConnection.ClearPool(db);
            directory.Delete(true);
        }
    }

    private static async Task ExerciseWorkItemFiltersAsync(Window sprint)
    {
        var area = Widget<ComboBox>(sprint, "RemoteArea");
        var who = Widget<ComboBox>(sprint, "RemoteAssignee");
        var kind = Widget<ComboBox>(sprint, "RemoteType");
        Assert.True(area.IsEditable && who.IsEditable);
        area.SelectedIndex = area.Items.Cast<object>().Select(o => o.ToString()).ToList().FindIndex(i => i!.EndsWith("前端"));
        await Until(() => Find<Button>(sprint, "Quick-102") == null);
        Assert.NotNull(Find<Button>(sprint, "Quick-101"));
        Click(sprint, "ClearRemoteFilters");
        await Until(() => Find<Button>(sprint, "Quick-102") != null);
        area.Text = "前端";
        await Until(() => Find<Button>(sprint, "Quick-102") == null);
        Assert.NotNull(Find<Button>(sprint, "Quick-101"));
        who.Text = "陳小明";
        await Until(() => Find<Button>(sprint, "Quick-101") == null);
        who.Text = "LEE@";
        await Until(() => Find<Button>(sprint, "Quick-101") != null);
        Click(sprint, "ClearRemoteFilters");
        kind.SelectedIndex = kind.Items.Cast<object>().Select(o => o.ToString()).ToList().IndexOf("Epic");
        await Until(() => Find<Button>(sprint, "Inspect-90") != null && Find<Button>(sprint, "Quick-101") == null);
        Assert.Null(Find<Button>(sprint, "Inspect-91"));
        Assert.Null(Find<Button>(sprint, "Quick-90"));
        Click(sprint, "ClearRemoteFilters");
        var iteration = Widget<ComboBox>(sprint, "RemoteIteration");
        iteration.SelectedIndex = iteration.Items.Cast<object>().Select(o => o.ToString()).ToList().FindIndex(i => i!.Contains("跨迭代"));
        await Until(() => Find<Button>(sprint, "Inspect-91")?.IsEffectivelyEnabled == true && Find<Button>(sprint, "Quick-101") == null);
        await CaptureAsync(sprint, "external-portfolio");
        Widget<TextBox>(sprint, "ParentNumber").Text = "91";
        Click(sprint, "FindParent");
        await Until(() => sprint.OwnedWindows.Count > 0);
        var details = sprint.OwnedWindows.Single();
        Assert.Null(Find<Button>(details, "TaskApply"));
        await CaptureAsync(details, "external-inspect");
        Click(details, "CloseInspection");
        await Until(() => !details.IsVisible);
        var choose = Widget<ComboBox>(sprint, "RemoteIteration");
        choose.SelectedIndex = choose.Items.Cast<object>().Select(o => o.ToString()).ToList().FindIndex(i => i!.Contains("Sprint 24"));
        await Until(() => Find<Button>(sprint, "Quick-101")?.IsEffectivelyEnabled == true);
    }

    private static async Task ExerciseKeyboardPagingAsync(string folder)
    {
        var window = await GivenThreePagesAsync(folder);
        try
        {
            Assert.True(Widget<Button>(window, "PageNext").Focus());
            await WhenPagingAsync(window, "PageNext", 116);
            ThenPagingRetainsFocus(window, "PageNext");
            await WhenPagingAsync(window, "PageNext", 131);
            ThenPagingRetainsFocus(window, "PageBack");
            await WhenPagingAsync(window, "PageBack", 116);
            ThenPagingRetainsFocus(window, "PageBack");
            Widget<TextBox>(window, "RemoteSearch").Text = "唯一符合";
            await Until(() => Find<Button>(window, "Quick-101") != null);
            Assert.False(Widget<Button>(window, "PageBack").IsEffectivelyVisible);
        }
        finally { window.Close(); }
    }

    private static async Task ExerciseAzurePickerAsync(string folder)
    {
        var first = new AzureChoice(Guid.NewGuid(), "專案一");
        var second = new AzureChoice(Guid.NewGuid(), "專案二");
        var late = new TaskCompletionSource<int>(TaskCreationOptions.RunContinuationsAsynchronously);
        var calls = new List<Guid?>();
        var url = new TextBox { Text = "https://example.invalid:8443/tfs/v2/" };
        var suffix = new TextBox { Text = "Default Collection" };
        var pat = new TextBox();
        var mode = Ui.Choice(new[] { new Option<string>("ReadOnly", "唯讀") }, "", "");
        var version = Ui.Choice(new[] { "7.0" }, "", "");
        AzureSettings? tested = null;
        var picker = new AzurePicker(new SprintProfile(folder), new(), mode, version, url, suffix, pat, new CheckBox())
        {
            Load = (_, _, id, _, _) =>
            {
                calls.Add(id);
                return Task.FromResult<AzureChoice[]>([first, second, .. Enumerable.Range(3, 18)
                    .Select(i => new AzureChoice(Guid.NewGuid(), "專案" + i))]);
            },
            Probe = (draft, _, _) => { tested = draft; return draft.Project == first.Name ? late.Task : Task.FromResult(3); }
        };
        var window = new Window { Content = picker.View, Width = 620, Height = 310 };
        window.Show();
        try
        {
            var project = Widget<ComboBox>(window, "AzureProject");
            Assert.Null(Find<ComboBox>(window, "AzureTeam"));
            pat.Text = "synthetic";
            pat.Text = "synthetic-complete";
            await Until(() => project.ItemCount == 20);
            Assert.Equal(-1, project.SelectedIndex);
            Assert.True(project.MaxDropDownHeight >= 400);
            project.IsDropDownOpen = true;
            await Until(() => project.ContainerFromIndex(0)?.Bounds.Height > 0);
            var firstRow = project.ContainerFromIndex(0)!;
            var list = firstRow.GetVisualAncestors().OfType<ScrollViewer>().First();
            Assert.True(list.Bounds.Height >= 8 * firstRow.Bounds.Height, $"Popup {list.Bounds.Height}, row {firstRow.Bounds.Height}");
            project.IsDropDownOpen = false;
            project.SelectedIndex = 0;
            Click(window, "TestAzure");
            project.SelectedIndex = 1;
            Click(window, "TestAzure");
            late.SetResult(42);
            await Task.Delay(50);
            Assert.Equal(new Guid?[] { null }, calls);
            Assert.Equal("https://example.invalid:8443/tfs/v2/Default%20Collection", tested?.Collection);
            Assert.Equal("專案二", tested?.Project);
            Assert.Contains("3 個迭代", Widget<TextBlock>(window, "AzureStatus").Text);
            Assert.Equal("", tested?.Team);
            url.Text = "https://other.invalid/collection";
            Assert.Empty(pat.Text ?? "");
            Assert.Equal(0, project.ItemCount);
            Assert.False(File.Exists(Path.Combine(folder, "azure.json")));
        }
        finally { picker.Close(); window.Close(); }
    }

    private static async Task<Window> GivenThreePagesAsync(string folder)
    {
        Directory.CreateDirectory(folder);
        var rows = Enumerable.Range(101, 31).Select(i =>
            new SourceObservation.Applications.Sprints.AzureItem(i, 1, "Bug", i == 101 ? "唯一符合" : "模擬 " + i,
                "Active", "sam", @"澄河\Sprint 24", @"澄河\預約服務")).ToArray();
        File.WriteAllBytes(Path.Combine(folder, "azure.mock.json"), System.Text.Json.JsonSerializer.SerializeToUtf8Bytes(rows));
        var window = new ExternalSprintWindow(new SprintProfile(folder));
        window.Show();
        await Until(() => Find<Button>(window, "PageNext")?.IsEffectivelyEnabled == true);
        return window;
    }

    private static async Task WhenPagingAsync(Window window, string action, int parent)
    {
        Click(window, action);
        await Until(() => Find<Button>(window, "Quick-" + parent)?.IsEffectivelyVisible == true);
    }

    private static void ThenPagingRetainsFocus(Window window, string action)
    {
        Assert.True(Widget<Button>(window, action).IsFocused);
        Assert.True(Widget<Button>(window, action).IsEffectivelyEnabled);
    }

    private static async Task<Window> GivenOfflineSprintAsync(Window window)
    {
        Click(window, "ExternalSprints");
        await Until(() => window.OwnedWindows.Count > 0);
        var sprint = window.OwnedWindows.Single();
        await Until(() => Find<Button>(sprint, "Quick-101")?.IsEffectivelyEnabled == true);
        await CaptureAsync(sprint, "external-sprint");
        Click(sprint, "ConnectionSettings");
        await Until(() => sprint.OwnedWindows.Count > 0);
        var settings = sprint.OwnedWindows.Single();
        var mode = Widget<ComboBox>(settings, "ProviderMode");
        Assert.Equal(0, mode.SelectedIndex);
        mode.SelectedIndex = 1;
        await Until(() => Find<TextBox>(settings, "ProviderPat")?.IsEffectivelyEnabled == true);
        var pat = Widget<TextBox>(settings, "ProviderPat");
        Assert.NotEqual('\0', pat.PasswordChar);
        Assert.False(pat.IsUndoEnabled);
        Assert.False(Widget<CheckBox>(settings, "RememberPat").IsChecked);
        await CaptureAsync(settings, "external-settings");
        pat.Text = "synthetic-token";
        mode.SelectedIndex = 0;
        Assert.True(string.IsNullOrEmpty(pat.Text));
        Assert.False(pat.IsEffectivelyEnabled);
        Click(settings, "Cancel");
        await Until(() => !settings.IsVisible);
        return sprint;
    }

    private static async Task WhenPreviewingAsync(Window sprint)
    {
        Widget<TextBox>(sprint, "ParentNumber").Text = "#102";
        Click(sprint, "FindParent");
        await Until(() => sprint.OwnedWindows.Count > 0);
        var form = sprint.OwnedWindows.Single();
        await Until(() => Find<TextBox>(form, "Title-dev") != null);
        Assert.Equal("[BE] 開發", Widget<TextBox>(form, "Title-dev").Text);
        Assert.Equal("[BE] 測試", Widget<TextBox>(form, "Title-test").Text);
        Assert.Equal("BE", Widget<TextBox>(form, "Tags-dev").Text);
        Assert.Equal("sam@example.test", Widget<TextBox>(form, "Assignee-dev").Text);
        Assert.Equal(@"澄河\預約服務", Widget<TextBox>(form, "TaskArea").Text);
        Widget<TextBox>(form, "AssignAll").Text = "taylor@example.test";
        Click(form, "SetAssignee");
        await CaptureAsync(form, "external-tasks");
        Click(form, "TaskPreview");
        await Until(() => Find<Button>(form, "TaskApply") is { IsVisible: true, IsEffectivelyEnabled: true });
        await CaptureAsync(form, "external-confirm");
    }

    private static async Task ThenDesktopAndCliShareTheCreatedTasksAsync(Window sprint, string folder)
    {
        var form = sprint.OwnedWindows.Single();
        var source = new SprintProfile(folder).OpenAzure();
        Assert.Empty((await source.ParentAsync(102, default)).Children);
        Click(form, "TaskApply");
        await Until(() => Find<TextBlock>(form, "TaskMessage")?.Text?.Contains("已建立 2 張") == true);
        await CaptureAsync(form, "external-result");
        Click(form, "TaskClose");
        await Until(() => !form.IsVisible && Find<Button>(sprint, "Quick-102")?.IsEffectivelyEnabled == true);
        var children = (await source.ParentAsync(102, default)).Children;
        Assert.Equal(new[] { "[BE] 開發", "[BE] 測試" }, children.Select(t => t.Title));
        Assert.All(children, child =>
        {
            Assert.Equal(102, child.Parent);
            Assert.Equal("BE", child.Tags);
            Assert.Equal("taylor@example.test", child.AssignedTo);
            Assert.Equal(@"澄河\Sprint 24", child.Iteration);
        });
        Click(sprint, "Quick-102");
        await Until(() => sprint.OwnedWindows.Count == 1);
        var second = sprint.OwnedWindows.Single();
        Click(second, "TaskPreview");
        await Until(() => Find<TextBlock>(second, "TaskMessage")?.Text?.Contains("都已存在") == true);
        Assert.False(Widget<Button>(second, "TaskApply").IsVisible);
        Click(second, "TaskClose");
        await Until(() => !second.IsVisible && Find<Button>(sprint, "Quick-102")?.IsEffectivelyEnabled == true);
        Widget<ComboBox>(sprint, "RemoteIteration").SelectedIndex = 1;
        await Until(() => Find<Button>(sprint, "Quick-104")?.IsEffectivelyEnabled == true);
        Assert.Null(Find<Button>(sprint, "Quick-101"));
    }

    private static async Task WhenOpeningGitHubAsync(Window sprint)
    {
        sprint.Width = 940;
        sprint.Height = 620;
        Click(sprint, "GitHubTab");
        await Until(() => Find<ComboBox>(sprint, "GitHubIteration")?.IsEffectivelyEnabled == true);
        await CaptureAsync(sprint, "external-github");
    }

    private static void ThenGitHubShowsDistinctStates(Window sprint)
    {
        var texts = sprint.GetVisualDescendants().OfType<TextBlock>().Select(t => t.Text).ToArray();
        Assert.Contains("In Progress", texts);
        Assert.Contains("open", texts);
        Assert.Contains("未加入", texts);
    }
}
