using Avalonia;
using Avalonia.Automation;
using Avalonia.Controls;
using Avalonia.Headless;
using Avalonia.Interactivity;
using Avalonia.Input;
using Avalonia.VisualTree;
using Microsoft.Data.Sqlite;
using ProductRegistry.Applications;
using Xunit;

namespace WorkflowBoard.Desktop.Tests;

public sealed partial class DesktopJourneyTests
{
    public static AppBuilder BuildAvaloniaApp() =>
        AppBuilder.Configure<App>().UseSkia().UseHeadless(new AvaloniaHeadlessPlatformOptions { UseHeadlessDrawing = false });

    [Fact]
    public async Task Creating_a_product_and_editing_a_card_from_the_window_survives_reopening()
    {
        var session = HeadlessUnitTestSession.StartNew(typeof(DesktopJourneyTests));
        try { await RunJourneyAsync(session); }
        finally
        {
            // Disposal joins the UI thread. The final dispatcher continuation may run on that thread.
            await DisposeSessionAsync(session);
        }
    }

    private static Task DisposeSessionAsync(HeadlessUnitTestSession session) =>
        Task.Run(session.Dispose).WaitAsync(TimeSpan.FromSeconds(10));

    private static async Task RunJourneyAsync(HeadlessUnitTestSession session)
    {
        using var deadline = new CancellationTokenSource(TimeSpan.FromSeconds(90));
        // Surface failures to the test runner after the dispatcher has completed its work.
        var failure = await session.Dispatch(async () =>
        {
            var directory = Directory.CreateTempSubdirectory("desktop-journey-");
            try
            {
                using var workspace = DesktopWorkspace.Open(directory.FullName);
                var window = new MainWindow(workspace);
                window.Show();
                await Until(() => Find<Button>(window, "NewProduct")?.IsEffectivelyEnabled == true);
                await CaptureAsync(window, "welcome");
                await WhenSubmitting(window, "NewProduct", "ProductName", "門診排班");
                await Until(() => Find<Button>(window, "AddItem")?.IsEffectivelyEnabled == true);
                await WhenSubmitting(window, "AddItem", "ItemTitle", "週日門診");
                await Until(() => Find<ListBox>(window, "BacklogList")?.ItemCount == 1);
                await WhenSubmitting(window, "EditItem", "ItemTitle", "週末門診");
                await Until(() => window.GetVisualDescendants().OfType<TextBlock>().Any(t => t.Text == "週末門診"));
                var search = Widget<TextBox>(window, "ItemSearch");
                search.Text = "找不到";
                await Until(() => Widget<ListBox>(window, "BacklogList").ItemCount == 0);
                search.Text = "";
                await Until(() => Widget<ListBox>(window, "BacklogList").ItemCount == 1);
                window.Close();
                workspace.Dispose();
                using var reopened = DesktopWorkspace.Open(directory.FullName);
                var product = Assert.Single(await reopened.ListProductsAsync());
                Assert.Equal("門診排班", product.Name);
                var snapshot = await reopened.ReadAsync(product.Id);
                Assert.Equal("週末門診", Assert.Single(snapshot.Backlog.Items).Title);
                Assert.Equal(2, snapshot.Backlog.Revision);
                await ExerciseTwoWindowsAsync(reopened, product.Id);
                await ExerciseSameNameSwitchAsync(reopened, product.Id);
                await ExerciseSampleAsync();
                await ExerciseSprintScheduleAsync();
                await ExerciseFeaturesAsync();
                await ExerciseExternalSprintsAsync();
                return (Exception?)null;
            }
            catch (Exception error) { return error; }
            finally
            {
                using var connection = new SqliteConnection("Data Source=" + Path.Combine(directory.FullName, "workflow-board.sqlite"));
                SqliteConnection.ClearPool(connection);
                directory.Delete(true);
            }
        }, deadline.Token).WaitAsync(deadline.Token);
        if (failure != null) System.Runtime.ExceptionServices.ExceptionDispatchInfo.Throw(failure);
    }

