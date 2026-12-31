using Avalonia;
using Avalonia.Controls;
using Avalonia.Headless;
using Avalonia.Input;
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
            await ExerciseSprintNavigationAsync(sprint);
            await ExerciseWorkItemFiltersAsync(sprint);
            await WhenPreviewingAsync(sprint);
            await ThenDesktopAndCliShareTheCreatedTasksAsync(sprint, workspace.SprintFolder);
            await WhenOpeningGitHubAsync(sprint);
            ThenGitHubShowsDistinctStates(sprint);
            Click(sprint, "WorkspaceHome");
            await Until(() => Widget<Button>(window, "ExternalSprints").IsEffectivelyVisible);
            await ExerciseKeyboardPagingAsync(Path.Combine(directory.FullName, "paging"));
            await ExerciseAzurePickerAsync(Path.Combine(directory.FullName, "picker"));
            await ExerciseTemplateDraftAsync(Path.Combine(directory.FullName, "templates"));
            await ExerciseMovesAsync(Path.Combine(directory.FullName, "moves"));
            await ExerciseHierarchyDragAsync(Path.Combine(directory.FullName, "reorder"));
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

    private static async Task ExerciseTemplateDraftAsync(string folder)
    {
        var profile = new SprintProfile(folder);
        const string initial = """
            [{"id":"svc","name":"維運","parentTypes":["Bug"],"tasks":[
                {"key":"review","title":"核對","tags":"QA","remainingWork":1.5,
                 "activity":"Testing","description":"確認 {id}","assignedTo":""}]}]
            """;
        profile.SaveTemplates(initial);
        var previous = profile.TemplateText();
        var window = new ExternalSprintWindow(profile);
        window.Show();
        try
        {
            await Until(() => Find<Button>(window, "Quick-102")?.IsEffectivelyEnabled == true);
            Click(window, "EditTemplates");
            await Until(() => window.OwnedWindows.Count > 0);
            var editor = window.OwnedWindows.Single();
            Widget<TextBox>(editor, "TemplateTitle-1").Text = "檢查 {id}";
            Click(editor, "AppendTask");
            Widget<TextBox>(editor, "TemplateTitle-2").Text = "補測";
            Widget<TextBox>(editor, "TemplateTags-2").Text = "BE";
            Click(editor, "AdvancedTemplate");
            Click(editor, "AdvancedTemplate");
            Assert.Equal("檢查 {id}", Widget<TextBox>(editor, "TemplateTitle-1").Text);
            Assert.Equal(previous, profile.TemplateText());
            Click(editor, "Save");
            await Until(() => !editor.IsVisible);
            var tasks = Assert.Single(profile.Templates()).Tasks;
            Assert.Equal("review", tasks[0].Key);
            Assert.Equal("", tasks[0].AssignedTo);
            Assert.Equal(1.5m, tasks[0].RemainingWork);
            Assert.Equal("Testing", tasks[0].Activity);
            Assert.Equal("確認 {id}", tasks[0].Description);
            Assert.Equal("BE", tasks[1].Tags);
            Assert.Null(tasks[1].AssignedTo);
            Click(window, "Quick-102");
            await Until(() => window.OwnedWindows.Count > 0);
            var task = window.OwnedWindows.Single();
            Assert.Equal("檢查 102", Widget<TextBox>(task, "Title-review").Text);
            Click(task, "TaskClose");
            Assert.Empty((await profile.OpenAzure().ParentAsync(102, default)).Children);
        }
        finally { window.Close(); }
    }

    private static async Task ExerciseHierarchyDragAsync(string folder)
    {
        var profile = new SprintProfile(folder);
        var source = profile.OpenAzure();
        var token = TestContext.Current.CancellationToken;
        var sibling = (await source.InspectAsync(103, token)).Item;
        await source.MoveAsync(sibling, new SourceObservation.Applications.Sprints.SetState("New"), token);
        var window = new ExternalSprintWindow(profile) { Width = 1360, Height = 1150 };
        window.Show();
        try
        {
            await Until(() => Find<Button>(window, "Quick-101")?.IsEffectivelyEnabled == true);
            var quick = Widget<Button>(window, "Quick-101");
            await Until(() => quick.Bounds.Width > 0);
            Assert.True(quick.Bounds.Height >= 40 && quick.Bounds.Width >= 120, "Quick Task requires a full-sized target");
            var origin = quick.TranslatePoint(new Point(quick.Bounds.Width / 2, 0), window)!.Value;
            var header = Widget<Button>(window, "Title-101");
            var padding = new Point(origin.X, header.TranslatePoint(new Point(0, 8), window)!.Value.Y);
            window.MouseMove(padding);
            window.MouseDown(padding, MouseButton.Left);
            window.MouseMove(padding + new Vector(18, 0), RawInputModifiers.LeftMouseButton);
            Assert.Contains("#101", Widget<TextBlock>(window, "DragIdentity").Text);
            await CaptureAsync(window, "drag-whole");
            window.KeyPressQwerty(PhysicalKey.Escape, RawInputModifiers.None);
            Assert.Null(Find<Border>(window, "DragPreview"));
            window.MouseUp(padding, MouseButton.Left);
            Assert.Null(Find<Border>(window, "DragPreview"));
            var corner = quick.TranslatePoint(new Point(9, 8), window)!.Value;
            window.MouseMove(corner);
            window.MouseDown(corner, MouseButton.Left);
            window.MouseMove(corner + new Vector(9, 5), RawInputModifiers.LeftMouseButton);
            Assert.Null(Find<Border>(window, "DragPreview"));
            window.MouseMove(corner + new Vector(3, 2), RawInputModifiers.LeftMouseButton);
            window.MouseUp(corner + new Vector(3, 2), MouseButton.Left);
            await Until(() => window.OwnedWindows.Count == 1);
            MouseBack(window.OwnedWindows.Single());
            await Until(() => window.OwnedWindows.Count == 0);
            async Task DropOnBug(int id)
            {
                await Until(() => Find<Button>(window, "Title-" + id) is { IsEffectivelyEnabled: true, Bounds.Width: > 0 });
                Point At(Button button) => button.TranslatePoint(new Point(button.Bounds.Width / 2, 8), window)!.Value;
                var start = At(Widget<Button>(window, "Title-" + id));
                var end = At(Widget<Button>(window, "Move-102"));
                window.MouseMove(start);
                window.MouseDown(start, MouseButton.Left);
                window.MouseMove(start + new Vector(16, 0), RawInputModifiers.LeftMouseButton);
                Assert.Contains("#" + id, Widget<TextBlock>(window, "DragIdentity").Text);
                window.MouseMove(end, RawInputModifiers.LeftMouseButton);
                if (id == 202) await CaptureAsync(window, "drag-parent");
                window.MouseUp(end, MouseButton.Left);
                Assert.Null(Find<Border>(window, "DragPreview"));
                await Until(() => Find<TextBlock>(window, "SprintStatus")?.Text?.Contains("已移動 #" + id) == true);
            }
            await DropOnBug(103);
            var sprint = (await source.IterationsAsync(token))[0];
            int[] order = (await source.SprintAsync(sprint.Id, token)).Select(i => i.Id).ToArray();
            Assert.True(Array.IndexOf(order, 103) < Array.IndexOf(order, 102));
            await DropOnBug(202);
            Assert.Equal(102, (await source.InspectAsync(202, token)).Item.Parent);
        }
        finally { window.Close(); }
    }

    private static async Task ExerciseMovesAsync(string folder)
    {
        var profile = new SprintProfile(folder);
        var window = new ExternalSprintWindow(profile) { Width = 1320, Height = 850 };
        window.Show();
        try
        {
            await Until(() => Find<Button>(window, "Move-102")?.IsEffectivelyEnabled == true);
            Click(window, "ByTaskState");
            await Until(() => Find<TextBlock>(window, "Lane-Active")?.Bounds.Width > 0);
            Point Center(Control c) => c.TranslatePoint(new Point(c.Bounds.Width / 2, c.Bounds.Height / 2), window)!.Value;
            var task = Center(Widget<Button>(window, "Inspect-202"));
            var lane = Center(Widget<TextBlock>(window, "Lane-New"));
            window.MouseMove(task);
            window.MouseDown(task, MouseButton.Left);
            window.MouseMove(task + new Vector(18, 1), RawInputModifiers.LeftMouseButton);
            var ghost = Widget<Border>(window, "DragPreview");
            var initial = ((Avalonia.Media.TranslateTransform)ghost.RenderTransform!).X;
            window.MouseMove(lane, RawInputModifiers.LeftMouseButton);
            Assert.NotEqual(initial, ((Avalonia.Media.TranslateTransform)ghost.RenderTransform!).X);
            Assert.Contains("Task #202", Widget<TextBlock>(window, "DragIdentity").Text);
            Assert.Contains("變更狀態為 New", Widget<TextBlock>(window, "SprintStatus").Text);
            await CaptureAsync(window, "drag-task");
            window.KeyPressQwerty(PhysicalKey.Escape, RawInputModifiers.None);
            Assert.Null(Find<Border>(window, "DragPreview"));
            window.MouseUp(lane, MouseButton.Left);
            Assert.Equal("Active", (await profile.OpenAzure().InspectAsync(202, TestContext.Current.CancellationToken)).Item.State);
            window.MouseMove(task);
            window.MouseDown(task, MouseButton.Left);
            window.MouseMove(task + new Vector(16, 0), RawInputModifiers.LeftMouseButton);
            Assert.NotNull(Find<Border>(window, "DragPreview"));
            MouseBack(window);
            Assert.True(window.IsVisible);
            Assert.Null(Find<Border>(window, "DragPreview"));
            window.MouseUp(lane, MouseButton.Left);
            var start = Center(Widget<Button>(window, "Title-102"));
            var end = Center(Widget<TextBlock>(window, "Lane-Active"));
            window.MouseMove(start);
            window.MouseDown(start, MouseButton.Left);
            window.MouseMove(start + new Vector(14, 2), RawInputModifiers.LeftMouseButton);
            window.MouseMove(end, RawInputModifiers.LeftMouseButton);
            var preview = Widget<Border>(window, "DragPreview");
            Assert.False(preview.IsHitTestVisible);
            Assert.Contains("取消預約", Widget<TextBlock>(window, "DragTitle").Text);
            Assert.Contains("變更狀態為 Active", Widget<TextBlock>(window, "SprintStatus").Text);
            await CaptureAsync(window, "drag-state");
            window.MouseUp(end, MouseButton.Left);
            await Until(() => Find<TextBlock>(window, "SprintStatus")?.Text?.Contains("正在") != true);
            Assert.Contains("已移動 #102", Widget<TextBlock>(window, "SprintStatus").Text);
            await Until(() => Find<TextBlock>(window, "Lane-New")?.Text == "0 筆");
            var token = TestContext.Current.CancellationToken;
            Assert.Equal("Active", (await profile.OpenAzure().InspectAsync(102, token)).Item.State);
            Click(window, "Move-102");
            await Until(() => window.OwnedWindows.Count > 0);
            var dialog = window.OwnedWindows.Single();
            var action = Widget<ComboBox>(dialog, "MoveAction");
            action.SelectedIndex = action.Items.Cast<object>().Select(i => i.ToString()).ToList().IndexOf("移至 Sprint");
            await Until(() => Widget<Button>(dialog, "ApplyMove").IsEnabled);
            await CaptureAsync(dialog, "external-move");
            Click(dialog, "CancelMove");
            await Until(() => window.OwnedWindows.Count == 0);
            Assert.EndsWith("24", (await profile.OpenAzure().InspectAsync(102, token)).Item.Iteration);
            Click(window, "Move-102");
            await Until(() => window.OwnedWindows.Count > 0);
            dialog = window.OwnedWindows.Single();
            action = Widget<ComboBox>(dialog, "MoveAction");
            action.SelectedIndex = action.Items.Cast<object>().Select(i => i.ToString()).ToList().IndexOf("移至 Sprint");
            Click(dialog, "ApplyMove");
            await Until(() => Find<Button>(window, "Move-102") == null && Find<Button>(window, "Move-101")?.IsEffectivelyEnabled == true);
            Assert.EndsWith("25", (await profile.OpenAzure().InspectAsync(102, token)).Item.Iteration);
        }
        finally { window.Close(); }
    }

    private static async Task ExerciseSprintNavigationAsync(Window sprint)
    {
        sprint.KeyPressQwerty(PhysicalKey.F, RawInputModifiers.Control);
        sprint.KeyReleaseQwerty(PhysicalKey.F, RawInputModifiers.Control);
        Assert.True(Widget<TextBox>(sprint, "RemoteSearch").IsFocused);
        sprint.KeyPressQwerty(PhysicalKey.G, RawInputModifiers.Control);
        sprint.KeyReleaseQwerty(PhysicalKey.G, RawInputModifiers.Control);
        Assert.True(Widget<TextBox>(sprint, "ParentNumber").IsFocused);
        Click(sprint, "Inspect-101");
        await Until(() => Find<TextBlock>(sprint, "Comment-0") != null);
        Assert.Contains("顧客選擇日期後", Widget<TextBlock>(sprint, "CardDescription").Text);
        Assert.Contains("已補上額滿提示", Widget<TextBlock>(sprint, "Comment-0").Text);
        Assert.NotNull(Find<Button>(sprint, "InspectionQuick"));
        await CaptureAsync(sprint, "external-story");
        Click(sprint, "InspectionQuick");
        await Until(() => sprint.OwnedWindows.Count == 1);
        var preview = sprint.OwnedWindows.Single();
        Click(preview, "TaskPreview");
        await Until(() => Find<Button>(preview, "TaskBack")?.IsEffectivelyVisible == true);
        MouseBack(preview);
        await Until(() => preview.IsVisible && Widget<Button>(preview, "TaskPreview").IsEffectivelyVisible);
        MouseBack(preview);
        await Until(() => !preview.IsVisible);
        Assert.Contains("顧客選擇日期後", Widget<TextBlock>(sprint, "CardDescription").Text);
        Click(sprint, "CloseInspection");
        Click(sprint, "Inspect-202");
        await Until(() => Find<Button>(sprint, "InspectParent") != null);
        Assert.Null(Find<Button>(sprint, "TaskApply"));
        Assert.Contains("依本地時間排列時段", Widget<TextBlock>(sprint, "CardDescription").Text);
        Click(sprint, "CloseInspection");
        Click(sprint, "PortfolioTab");
        await Until(() => Find<Button>(sprint, "Inspect-91")?.IsEffectivelyEnabled == true);
        Assert.Null(Find<Button>(sprint, "Quick-101"));
        Click(sprint, "AzureTab");
        await Until(() => Find<Button>(sprint, "Quick-101")?.IsEffectivelyEnabled == true);
        Click(sprint, "ByTaskState");
        await Until(() => Find<TextBlock>(sprint, "Lane-Active") != null);
        await CaptureAsync(sprint, "external-lanes");
        Click(sprint, "Inspect-202");
        await Until(() => Find<Button>(sprint, "InspectParent") != null);
        Assert.Null(Find<Button>(sprint, "TaskApply"));
        Click(sprint, "CloseInspection");
        Widget<TextBox>(sprint, "RemoteSearch").Text = "sam@";
        await Until(() => Find<Button>(sprint, "Quick-101") == null);
        Assert.NotNull(Find<Button>(sprint, "Quick-102"));
        Click(sprint, "ByParent");
        Assert.Null(Find<Button>(sprint, "Quick-101"));
        Widget<TextBox>(sprint, "RemoteSearch").Text = "no-results-here";
        await Until(() => Find<Button>(sprint, "ResetEmpty") != null);
        Click(sprint, "ResetEmpty");
        await Until(() => Find<Button>(sprint, "Quick-101") != null);
        Assert.Equal("", Widget<TextBox>(sprint, "RemoteSearch").Text);
        sprint.Width = 940;
        sprint.Height = 560;
        await CaptureAsync(sprint, "external-compact");
        Assert.True(Widget<Button>(sprint, "ConnectionSettings").IsEffectivelyVisible);
        Assert.True(Widget<TextBox>(sprint, "ParentNumber").IsEffectivelyVisible);
        var find = Widget<Button>(sprint, "FindParent");
        var edge = find.TranslatePoint(new Point(find.Bounds.Width / 2, find.Bounds.Height - 4), sprint)!.Value;
        var hit = Assert.IsAssignableFrom<Visual>(sprint.InputHitTest(edge));
        Assert.True(hit == find || find.IsVisualAncestorOf(hit), "The entire lookup action should fit above settings");
        sprint.Width = 1180;
        sprint.Height = 780;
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
        await Until(() => Find<Button>(sprint, "InspectParent") != null);
        Assert.Null(Find<Button>(sprint, "TaskApply"));
        await CaptureAsync(sprint, "external-inspect");
        Click(sprint, "InspectParent");
        await Until(() => Find<Button>(sprint, "ReturnInspection") != null);
        Assert.Null(Find<Button>(sprint, "TaskApply"));
        var children = Widget<ListBox>(sprint, "InspectionChildren");
        Assert.False(Widget<Button>(sprint, "InspectSelected").IsEnabled);
        children.SelectedIndex = 0;
        Click(sprint, "InspectSelected");
        await Until(() => Find<Button>(sprint, "InspectParent") != null);
        MouseBack(sprint);
        await Until(() => Find<Button>(sprint, "InspectParent") == null);
        Assert.Contains("隨時掌握名額", Widget<TextBlock>(sprint, "CardDescription").Text);
        Click(sprint, "CloseInspection");
        var choose = Widget<ComboBox>(sprint, "RemoteIteration");
        choose.SelectedIndex = choose.Items.Cast<object>().Select(o => o.ToString()).ToList().FindIndex(i => i!.Contains("Sprint 24"));
        await Until(() => Find<Button>(sprint, "Quick-101")?.IsEffectivelyEnabled == true);
    }

    private static async Task ExerciseKeyboardPagingAsync(string folder)
    {
        var window = await GivenThreePagesAsync(folder);
        try
        {
            var action = Widget<Button>(window, "Quick-101");
            await Until(() => action.Bounds.Width > 0);
            var location = action.TranslatePoint(new Point(action.Bounds.Width, 0), window);
            Assert.True(location?.X <= window.Bounds.Width, "長標題不應把快速開單按鈕擠出畫面");
            Assert.NotNull(Find<Button>(window, "Inspect-700"));
            Assert.Null(Find<Button>(window, "Inspect-706"));
            Click(window, "MoreTasks-101");
            Click(window, "MoreTasks-101");
            Assert.NotNull(Find<Button>(window, "Inspect-706"));
            Assert.False(Widget<Button>(window, "MoreTasks-101").IsEnabled);
            Click(window, "EarlierTasks-101");
            Assert.NotNull(Find<Button>(window, "Inspect-703"));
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
            new SourceObservation.Applications.Sprints.AzureItem(i, 1, "Bug", i == 101 ? "唯一符合" + new string('長', 168) : "模擬 " + i,
                "Active", "sam", @"澄河\Sprint 24", @"澄河\預約服務")).ToArray();
        var children = Enumerable.Range(700, 7).Select(id => rows[0] with
        {
            Id = id, Type = "Task", Title = "子項 " + id, Parent = 101
        });
        rows = [.. rows, .. children];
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

    private static void MouseBack(Window window)
    {
        window.MouseDown(new Point(80, 70), MouseButton.XButton1);
        // Returning from a modal editor may close its native window on button-down.
        if (window.IsVisible) window.MouseUp(new Point(80, 70), MouseButton.XButton1);
    }

    private static async Task<Window> GivenOfflineSprintAsync(Window window)
    {
        Widget<TextBox>(window, "ProductSearch").Text = "留在本機";
        Click(window, "ExternalSprints");
        var sprint = window;
        await Until(() => Find<Button>(sprint, "Quick-101")?.IsEffectivelyEnabled == true);
        Assert.Empty(window.OwnedWindows);
        await CaptureAsync(sprint, "external-sprint");
        Widget<TextBox>(sprint, "RemoteSearch").Text = "取消預約";
        Click(sprint, "Inspect-102");
        await Until(() => Find<TextBlock>(sprint, "CardRepro") != null);
        Click(window, "WorkspaceHome");
        Assert.True(Widget<Button>(window, "ExternalSprints").IsEffectivelyVisible);
        Assert.Equal("留在本機", Widget<TextBox>(window, "ProductSearch").Text);
        Click(window, "ExternalSprints");
        Assert.True(Widget<TextBlock>(window, "CardRepro").IsEffectivelyVisible);
        MouseBack(window);
        await Until(() => Find<TextBlock>(window, "CardRepro") == null);
        Assert.Equal("取消預約", Widget<TextBox>(window, "RemoteSearch").Text);
        Widget<TextBox>(sprint, "RemoteSearch").Text = "";
        MouseBack(window);
        await Until(() => Widget<Button>(window, "ExternalSprints").IsEffectivelyVisible);
        Click(window, "ExternalSprints");
        Click(sprint, "EditTemplates");
        await Until(() => sprint.OwnedWindows.Count > 0);
        var editor = sprint.OwnedWindows.Single();
        await CaptureAsync(editor, "external-templates");
        Click(editor, "Cancel");
        await Until(() => !editor.IsVisible);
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
        await Until(() => Find<Button>(sprint, "InspectionQuick") != null);
        Assert.Contains("預約最後一席", Widget<TextBlock>(sprint, "CardRepro").Text);
        Click(sprint, "InspectionQuick");
        await Until(() => sprint.OwnedWindows.Count > 0);
        var form = sprint.OwnedWindows.Single();
        await Until(() => Find<TextBox>(form, "Title-dev") != null);
        Assert.Equal("[BE] 開發", Widget<TextBox>(form, "Title-dev").Text);
        Assert.Equal("[BE] 測試", Widget<TextBox>(form, "Title-test").Text);
        Assert.Equal("BE", Widget<TextBox>(form, "Tags-dev").Text);
        Assert.Equal("sam@example.test", Widget<TextBox>(form, "Assignee-dev").Text);
        Assert.Equal(@"澄河\預約服務", Widget<TextBox>(form, "TaskArea").Text);
        Widget<CheckBox>(form, "Include-dev").IsChecked = false;
        Widget<CheckBox>(form, "Include-test").IsChecked = false;
        Assert.False(Widget<Button>(form, "TaskPreview").IsEnabled);
        Widget<CheckBox>(form, "Include-dev").IsChecked = true;
        Widget<CheckBox>(form, "Include-test").IsChecked = true;
        Widget<TextBox>(form, "AssignAll").Text = "taylor@example.test";
        Click(form, "SetAssignee");
        await CaptureAsync(form, "external-tasks");
        var preview = Widget<Button>(form, "TaskPreview");
        var point = preview.TranslatePoint(new Point(preview.Bounds.Width / 2, preview.Bounds.Height / 2), form);
        Click(form, "TaskPreview");
        await Until(() => Find<Button>(form, "TaskApply") is { IsVisible: true, IsEffectivelyEnabled: true });
        var confirm = Widget<Button>(form, "TaskApply");
        await Until(() => confirm.Bounds.Width > 0);
        var over = form.TranslatePoint(point!.Value, confirm);
        Assert.False(new Rect(confirm.Bounds.Size).Contains(over!.Value), "連按預覽不應確認送出");
        await CaptureAsync(form, "external-confirm");
        Click(form, "TaskBack");
        Assert.Equal("taylor@example.test", Widget<TextBox>(form, "Assignee-dev").Text);
        Click(form, "TaskClose");
        await Until(() => Find<Button>(form, "KeepTasks")?.IsEffectivelyVisible == true);
        Click(form, "KeepTasks");
        Click(form, "TaskPreview");
        await Until(() => Find<Button>(form, "TaskApply") is { IsVisible: true, IsEffectivelyEnabled: true });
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
        Widget<ComboBox>(sprint, "SprintSource").SelectedItem = "GitHub";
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
