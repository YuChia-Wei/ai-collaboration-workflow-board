using Avalonia.Controls;
using Avalonia.Interactivity;
using Microsoft.Data.Sqlite;
using ProductBacklog.Domains;
using ProductRegistry.Applications;
using Xunit;

namespace WorkflowBoard.Desktop.Tests;

public sealed partial class DesktopJourneyTests
{
    // Run on the same Avalonia dispatcher as the main-window journey.
    private static async Task ExerciseSprintScheduleAsync()
    {
        var directory = Directory.CreateTempSubdirectory("desktop-sprint-");
        var window = new Window { Width = 636, Height = 660 };
        var messages = new List<string>();
        var product = Guid.NewGuid();
        var opened = Guid.Empty;
        try
        {
            using var workspace = DesktopWorkspace.Open(directory.FullName);
            var create = new ProductChange(product, Guid.NewGuid(), 0, "預約", RegistrationAction.Create);
            Assert.True((await workspace.ChangeProductAsync(create)).Accepted);

            async Task Mount()
            {
                var snapshot = await workspace.ReadAsync(product);
                window.Content = SprintPage.Create(snapshot, async command =>
                {
                    var receipt = await workspace.ExecuteAsync(product, Guid.NewGuid(),
                        snapshot.Backlog.CalendarRevision, command);
                    if (receipt.Accepted) await Mount();
                    return receipt.Accepted;
                }, id => opened = id, (message, _) => messages.Add(message));
            }

            await Mount();
            window.Show();
            await Until(() => Find<Button>(window, "NewSprint") is not null);
            WhenClickingSprintControl(window, "NewSprint");
            await Until(() => Find<TextBox>(window, "SprintName") is not null);
            Assert.False(Assert.IsType<SprintPage>(window.Content).HasUnsavedInput);
            Widget<TextBox>(window, "SprintName").Text = "年度 08";
            Assert.True(Assert.IsType<SprintPage>(window.Content).HasUnsavedInput);
            Widget<CalendarDatePicker>(window, "SprintStart").SelectedDate = new DateTime(2026, 12, 28);
            Widget<ComboBox>(window, "SprintCount").SelectedIndex = 2;
            Assert.Empty((await workspace.ReadAsync(product)).Backlog.Sprints);
            await Until(() => Find<Button>(window, "SaveSprint")?.IsEffectivelyEnabled == true);
            WhenClickingSprintControl(window, "SaveSprint");
            await Until(() => Find<ComboBox>(window, "SprintSelection")?.ItemCount == 4);
            var plan = (await workspace.ReadAsync(product)).Backlog;
            Assert.Equal(new[] { "年度 08", "年度 09", "年度 10" }, plan.Sprints.Select(period => period.Name).ToArray());
            Assert.Equal(new DateOnly(2027, 1, 10), plan.Sprints[0].EndDate);
            Assert.Equal(1, plan.CalendarRevision);

            WhenClickingSprintControl(window, "NewSprint");
            await Until(() => Find<TextBox>(window, "SprintName") is not null);
            Widget<TextBox>(window, "SprintName").Text = "重疊期間";
            Widget<CalendarDatePicker>(window, "SprintStart").SelectedDate = new DateTime(2027, 1, 10);
            await Until(() => Find<TextBlock>(window, "SprintHint")?.Text?.Contains("年度 08") == true);
            Assert.False(Widget<Button>(window, "SaveSprint").IsEffectivelyEnabled);
            Assert.Contains("年度 08", Widget<TextBlock>(window, "SprintHint").Text);
            Widget<ComboBox>(window, "SprintWeekday").SelectedIndex = 2;
            Assert.Equal(new DateTime(2027, 1, 13), Widget<CalendarDatePicker>(window, "SprintStart").SelectedDate);
            WhenClickingSprintControl(window, "CancelSprint");
            Assert.False(Assert.IsType<SprintPage>(window.Content).HasUnsavedInput);

            var epic = new CreateBacklogItem(Guid.NewGuid(), "Epic", "預約提醒", SprintId: plan.Sprints[1].Id);
            Assert.True((await workspace.ExecuteAsync(product, Guid.NewGuid(), 0, epic)).Accepted);
            await Mount();
            await Until(() => Find<ComboBox>(window, "SprintSelection") is not null);
            Widget<ComboBox>(window, "SprintSelection").SelectedIndex = 2;
            await Until(() => Find<Button>(window, "SprintCard-" + epic.ItemId.ToString("N")) is not null);
            WhenClickingSprintControl(window, "SprintCard-" + epic.ItemId.ToString("N"));
            Assert.Equal(epic.ItemId, opened);
            WhenClickingSprintControl(window, "AdjustSprint");
            await Until(() => Find<ComboBox>(window, "SprintScope") is not null);
            Widget<ComboBox>(window, "SprintWeeks").SelectedIndex = 0;
            Assert.Equal(0, Widget<ComboBox>(window, "SprintScope").SelectedIndex);
            WhenClickingSprintControl(window, "SaveSprint");
            await Until(() => Find<Button>(window, "NewSprint") is not null);
            var adjusted = (await workspace.ReadAsync(product)).Backlog;
            Assert.Equal(new DateOnly(2027, 1, 17), adjusted.Sprints[1].EndDate);
            Assert.Equal(plan.Sprints[2].StartDate, adjusted.Sprints[2].StartDate);
            Assert.Equal(plan.Sprints[1].Id, Assert.Single(adjusted.Items).SprintId!.Value);
            Assert.Equal(1, adjusted.Revision);
            Assert.Equal(2, adjusted.CalendarRevision);

            WhenClickingSprintControl(window, "SprintDefaults");
            await Until(() => Find<ComboBox>(window, "SprintWeeks") is not null);
            Widget<ComboBox>(window, "SprintWeeks").SelectedIndex = 2;
            Assert.True(Assert.IsType<SprintPage>(window.Content).HasUnsavedInput);
            Widget<ComboBox>(window, "SprintWeeks").SelectedIndex = 1;
            Assert.False(Assert.IsType<SprintPage>(window.Content).HasUnsavedInput);
            Widget<ComboBox>(window, "SprintWeeks").SelectedIndex = 2;
            Widget<ComboBox>(window, "SprintWeekday").SelectedIndex = 2;
            WhenClickingSprintControl(window, "SaveSprint");
            await Until(() => Find<Button>(window, "NewSprint") is not null);
            var defaults = (await workspace.ReadAsync(product)).Backlog;
            Assert.Equal(3, defaults.SprintSettings.DurationWeeks);
            Assert.Equal(3, defaults.SprintSettings.StartWeekday);
            Assert.Equal(3, defaults.CalendarRevision);
            Assert.Equal(adjusted.Sprints.ToArray(), defaults.Sprints.ToArray());

            Widget<ComboBox>(window, "SprintSelection").SelectedIndex = 2;
            WhenClickingSprintControl(window, "AdjustSprint");
            await Until(() => Find<ComboBox>(window, "SprintScope") is not null);
            Widget<ComboBox>(window, "SprintWeekday").SelectedIndex = 2;
            Widget<ComboBox>(window, "SprintWeeks").SelectedIndex = 1;
            Assert.False(Widget<Button>(window, "SaveSprint").IsEffectivelyEnabled);
            Widget<ComboBox>(window, "SprintScope").SelectedIndex = 1;
            WhenClickingSprintControl(window, "SaveSprint");
            await Until(() => Find<Button>(window, "NewSprint") is not null);
            var shifted = (await workspace.ReadAsync(product)).Backlog;
            Assert.Equal(4, shifted.CalendarRevision);
            Assert.Equal(2, shifted.SprintSettings.DurationWeeks);
            Assert.Equal(new DateOnly(2027, 1, 13), shifted.Sprints[1].StartDate);
            Assert.Equal(new DateOnly(2027, 1, 27), shifted.Sprints[2].StartDate);
            Assert.Equal(plan.Sprints[1].Id, Assert.Single(shifted.Items).SprintId!.Value);
            Assert.Equal(1, shifted.Revision);

            WhenClickingSprintControl(window, "NewSprint");
            await Until(() => Find<Button>(window, "ContinueSprint") is not null);
            WhenClickingSprintControl(window, "ContinueSprint");
            Assert.Equal(new DateTime(2027, 2, 10), Widget<CalendarDatePicker>(window, "SprintStart").SelectedDate);
            Widget<TextBox>(window, "SprintName").Text = "預約";
            Widget<ComboBox>(window, "SprintWeeks").SelectedIndex = 0;
            Widget<ComboBox>(window, "SprintCount").SelectedIndex = 1;
            var setDefault = Widget<CheckBox>(window, "SprintSetDefault");
            Assert.True(setDefault.IsVisible);
            Assert.False(setDefault.IsChecked);
            setDefault.IsChecked = true;
            WhenClickingSprintControl(window, "SaveSprint");
            await Until(() => Find<ComboBox>(window, "SprintSelection")?.ItemCount == 6);
            var final = (await workspace.ReadAsync(product)).Backlog;
            Assert.Equal(5, final.CalendarRevision);
            Assert.Equal(1, final.SprintSettings.DurationWeeks);
            Assert.Equal("預約 2", final.Sprints[4].Name);
            Assert.Equal(new DateOnly(2027, 2, 23), final.Sprints[4].EndDate);
            Assert.Empty(messages);
            await ExerciseSprintDraftNavigationAsync(workspace, product);
        }
        finally
        {
            window.Close();
            using var connection = new SqliteConnection("Data Source=" + Path.Combine(directory.FullName, "workflow-board.sqlite"));
            SqliteConnection.ClearPool(connection);
            directory.Delete(true);
        }
    }