    private static async Task ExerciseTwoWindowsAsync(DesktopWorkspace workspace, Guid productId)
    {
        var a = new MainWindow(workspace);
        var b = new MainWindow(workspace);
        a.Show();
        b.Show();
        await Until(() => Find<Button>(a, "AddItem")?.IsEffectivelyEnabled == true &&
            Find<Button>(b, "AddItem")?.IsEffectivelyEnabled == true);
        await WhenSubmitting(a, "RenameProduct", "ProductName", "門診甲");
        Click(b, "RenameProduct");
        await Until(() => b.OwnedWindows.Count > 0);
        var dialog = b.OwnedWindows.Single();
        Widget<TextBox>(dialog, "ProductName").Text = "門診乙";
        Click(dialog, "Save");
        await Until(() => Find<Button>(dialog, "ReloadName")?.IsVisible == true);
        Assert.Equal("門診乙", Widget<TextBox>(dialog, "ProductName").Text);
        var after = await workspace.ReadAsync(productId);
        Assert.Equal("門診甲", after.Product.Name);
        Assert.Equal(2, after.Product.Revision);
        Assert.Equal(2, after.Backlog.Revision);
        Click(dialog, "Cancel");
        await Until(() => Widget<Button>(dialog, "Discard").IsEffectivelyVisible);
        Click(dialog, "Discard");
        await Until(() => !dialog.IsVisible);

        await WhenSubmitting(a, "EditItem", "ItemTitle", "甲修改卡片");
        Click(b, "EditItem");
        await Until(() => b.OwnedWindows.Count == 1);
        var editor = b.OwnedWindows.Single();
        Widget<TextBox>(editor, "ItemTitle").Text = "乙的草稿";
        Click(editor, "Save");
        await Until(() => Find<Button>(editor, "ReloadCard")?.IsVisible == true);
        Assert.Equal("甲修改卡片", Assert.Single((await workspace.ReadAsync(productId)).Backlog.Items).Title);
        Click(editor, "ReloadCard");
        await Until(() => editor.GetVisualDescendants().OfType<TextBlock>().Any(t => t.Text?.Contains("甲修改卡片") == true));
        Assert.Equal("乙的草稿", Widget<TextBox>(editor, "ItemTitle").Text);
        Widget<TextBox>(editor, "ItemTitle").Text = "合併兩個視窗的內容";
        Click(editor, "Save");
        await Until(() => !editor.IsVisible);
        var merged = await workspace.ReadAsync(productId);
        Assert.Equal("合併兩個視窗的內容", Assert.Single(merged.Backlog.Items).Title);
        Assert.Equal(4, merged.Backlog.Revision);
        a.Close();
        b.Close();
    }

    private static async Task ExerciseSameNameSwitchAsync(DesktopWorkspace workspace, Guid originalId)
    {
        var window = new MainWindow(workspace);
        window.Show();
        try
        {
            await Until(() => Find<ListBox>(window, "BacklogList")?.ItemCount == 1);
            var catalog = Widget<ListBox>(window, "Products");
            var original = Assert.IsType<ProductSummary>(catalog.SelectedItem);
            Assert.Equal(originalId, original.Id);

            await WhenSubmitting(window, "NewProduct", "ProductName", original.Name);
            await Until(() => catalog.ItemCount == 2 && Find<ListBox>(window, "BacklogList")?.ItemCount == 0);
            var other = Assert.IsType<ProductSummary>(catalog.SelectedItem);
            Assert.Equal(original.Name, other.Name);
            Assert.NotEqual(original.Id, other.Id);

            catalog.SelectedItem = catalog.Items.OfType<ProductSummary>().Single(item => item.Id == originalId);
            await Until(() => Find<ListBox>(window, "BacklogList")?.ItemCount == 1);
            await Until(() => window.GetVisualDescendants().OfType<TextBlock>().Any(t => t.Text == "合併兩個視窗的內容"));
            catalog.SelectedItem = other;
            await Until(() => Find<ListBox>(window, "BacklogList")?.ItemCount == 0);
            Assert.Empty((await workspace.ReadAsync(other.Id)).Backlog.Items);
        }
        finally { window.Close(); }
    }

    private static void Click(Window window, string id) =>
        Widget<Button>(window, id).RaiseEvent(new RoutedEventArgs(Button.ClickEvent));

