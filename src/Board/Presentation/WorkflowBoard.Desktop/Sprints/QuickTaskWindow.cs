using System.Globalization;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Input;
using Avalonia.Layout;
using Avalonia.Media;
using SourceObservation.Applications.Sprints;
using SprintSources.Http;
using static WorkflowBoard.Desktop.Ui;
using static WorkflowBoard.Desktop.SprintVisuals;

namespace WorkflowBoard.Desktop;

internal sealed class QuickTaskWindow : Window
{
    private readonly AzureParent _parent;
    private readonly QuickTasks _tasks;
    private readonly ComboBox _iteration;
    private readonly ComboBox _template;
    private readonly TextBox _area;
    private readonly TextBox _assign;
    private readonly StackPanel _edit;
    private readonly StackPanel _rows = Column(8);
    private readonly StackPanel _preview = Column(10);
    private readonly StackPanel _steps = Row(10);
    private readonly ScrollViewer _body = new();
    private readonly TextBlock _selected = Text("", 13, Muted, true);
    private readonly List<Func<TaskFields?>> _readers = [];
    private readonly TextBlock _message = Identify(Paragraph("", 13), "TaskMessage", "處理結果");
    private readonly Button _next = Ui.Button("預覽 Task", "primary", "TaskPreview");
    private readonly Button _apply = Ui.Button("確認建立", "primary", "TaskApply");
    private readonly Button _back = Ui.Button("返回編輯", "", "TaskBack");
    private readonly Button _close = Ui.Button("關閉", "", "TaskClose");
    private readonly Button _stop = Ui.Button("停止後續操作", "", "TaskStop");
    private CancellationTokenSource? _operation;
    private readonly Grid _root;
    private readonly bool _mock;
    private TaskPlan? _plan;
    private bool _busy, _allowClose;
    public bool AttemptedWrite { get; private set; }
    private readonly List<Func<bool>> _changed = [];
    private readonly Dictionary<string, Dictionary<string, (bool Include, string Title, string Tags,
        string Assignee, string Hours)>> _drafts = [];
    private Action? _rememberRows;
    private readonly StackPanel _discard;

