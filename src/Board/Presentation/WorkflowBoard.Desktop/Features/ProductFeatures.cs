using Avalonia;
using Avalonia.Automation;
using Avalonia.Controls;
using Avalonia.Controls.Primitives;
using Avalonia.Layout;
using Avalonia.LogicalTree;
using Avalonia.Media;
using System.Globalization;
using System.Text.Json;
using System.Text.Json.Nodes;
using WorkflowCollaboration.Domains;
using WorkRecords.Domains;

namespace WorkflowBoard.Desktop;

public static class ProductFeatures
{
    public static Control Create(string section, DesktopWorkspace workspace, Guid productId, Action<string, bool> notify) =>
        section switch
        {
            "workflow" => new WorkflowPage(workspace, productId, notify),
            "delivery" => new DeliveryPage(workspace, productId, notify),
            "records" => new RecordsPage(workspace, productId, notify),
            _ => throw new ArgumentOutOfRangeException(nameof(section))
        };
}

// Each page belongs to a single window and product. Discard late reads after navigation.
internal abstract class FeaturePage : UserControl
{
    private static readonly IBrush Ink = Ui.Paint(Ui.Ink);
    private readonly Action<string, bool> _notify;
    private readonly ScrollViewer _scroll = new() { HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled };
    private readonly StackPanel _body = new() { Spacing = 14, Margin = new Thickness(2, 2, 12, 20) };
    private readonly TextBlock _status = Note("");
    private readonly List<(Control Section, Func<bool> Changed)> _drafts = [];
    private bool _active;
    private bool _busy;

    protected FeaturePage(DesktopWorkspace workspace, Guid productId, Action<string, bool> notify)
    {
        Workspace = workspace;
        Product = productId;
        _notify = notify;
        HorizontalContentAlignment = HorizontalAlignment.Stretch;
        VerticalContentAlignment = VerticalAlignment.Stretch;
        _scroll.Content = _body;
        var header = new Grid { ColumnDefinitions = new("*,Auto"), Margin = new Thickness(2, 0, 12, 10) };
        _status.VerticalAlignment = VerticalAlignment.Center;
        var reload = ActionButton("重新讀取", ReloadAsync);
        Grid.SetColumn(reload, 1);
        header.Children.Add(_status);
        header.Children.Add(reload);
        DockPanel.SetDock(header, Dock.Top);
        Content = new DockPanel { Children = { header, _scroll } };
        Loaded += async (_, _) =>
        {
            _active = true;
            await RunAsync(ReloadAsync);
        };
        Unloaded += (_, _) => _active = false;
    }

    protected DesktopWorkspace Workspace { get; }
    protected Guid Product { get; }
    public bool HasUnsavedInput => _drafts.Any(input => input.Changed());
    public bool IsSubmitting { get; private set; }
    protected abstract Task ReloadAsync();

    protected void Show(string status, params Control[] sections)
    {
        if (!_active) return;
        _status.Text = status;
        _body.Children.Clear();
        _drafts.Clear();
        foreach (var section in sections)
        {
            _body.Children.Add(section);
            TrackEdits(section);
        }
        _scroll.Offset = default;
    }

    private void TrackEdits(Control section)
    {
        foreach (var input in section.GetLogicalDescendants())
        {
            if (input is TextBox { IsReadOnly: false } text && !text.Classes.Contains("view-filter"))
            {
                var initial = text.Text ?? "";
                _drafts.Add((section, () => (text.Text ?? "") != initial));
            }
            else if (input is CheckBox check)
            {
                var initial = check.IsChecked;
                _drafts.Add((section, () => check.IsChecked != initial));
            }
            else if (input is ListBox list)
                _drafts.Add((section, () => list.SelectedIndex >= 0));
            else if (input is ComboBox choice && choice.Classes.Contains("edit-value"))
            {
                var initial = choice.SelectedIndex;
                _drafts.Add((section, () => choice.SelectedIndex != initial));
            }
        }
    }