    private static async Task ExerciseLocalSprintAsync(MainWindow window, DesktopSnapshot data)
    {
        var task = data.Backlog.Items.Single(i => i.Kind == "Task" && i.StateId == "new");
        var bug = data.Backlog.Items.Single(i => i.Kind == "Bug");
        Click(window, "ExternalSprints");
        await Until(() => Find<Button>(window, "Quick-101")?.IsEffectivelyEnabled == true);
        Widget<TextBox>(window, "RemoteSearch").Text = "取消預約";
        await Until(() => Find<Button>(window, "Quick-101") == null);
        Widget<ComboBox>(window, "SprintSource").SelectedItem = "本機產品";
        await Until(() => Find<Button>(window, $"LocalCard-{task.Id}")?.IsEffectivelyVisible == true);
        var iteration = Widget<ComboBox>(window, "LocalSprintPeriod");
        iteration.SelectedIndex = 1;
        await Until(() => Find<Button>(window, $"LocalCard-{bug.Id}") != null);
        Assert.Null(Find<Button>(window, $"LocalCard-{task.Id}"));
        iteration.SelectedIndex = 2;
        await Until(() => Find<Button>(window, $"LocalCard-{task.Id}")?.Bounds.Width > 0);
        Assert.Null(Find<Button>(window, $"LocalCard-{bug.Id}"));
        await CaptureAsync(window, "local-sprint");
        var story = data.Backlog.Items.Single(i => i.Id == task.ParentId);
        Click(window, $"LocalCard-{story.Id}");
        await Until(() => Find<Button>(window, "LocalAddChild") != null);
        Click(window, "LocalAddChild");
        await Until(() => window.OwnedWindows.Count == 1);
        var child = window.OwnedWindows.Single();
        Assert.Equal("Task", Widget<ComboBox>(child, "ItemKind").SelectedItem);
        Assert.Contains("Sprint 01", Widget<ComboBox>(child, "AssignSprint").SelectedItem?.ToString());
        child.Close();
        await Until(() => window.OwnedWindows.Count == 0);
        MouseBack(window);
        await Until(() => Find<Button>(window, $"LocalCard-{task.Id}")?.Bounds.Width > 0);
        var from = Widget<Button>(window, $"LocalCard-{task.Id}");
        var start = from.TranslatePoint(new Point(12, 10), window)!.Value;
        window.MouseMove(start);
        window.MouseDown(start, MouseButton.Left);
        window.MouseMove(start + new Vector(22, 12), RawInputModifiers.LeftMouseButton);
        Assert.Equal(task.Title, Widget<TextBlock>(window, "DragTitle").Text);
        window.KeyPressQwerty(PhysicalKey.Escape, RawInputModifiers.None);
        window.MouseUp(start, MouseButton.Left);
        Assert.Null(Find<Border>(window, "DragPreview"));
        Click(window, "LocalWorkspaceHome");
        await Until(() => Find<ListBox>(window, "BacklogList")?.IsEffectivelyVisible == true);
        Click(window, "ExternalSprints");
        await Until(() => iteration.IsEffectivelyVisible);
        Assert.Equal(2, iteration.SelectedIndex);
        Widget<ComboBox>(window, "LocalSprintSource").SelectedItem = "Azure DevOps";
        await Until(() => Find<Button>(window, "Quick-102")?.IsEffectivelyVisible == true);
        Assert.Equal("取消預約", Widget<TextBox>(window, "RemoteSearch").Text);
        Click(window, "WorkspaceHome");
    }

    private static async Task ExerciseTallBoardAsync(MainWindow window, DesktopWorkspace workspace, Guid product)
    {
        var revision = (await workspace.ReadAsync(product)).Backlog.Revision;
        for (var i = 0; i < 48; i++)
        {
            var receipt = await workspace.ExecuteAsync(product, Guid.NewGuid(), revision,
                new ProductBacklog.Domains.CreateBacklogItem(Guid.NewGuid(), "Epic", $"清單 {i}"));
            Assert.True(receipt.Accepted);
            revision = receipt.Revision;
        }
        Click(window, "Refresh");
        await Until(() => Find<ListBox>(window, "BacklogList")?.ItemCount == 55);
        Click(window, "Tab-board");
        await Until(() => Find<TextBlock>(window, "BoardLane-0")?.Bounds.Width > 0);
        var visible = window.GetVisualDescendants().OfType<Button>()
            .Count(b => AutomationProperties.GetAutomationId(b)?.StartsWith("BoardCard-", StringComparison.Ordinal) == true);
        Assert.InRange(visible, 1, 30);
        var lane = Widget<ListBox>(window, "BoardList-0");
        var last = (ProductBacklog.Domains.Item)lane.Items[^1]!;
        lane.ScrollIntoView(last);
        await Until(() => Find<Button>(window, $"BoardCard-{last.Id}")?.Bounds.Width > 0);
        Assert.Equal("清單 47", last.Title);
        Click(window, $"BoardCard-{last.Id}");
        await Until(() => Find<Button>(window, "EditItem")?.IsEffectivelyVisible == true);
        Click(window, "EditItem");
        await Until(() => window.OwnedWindows.Count == 1);
        var edit = window.OwnedWindows.Single();
        Assert.Equal(last.Title, Widget<TextBox>(edit, "ItemTitle").Text);
        edit.Close();
    }