    public QuickTaskWindow(SprintProfile profile, IAzureBoards source, AzureParent parent,
        Iteration[] iterations, TaskTemplate[] templates)
    {
        _parent = parent;
        _tasks = profile.Tasks(source);
        _mock = source.Scope.StartsWith("mock:", StringComparison.Ordinal);
        Title = $"快速開 Task · #{parent.Item.Id}";
        Width = 925;
        Height = 710;
        Background = Paint(Surface);
        MinWidth = 820;
        MinHeight = 520;
        WindowStartupLocation = WindowStartupLocation.CenterOwner;
        var info = _mock ? "離線模擬" : source.CanWrite ? "實際開單" : "唯讀預覽";
        var tag = _mock ? Tag(info, "#76500D", "#FFF0CE") :
            source.CanWrite ? Tag(info, "#A32E23", "#FFE6E8") : Tag(info);
        var top = Across("*,Auto", Row(12, Logo(), Text("快速開 Task", 19, "#FFFFFF", true), tag), _steps);
        var banner = new Border { Background = Paint(Night), Padding = new Thickness(21, 13), Child = top };
        var name = Text(parent.Item.Title, 18, Ink, true);
        name.TextWrapping = TextWrapping.Wrap;
        name.MaxLines = 2;
        ToolTip.SetTip(name, parent.Item.Title);
        var target = Text($"{source.Scope}    ·    父項迭代  {parent.Item.Iteration}", 13, Muted);
        ToolTip.SetTip(target, target.Text);
        var heading = Column(7, Across("Auto,10,*,10,Auto", TypeLabel(parent.Item), new Border(), name, new Border(), State(parent.Item.State)), target);
        if (iterations.All(i => !i.Current))
            heading.Children.Add(Paragraph("查無團隊當期，預設使用父項迭代。請先確認目標。", 13, "#865213"));
        var current = iterations.FirstOrDefault(i => i.Current)?.Path ?? parent.Item.Iteration;
        var currentPaths = iterations.Where(i => i.Current).Select(i => i.Path).ToHashSet();
        var choices = new[] { current, parent.Item.Iteration }.Concat(iterations.Select(i => i.Path))
            .Where(path => !string.IsNullOrWhiteSpace(path)).Distinct()
            .Select(path => new Option<string>(path, path + (currentPaths.Contains(path) ? "  ·  當期" : "")));
        _iteration = Choice(choices, "TaskIteration", "Task 迭代");
        _area = Field("Area 路徑", "TaskArea", parent.Item.Area);
        _template = Choice(templates.Select(t => new Option<TaskTemplate>(t, t.Name)), "TaskTemplate", "套用範本");
        _assign = Field("帳號或電子郵件", "AssignAll", parent.Item.AssignedTo);
        var assignAll = Ui.Button("套用至全部", "", "SetAssignee", () =>
        {
            foreach (var input in _assignees) input.Text = _assign.Text;
        });
        var options = Across("*,12,*", Label("範本", _template), new Border(),
            Label("統一指派人", Across("*,8,Auto", _assign, new Border(), assignAll)));
        var placement = Across("*,12,*", Label("迭代", _iteration), new Border(), Label("Area", _area));
        const string layout = "36,*,12,200,12,110,12,84";
        var labels = Across(layout, new Border(), Text("Task 標題", 13, Muted, true), new Border(),
            Text("指派人", 13, Muted, true), new Border(), Text("標籤", 13, Muted, true), new Border(), Text("剩餘工時", 13, Muted, true));
        var children = parent.Children.Where(t => t.Type == "Task").ToArray();
        var summary = Column(4, Text($"現有子 Task   ·   {children.Length}", 13, Muted, true));
        foreach (var item in children.Take(10))
            summary.Children.Add(Paragraph($"#{item.Id}   {item.Title}    ·    {item.State}    ·    {item.Iteration}", 13));
        if (children.Length > 10) summary.Children.Add(Paragraph("僅列前 10 張，預覽仍會比對所有子 Task。"));
        _edit = Column(12, Section(Column(10, Step("01", "範本、開單位置與指派人"), options, placement)),
            Section(Column(8, Across("*,Auto", Step("02", "勾選本次要建立的 Task"), _selected), labels, _rows)), summary);
        _preview.IsVisible = false;
        _template.SelectionChanged += (_, _) => RebuildRows();
        RebuildRows();
        _body.Content = Column(0, _edit, _preview);
        _body.Margin = new Thickness(0, 12);
        _next.Click += async (_, _) => await ExecuteAsync(false);
        _apply.Click += async (_, _) => await ExecuteAsync(true);
        _back.Click += (_, _) => Edit();
        _close.Click += (_, _) => Close();
        _discard = Row(8, Text("捨棄未送出的變更？", 13, "#A32E23"), Ui.Button("繼續編輯", "", "KeepTasks", () => _discard!.IsVisible = false),
            Ui.Button("捨棄", "", "DiscardTasks", () => { _allowClose = true; Close(); }));
        _discard.IsVisible = false;
        NavigationInput.Bind(this, () =>
        {
            if (_busy) return;
            if (_discard.IsVisible) _discard.IsVisible = false;
            else if (_back.IsVisible) Edit();
            else Close();
        });
        // Separate preview and confirmation so a double-click cannot submit the plan.
        var actions = Row(10, _close, _back, _apply);
        _message.Margin = new Thickness(12, 0);
        var footer = Column(8, _discard, Across("Auto,*,Auto", actions, _message, _next));
        var work = Down("Auto,*,Auto", heading, _body, footer);
        work.Margin = new Thickness(21, 16);
        _root = Down("Auto,*", banner, work);
        _stop.IsVisible = false;
        _stop.HorizontalAlignment = HorizontalAlignment.Right;
        _stop.Margin = new Thickness(0, 0, 23, 12);
        _stop.Click += (_, _) => { _operation?.Cancel(); _stop.IsEnabled = false; };
        Content = Down("*,Auto", _root, _stop);
        Edit();
        Closing += (_, args) =>
        {
            if (_busy) { args.Cancel = true; return; }
            if (!_allowClose && (_drafts.Count != 0 || _changed.Any(test => test()) || IterationPath != current || _area.Text != parent.Item.Area))
            { args.Cancel = true; _discard.IsVisible = true; }
        };
        KeyDown += (_, e) =>
        {
            if (!e.Handled && !_busy && e.Key == Key.Escape) { e.Handled = true; Close(); }
        };
    }

    private static Control Label(string title, Control control) => Column(5, Text(title, 13, Muted, true), control);
    private string IterationPath => ((Option<string>)_iteration.SelectedItem!).Value;
    private readonly List<TextBox> _assignees = [];

    private void ShowStep(int active)
    {
        _body.Offset = default;
        _steps.Children.Clear();
        var captions = new[] { "1  編輯", "2  預覽", "3  結果" };
        for (var i = 0; i < captions.Length; i++)
            _steps.Children.Add(active == i ? Tag(captions[i], Night, Mint) : Text(captions[i], 13, Dim));
    }