    protected async Task SaveAsync(FeatureCommand command, Action? onSuccess = null)
    {
        RecoveryResult result;
        IsSubmitting = true;
        try
        {
            if ((await Workspace.PendingAsync()).Count > 0)
                throw new FormError("上次操作的結果尚未確認。請先使用「核對操作」查詢原回條。");
            result = await command.SubmitAsync(Workspace, Product);
        }
        finally { IsSubmitting = false; }
        if (!_active) return;
        if (result.Accepted is not true)
        {
            _notify(result.Accepted == false ? Explain(result.Error) : "結果待確認，請先核對操作回條。", true);
            return;
        }
        // Once committed, never re-enable the old form if reloading fails.
        onSuccess?.Invoke();
        Show("已儲存", Card(Title("正在重新讀取"), Note("若讀取中斷，請重新讀取，無需重複送出。")));
        _notify($"{command.Description}成功  ·  修訂 {result.Revision}", false);
        await ReloadAsync();
    }

    private async Task RunAsync(Func<Task> work)
    {
        if (!_active || _busy) return;
        try
        {
            _busy = true;
            IsEnabled = false;
            await work();
        }
        catch (Exception ex)
        {
            if (!_active) return;
            var message = ex switch
            {
                CollaborationFault fault => Explain(fault.Code),
                WorkRecordFault fault => Explain(fault.Message),
                FormError form => form.Message,
                _ => "無法完成操作，請確認本機資料空間與待確認操作後再重新讀取。"
            };
            _notify(message, true);
            if (_body.Children.Count == 0) Show("讀取未完成", Card(Title("資料未載入"), Note(message)));
        }
        finally
        {
            _busy = false;
            IsEnabled = true;
        }
    }

    private static string Explain(string? code) => code switch
    {
        "revision_conflict" or "snapshot_expired" or "definition_conflict" =>
            "資料已由其他視窗更新。請保留要修改的內容，重新讀取後再確認。",
        "pbi_version_conflict" or "pbi_not_found" => "所選需求已更新或不存在，請重新讀取再選取。",
        "pbi_already_linked" => "這項需求已連結至工作流。",
        "pbi_not_linked" => "這項需求已解除關聯，請重新讀取。",
        "invalid_catalog" => "請確認觀察資料的識別、編號、版本與日期。",
        "invalid_command" or "invalid_fields" or "missing_field" => "請確認必要欄位、文字長度與命令格式。",
        "invalid_delivery_scope" => "請選取 1 至 30 張原生卡並填寫成果。",
        "exact_artifact_required" => "請填確切版本，不可使用 latest、main 或 HEAD。",
        "invalid_delivery_text" => "請填寫交付資料並確認文字長度。",
        "conflicting_environment_observation" => "同一時間已登錄不同版本，請核對原始資料。",
        "delivery_policy_mismatch" => "受領人或證據類型與目前交付政策不一致。",
        "primary_environment_in_use" => "請先至交付政策變更主要環境，再停用這個環境。",
        "environment_retired" => "此環境已停用，請選擇使用中的環境。",
        "invalid_time" or "invalid_occurrence_time" => "請確認記錄的日期與時間。",
        "no_ready_task" => "請先建立工作計畫與可認領的任務。",
        "incomplete_tasks" or "incomplete_requirements" => "請先完成計畫中的必要任務。",
        "unmet_dependencies" => "前置步驟尚未完成。",
        "invalid_log" => "請輸入不超過 32,000 UTF-8 位元組的日誌。",
        "document_too_large" or "command_too_large" or "limit_exceeded" => "內容超過上限，請縮短後再試。",
        _ => "操作未完成，請核對目前狀態。" + (code is null ? "" : $"（{code}）")
    };

    protected sealed class FormError(string message) : Exception(message);

    protected static string Required(TextBox box, string name) =>
        string.IsNullOrWhiteSpace(box.Text) ? throw new FormError($"請填寫{name}。") : box.Text.Trim();

    protected static TextBlock Title(string text) => new()
    {
        Text = text, FontSize = 17, FontWeight = FontWeight.SemiBold, Foreground = Ink, TextWrapping = TextWrapping.Wrap
    };

    protected static TextBlock Note(string text) => Ui.Paragraph(text, 13);

    protected static TextBlock Body(string text) => Ui.Paragraph(text, 14, Ui.Ink);

    protected static TextBox Input(string hint = "", string? value = null, int lines = 1) => new()
    {
        PlaceholderText = hint, Text = value ?? "", AcceptsReturn = lines > 1, MinHeight = lines == 1 ? 34 : lines * 22 + 20,
        MaxHeight = lines == 1 ? 44 : 340, TextWrapping = lines > 1 ? TextWrapping.Wrap : TextWrapping.NoWrap
    };