    private static async Task ExerciseSampleAsync()
    {
        var directory = Directory.CreateTempSubdirectory("desktop-example-");
        try
        {
            using var workspace = DesktopWorkspace.Open(directory.FullName);
            var window = new MainWindow(workspace);
            window.Show();
            await Until(() => Find<Button>(window, "Example") != null);
            Click(window, "Example");
            await Until(() => Find<Button>(window, "NewProduct")?.IsEffectivelyEnabled == true);
            await Until(() => Find<ListBox>(window, "BacklogList") != null);
            Assert.Equal(7, Widget<ListBox>(window, "BacklogList").ItemCount);
            var product = Assert.Single(await workspace.ListProductsAsync());
            var data = await workspace.ReadAsync(product.Id);
            Assert.Single(data.Backlog.Sprints);
            Assert.Equal(new[] { "Bug", "Epic", "Feature", "Task", "Task", "User Story", "User Story" },
                data.Backlog.Items.Select(i => i.Kind).Order(StringComparer.Ordinal));
            Assert.Single(data.Backlog.Items, i => i.Status == "closed");
            await CaptureAsync(window, "backlog");
            await ExerciseLocalSprintAsync(window, data);
            Click(window, "Tab-board");
            await CaptureAsync(window, "board");

            var task = Assert.Single(data.Backlog.Items, i => i.Kind == "Task" && i.StateId == "new");
            await Until(() => Find<Button>(window, $"BoardCard-{task.Id}")?.Bounds.Width > 0);
            var from = Widget<Button>(window, $"BoardCard-{task.Id}");
            var to = Widget<TextBlock>(window, "BoardLane-1");
            var start = from.TranslatePoint(new Point(from.Bounds.Width / 2, 8), window)!.Value;
            var end = to.TranslatePoint(new Point(8, 8), window)!.Value;
            window.MouseMove(start);
            window.MouseDown(start, MouseButton.Left);
            window.MouseMove(start + new Vector(15, 0), RawInputModifiers.LeftMouseButton);
            window.MouseMove(end, RawInputModifiers.LeftMouseButton);
            window.MouseUp(end, MouseButton.Left);
            await Until(() => window.OwnedWindows.Count == 1);
            var confirm = window.OwnedWindows.Single();
            Assert.Equal("變更階段", confirm.Title);
            Assert.Equal("new", (await workspace.ReadAsync(product.Id)).Backlog.Items.Single(i => i.Id == task.Id).StateId);
            Click(confirm, "Save");
            await Until(() => !confirm.IsVisible && Find<Button>(window, "NewProduct")?.IsEffectivelyEnabled == true);
            Assert.Equal("active", (await workspace.ReadAsync(product.Id)).Backlog.Items.Single(i => i.Id == task.Id).StateId);
            Click(window, "Tab-workflow");
            await FeatureReadyAsync(window, "新增工作流");
            await CaptureAsync(window, "workspace-workflow");
            window.Width = 940;
            window.Height = 660;
            foreach (var section in new[] { "sprints", "workflow", "records", "delivery", "backlog" })
            {
                Click(window, "Tab-" + section);
                await CaptureAsync(window, "compact-" + section);
            }
            await Until(() => Find<ListBox>(window, "BacklogList")?.ItemCount == 7);
            await ExerciseTallBoardAsync(window, workspace, product.Id);
            window.Close();
        }
        finally
        {
            using var db = new SqliteConnection("Data Source=" + Path.Combine(directory.FullName, "workflow-board.sqlite"));
            SqliteConnection.ClearPool(db);
            directory.Delete(true);
        }
    }

    private static async Task CaptureAsync(Window window, string name)
    {
        if (Environment.GetEnvironmentVariable("BOARD_DESKTOP_SCREENSHOTS") is not { Length: > 0 } folder) return;
        await Task.Delay(180);
        using var bitmap = window.CaptureRenderedFrame() ?? throw new InvalidDataException("No rendered frame");
        bitmap.Save(Path.Combine(folder, name + ".png"), Avalonia.Media.Imaging.PngBitmapEncoderOptions.Default);
    }

    private static async Task WhenSubmitting(Window parent, string command, string field, string text)
    {
        await Until(() => Find<Button>(parent, command)?.IsEffectivelyEnabled == true);
        Widget<Button>(parent, command).RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        await Until(() => parent.OwnedWindows.Count > 0);
        var dialog = parent.OwnedWindows.Single();
        Widget<TextBox>(dialog, field).Text = text;
        Widget<Button>(dialog, "Save").RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        await Until(() => !dialog.IsVisible);
    }

    private static T? Find<T>(Window window, string id) where T : Control =>
        window.GetVisualDescendants().OfType<T>().FirstOrDefault(x => AutomationProperties.GetAutomationId(x) == id);

    private static T Widget<T>(Window window, string id) where T : Control =>
        Find<T>(window, id) ?? throw new InvalidOperationException("Missing " + id);

    private static async Task Until(Func<bool> condition,
        [System.Runtime.CompilerServices.CallerArgumentExpression(nameof(condition))] string? name = null)
    {
        for (var i = 0; i < 300; i++)
        {
            if (condition()) return;
            await Task.Delay(15);
        }
        throw new TimeoutException(name);
    }
}