    private void RebuildRows()
    {
        _rememberRows?.Invoke();
        _rememberRows = null;
        _rows.Children.Clear();
        _readers.Clear();
        _assignees.Clear();
        _changed.Clear();
        if (_template.SelectedItem is not Option<TaskTemplate> template) return;
        _drafts.Remove(template.Value.Id, out var draft);
        var controls = new List<(string Key, CheckBox Include, TextBox Title, TextBox Tags, TextBox Person, TextBox Hours)>();
        void UpdateSelection()
        {
            var count = controls.Count(row => row.Include.IsChecked == true);
            _next.IsEnabled = count > 0;
            _selected.Text = count == 0 ? "請至少勾選一筆 Task" : $"已選 {count} / {controls.Count} 筆";
        }
        _rememberRows = () =>
        {
            if (_changed.Any(test => test()))
                _drafts[template.Value.Id] = controls.ToDictionary(c => c.Key, c =>
                    (c.Include.IsChecked == true, c.Title.Text ?? "", c.Tags.Text ?? "", c.Person.Text ?? "", c.Hours.Text ?? ""));
        };
        foreach (var task in TaskTemplates.Expand(template.Value, _parent.Item, IterationPath))
        {
            var include = Identify(new CheckBox { IsChecked = true }, "Include-" + task.Key, "建立 " + task.Title);
            var title = Field("標題", "Title-" + task.Key, task.Title);
            var tags = Field("分號分隔", "Tags-" + task.Key, task.Tags);
            var assignee = Field("未指派", "Assignee-" + task.Key, task.AssignedTo);
            _assignees.Add(assignee);
            var hours = Field("選填", "Hours-" + task.Key, task.RemainingWork?.ToString(CultureInfo.CurrentCulture));
            var originalHours = hours.Text;
            controls.Add((task.Key, include, title, tags, assignee, hours));
            if (draft != null && draft.TryGetValue(task.Key, out var saved))
            {
                include.IsChecked = saved.Include;
                title.Text = saved.Title;
                tags.Text = saved.Tags;
                assignee.Text = saved.Assignee;
                hours.Text = saved.Hours;
            }
            _changed.Add(() => title.Text != task.Title || tags.Text != task.Tags || assignee.Text != task.AssignedTo ||
                hours.Text != originalHours || include.IsChecked != true);
            void EnableFields()
            {
                title.IsEnabled = assignee.IsEnabled = tags.IsEnabled = hours.IsEnabled = include.IsChecked == true;
            }
            EnableFields();
            include.IsCheckedChanged += (_, _) => { EnableFields(); UpdateSelection(); };
            _rows.Children.Add(Across("36,*,12,200,12,110,12,84", include, title, new Border(), assignee,
                new Border(), tags, new Border(), hours));
            _readers.Add(() =>
            {
                if (include.IsChecked != true) return null;
                decimal? remaining = null;
                if (!string.IsNullOrWhiteSpace(hours.Text))
                {
                    if (!decimal.TryParse(hours.Text, NumberStyles.AllowDecimalPoint, CultureInfo.CurrentCulture, out var value))
                        throw new SprintFault("請填寫非負的剩餘工時或留空。");
                    remaining = value;
                }
                return task with { Title = title.Text ?? "", Tags = tags.Text ?? "", AssignedTo = assignee.Text ?? "",
                    Area = _area.Text ?? "", Iteration = IterationPath, RemainingWork = remaining };
            });
        }
        UpdateSelection();
    }

    private void Edit()
    {
        ShowStep(0);
        _plan = null;
        _preview.IsVisible = _apply.IsVisible = _back.IsVisible = false;
        _edit.IsVisible = _next.IsVisible = true;
        Message("預覽會略過父項下同名的 Task，包含其他迭代。");
    }

    private void Message(string text, bool error = false)
    {
        _message.Foreground = Paint(error ? "#A32E23" : Muted);
        _message.Text = text;
    }

    private async Task ExecuteAsync(bool apply)
    {
        if (_busy) return;
        _busy = true;
        _root.IsEnabled = false;
        using var operation = new CancellationTokenSource();
        _operation = operation;
        _stop.IsVisible = _stop.IsEnabled = true;
        _discard.IsVisible = false;
        try
        {
            if (!apply)
            {
                var fields = _readers.Select(f => f()).OfType<TaskFields>().ToArray();
                Message("正在核對父項與子 Task…");
                var plan = await Task.Run(() => _tasks.PreviewAsync(_parent.Item.Id, fields, operation.Token));
                if (plan.Parent != _parent.Item) throw new SprintFault("父項已更新，請關閉後重新查單。");
                ShowPlan(plan);
            }
            else if (_plan is { CanWrite: true } confirmed)
            {
                AttemptedWrite = true;
                _apply.IsVisible = false;
                Message("正在檢查欄位並逐筆建立，請勿重複送出…");
                var result = await Task.Run(() => _tasks.ApplyAsync(confirmed.Parent.Id,
                    confirmed.Tasks.Select(t => t.Fields).ToArray(), confirmed.Confirmation, operation.Token));
                ShowResults(result);
            }
        }
        catch (Exception e)
        {
            Message(e is SprintFault ? e.Message : "無法確認結果，請先重讀父項並核對子 Task。", true);
        }
        finally { _operation = null; _stop.IsVisible = _busy = false; _root.IsEnabled = true; }
    }