    private static async Task ExerciseSprintDraftNavigationAsync(DesktopWorkspace workspace, Guid product)
    {
        var host = new MainWindow(workspace);
        try
        {
            host.Show();
            await Until(() => Find<Button>(host, "AddItem")?.IsEffectivelyEnabled == true);
            Click(host, "Tab-sprints");
            await Until(() => Find<Button>(host, "NewSprint") is not null);
            Click(host, "NewSprint");
            await Until(() => Find<TextBox>(host, "SprintName") is not null);
            Widget<TextBox>(host, "SprintName").Text = "未送出的排程";
            Click(host, "Tab-backlog");
            await Until(() => host.OwnedWindows.Count == 1);
            Click(host.OwnedWindows.Single(), "Cancel");
            await Until(() => host.OwnedWindows.Count == 0);
            Assert.Equal("未送出的排程", Widget<TextBox>(host, "SprintName").Text);
            Click(host, "Tab-backlog");
            await Until(() => host.OwnedWindows.Count == 1);
            Click(host.OwnedWindows.Single(), "Save");
            await Until(() => Find<ListBox>(host, "BacklogList") is not null);
            Assert.Equal(5, (await workspace.ReadAsync(product)).Backlog.CalendarRevision);
            Assert.Empty(await workspace.PendingAsync());
        }
        finally { host.Close(); }
    }

    private static void WhenClickingSprintControl(Window window, string id)
    {
        var button = Widget<Button>(window, id);
        Assert.True(button.IsEffectivelyEnabled, id);
        button.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
    }
}