    protected static StackPanel Field(string label, Control input)
    {
        AutomationProperties.SetName(input, label);
        return new StackPanel
        {
            Spacing = 4,
            Children = { new Label { Content = label, Target = input, Foreground = Ink, Padding = default }, input }
        };
    }

    protected static Control Pair(Control first, Control second)
    {
        var grid = new Grid { ColumnDefinitions = new("*,*"), ColumnSpacing = 12 };
        Grid.SetColumn(second, 1);
        grid.Children.Add(first);
        grid.Children.Add(second);
        return grid;
    }

    protected static WrapPanel Row(params Control[] elements)
    {
        var panel = new WrapPanel();
        foreach (var element in elements)
        {
            element.Margin = new Thickness(0, 0, 8, 5);
            panel.Children.Add(element);
        }
        return panel;
    }

    protected static StackPanel Stack(params Control[] elements) => Ui.Column(10, elements);

    protected static Border Card(params Control[] elements) => Ui.Card(Stack(elements));

    protected Button ActionButton(string text, Func<Task> callback, bool primary = false, bool navigate = false)
    {
        var button = Ui.Button(text, primary ? "primary" : "");
        button.Click += async (_, _) => await RunAsync(async () =>
        {
            var leavesDraft = _drafts.Any(draft => draft.Changed() &&
                (navigate || !button.GetLogicalAncestors().Contains(draft.Section)));
            if (leavesDraft)
            {
                if (TopLevel.GetTopLevel(this) is not Window owner) return;
                var dialog = new EditDialog("捨棄尚未儲存的內容？", "捨棄變更");
                dialog.Add(Body("繼續操作會清除其他尚未儲存的輸入。選擇取消可繼續編輯。"));
                if (!await dialog.ShowDialog<bool>(owner)) return;
            }
            await callback();
        });
        return button;
    }

    protected Button ButtonFor(string text, Action callback, bool primary = false) =>
        ActionButton(text, () => { callback(); return Task.CompletedTask; }, primary, navigate: true);

    protected Button Navigate(string text, Func<Task> callback) => ActionButton(text, callback, navigate: true);

    protected static ComboBox ValueChoice<T>(IReadOnlyList<T> options, int selected = 0)
    {
        var choice = Choice(options, selected);
        choice.Classes.Add("edit-value");
        return choice;
    }

    protected static ComboBox Choice<T>(IReadOnlyList<T> options, int selected = 0) => new()
    {
        ItemsSource = options, SelectedIndex = options.Count == 0 ? -1 : Math.Clamp(selected, 0, options.Count - 1),
        HorizontalAlignment = HorizontalAlignment.Stretch, MinWidth = 0, MaxDropDownHeight = 320
    };

    protected static ListBox Multiple<T>(IReadOnlyList<T> options) => new()
    {
        ItemsSource = options, SelectionMode = SelectionMode.Multiple | SelectionMode.Toggle,
        MaxHeight = 192, MinHeight = 48
    };

    protected static T[] Selected<T>(ListBox list, bool optional = false)
    {
        var selected = list.SelectedItems?.OfType<T>().ToArray() ?? [];
        if (selected.Length > 30 || (!optional && selected.Length == 0))
            throw new FormError("請選取 1 至 30 項，按一下即可選取或取消。");
        return selected;
    }

    protected static long RevisionOf(JsonObject item) => item["revision"]!.Deserialize<long>();
    protected static string NewId() => Guid.NewGuid().ToString("N");

    protected static string Short(string id) => id[..Math.Min(8, id.Length)];

    protected static string LocalTime(string? timestamp) =>
        DateTimeOffset.TryParse(timestamp, CultureInfo.InvariantCulture, DateTimeStyles.AssumeUniversal, out var date)
            ? date.ToLocalTime().ToString("yyyy/MM/dd HH:mm", CultureInfo.InvariantCulture) : "時間未知";

    protected static string UtcNow() => DateTime.UtcNow.ToString("yyyy-MM-dd'T'HH:mm:ss.fff'Z'", CultureInfo.InvariantCulture);

    protected static string Status(string? value) => value switch
    {
        "draft" => "草案", "active" or "in_progress" => "進行中", "paused" => "暫停", "cancelled" => "已取消",
        "completed" => "已完成", "pending" => "待處理", "deferred" => "已延期", "blocked" => "受阻",
        _ => value ?? "未提供"
    };
}