    private void ShowPlan(TaskPlan plan)
    {
        ShowStep(1);
        _plan = plan;
        _edit.IsVisible = _next.IsVisible = false;
        _preview.IsVisible = _back.IsVisible = true;
        _preview.Children.Clear();
        var count = plan.Tasks.Count(t => t.ExistingId == null && !t.NeedsReview);
        var pending = plan.Tasks.Count(t => t.NeedsReview);
        _preview.Children.Add(Text($"開單預覽   ·   新增 {count} 張，略過 {plan.Tasks.Length - count - pending} 張" +
            (pending > 0 ? $"，待核對 {pending} 張" : ""), 17, bold: true));
        foreach (var row in plan.Tasks)
        {
            var t = row.Fields;
            var reason = row.NeedsReview ? "待核對" : row.ExistingId == null ? "將新增" : $"略過  #{row.ExistingId}";
            var badge = row.NeedsReview ? Tag(reason, "#A32E23", "#FFE6E8") :
                row.ExistingId != null ? Tag(reason, Muted, "#E5EBF2") : Tag(reason);
            var title = Paragraph(t.Title, 16, Ink);
            title.FontWeight = FontWeight.SemiBold;
            var line = Column(8, Across("120,*", badge, title),
                Paragraph($"指派給  {(t.AssignedTo == "" ? "未指派" : t.AssignedTo)}    ·    標籤  {t.Tags}    ·    剩餘工時  {t.RemainingWork?.ToString() ?? "—"}"),
                Paragraph($"迭代  {t.Iteration}    ·    Area  {t.Area}"));
            if (t.Activity != null) line.Children.Add(Paragraph("Activity  " + t.Activity));
            if (t.Description != null) line.Children.Add(Paragraph(t.Description));
            if (row.NeedsReview && plan.CanWrite)
                line.Children.Add(Ui.Button("我已在來源確認未建立", "", "Resolve-" + t.Key, async () =>
                {
                    var verify = new EditDialog("解除此 Task 的重送限制？", "確認未建立");
                    verify.Add(Paragraph($"請先確認 #{plan.Parent.Id} 的所有子項，包括其他迭代。只在確認「{t.Title}」沒有建立時解除。這個動作不會開單。"));
                    verify.Submit = async () =>
                    {
                        await Task.Run(() => _tasks.ConfirmAbsentAsync(plan, t.Key));
                        return null;
                    };
                    if (await verify.ShowDialog<bool>(this)) await ExecuteAsync(false);
                }));
            _preview.Children.Add(Card(line));
        }
        _apply.Content = $"確認建立 {count} 張 Task";
        Identify(_apply, "TaskApply", $"確認建立 {count} 張 Task");
        _apply.IsVisible = count > 0 && plan.CanWrite && pending == 0;
        Message(!plan.CanWrite ? "目前為唯讀，僅供預覽。" : pending > 0 ? "上次結果不明，請先核對 Azure DevOps 的子項。" :
            count == 0 ? "這些 Task 都已存在。" :
            _mock ? "只會變更本機模擬資料。" : "確認後會在 Azure DevOps 實際建立子項，無法整批撤回。");
    }

    private void ShowResults(TaskResult[] results)
    {
        ShowStep(2);
        _preview.Children.Clear();
        _preview.Children.Add(Text($"#{_parent.Item.Id}   ·   開單結果", 18, bold: true));
        var failed = results.Any(r => r.Status is not ("created" or "existing"));
        foreach (var row in results)
        {
            var label = row.Status switch
            {
                "created" => $"已建立 #{row.Id}", "existing" => $"已存在 #{row.Id}", "unknown" => "結果不明",
                "rejected" => "建立遭拒", _ => "尚未送出"
            };
            var status = row.Status is "created" or "existing" ? Tag(label) : Tag(label, "#A32E23", "#FFE6E8");
            var detail = Column(6, Across("Auto,12,*", status, new Border(), Paragraph(row.Title, 16, Ink)));
            if (!string.IsNullOrEmpty(row.Message)) detail.Children.Add(Paragraph(row.Message));
            _preview.Children.Add(Section(detail));
        }
        _back.IsVisible = failed;
        _allowClose = !failed;
        Message(failed ? "請先核對子項，再預覽缺少的 Task。結果不明時不會自動重送。" :
            $"已建立 {results.Count(r => r.Status == "created")} 張 Task。關閉後重新讀取看板。", failed);
    }
}
