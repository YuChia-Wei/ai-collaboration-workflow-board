using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.Primitives;
using Avalonia.Input;
using Avalonia.Layout;
using Avalonia.Media;
using SourceObservation.Applications.Sprints;
using SprintSources.Http;
using static WorkflowBoard.Desktop.Ui;

namespace WorkflowBoard.Desktop;

internal sealed partial class ExternalSprintWindow : Window
{
    private readonly SprintProfile _profile;
    private readonly CancellationTokenSource _lifetime = new();
    private readonly Button _azure = Ui.Button("Azure DevOps", "tab", "AzureTab");
    private readonly Button _github = Ui.Button("GitHub Issues / Projects", "tab", "GitHubTab");
    private readonly Button _templates = Ui.Button("Task 範本", "", "EditTemplates");
    private readonly Button _signOut = Ui.Button("清除本次 PAT", "link", "ClearSprintPat");
    private readonly TextBlock _status = Identify(Paragraph("", 13), "SprintStatus", "來源狀態");
    private readonly StackPanel _filters = Column(8);
    private readonly StackPanel _board = Column(12);
    private readonly ScrollViewer _scroll = new() { HorizontalScrollBarVisibility = ScrollBarVisibility.Auto };
    private readonly Grid _content;
    private readonly TextBlock _scope = Text("", 13, Muted);
    private readonly StackPanel _mode = Row(8);
    private bool _git, _busy;
    private const string PortfolioId = "portfolio", PortfolioLabel = "跨迭代 Epic / Feature";
    private readonly WorkItemFilters _criteria = new();
    private string? _iteration;
    private string _calendar = "";
    private AzureChoice[]? _calendars;
    private AzureSettings? _active;
    private Iteration[] _iterations = [];
    private IAzureBoards? _source;
    private readonly TextBox _search = Field("搜尋標題、單號、狀態或標籤", "RemoteSearch");
    private readonly TextBox _number = Field("工作項目單號", "ParentNumber");

    public ExternalSprintWindow(SprintProfile profile)
    {
        _profile = profile;
        Title = "外部 Sprint 看板 · Workflow Board";
        Width = 1180;
        Height = 780;
        MinWidth = 940;
        MinHeight = 560;
        WindowStartupLocation = WindowStartupLocation.CenterOwner;
        var refresh = Ui.Button("重新整理", "", "ReloadSprints", () => _ = LoadAsync());
        var settings = Ui.Button("連線設定", "", "ConnectionSettings", () => _ = ConfigureAsync());
        var diagnostics = Identify(new CheckBox { Content = "診斷紀錄" }, "SprintDiagnostics", "診斷紀錄");
        ToolTip.SetTip(diagnostics, "只記錄操作、耗時及狀態，關閉看板即停止。\n" + profile.Log.FilePath);
        diagnostics.IsCheckedChanged += (_, _) =>
        {
            profile.Log.Enabled = diagnostics.IsChecked == true;
            Status(profile.Log.Enabled ? "已啟用診斷，請重現問題。紀錄位置  " + profile.Log.FilePath : "已停止診斷紀錄。");
        };
        var heading = Across("*,Auto", Row(14, Text("外部 Sprint 看板", 23, bold: true), _mode),
            Row(8, diagnostics, _templates, settings, refresh));
        var done = Ui.Button("關閉看板", "link", "CloseSprintWindow", Close);
        var nav = new Border { Padding = new Thickness(24, 18, 24, 0), Background = Brushes.White,
            BorderBrush = Paint(Line), BorderThickness = new Thickness(0, 0, 0, 1),
            Child = Column(10, heading, _scope, Across("*,Auto", Row(6, _azure, _github), Row(6, _signOut, done))) };
        _signOut.Click += async (_, _) =>
        {
            _profile.ClearSession(_git);
            await LoadAsync();
            Status("已清除本次 PAT，請在連線設定重新登入。");
        };
        _scroll.Content = _board;
        _scroll.Margin = new Thickness(24, 0, 22, 10);
        _filters.Margin = new Thickness(24, 18, 24, 14);
        _status.Margin = new Thickness(24, 5, 24, 15);
        Content = _content = Down("Auto,Auto,*,Auto", nav, _filters, _scroll, _status);
        _azure.Click += async (_, _) => { _git = false; await LoadAsync(); };
        _github.Click += async (_, _) => { _git = true; await LoadAsync(); };
        _templates.Click += async (_, _) => await EditTemplatesAsync();
        _number.KeyDown += (_, e) =>
        {
            if (e.Key == Key.Enter) { e.Handled = true; _ = ByNumberAsync(); }
        };
        KeyDown += (_, e) =>
        {
            if (e.Handled || _busy) return;
            if (e.Key == Key.F5) { e.Handled = true; _ = LoadAsync(); }
            if (e.Key == Key.Escape) Close();
        };
        Opened += async (_, _) => await LoadAsync();
        Closing += (_, e) => { if (OwnedWindows.Count > 0) e.Cancel = true; };
        Closed += (_, _) => _lifetime.Cancel();
    }

    private void Status(string message, bool error = false)
    {
        _status.Foreground = Paint(error ? "#A32E23" : Muted);
        _status.Text = message + (_profile.Log.WriteFailed ? "   ·   無法寫入診斷紀錄" : "");
    }

    private async Task RunAsync(Func<Task> operation)
    {
        if (_busy) return;
        _busy = true;
        _content.IsEnabled = false;
        try { await operation(); }
        catch (Exception e) { Status(e is SprintFault ? e.Message : "無法讀取資料。請檢查連線與本機資料夾權限。", true); }
        finally { _busy = false; _content.IsEnabled = true; }
    }

    private Task LoadAsync() => RunAsync(async () =>
    {
        _azure.Classes.Set("current", !_git);
        _github.Classes.Set("current", _git);
        _templates.IsVisible = !_git;
        _signOut.IsVisible = _profile.HasSession(_git);
        _search.TextChanged -= _onSearch;
        _onSearch = null;
        if (_filters.Children.FirstOrDefault() is Grid previous) previous.Children.Clear();
        _filters.Children.Clear();
        _board.Children.Clear();
        _mode.Children.Clear();
        _scope.Text = "";
        _scroll.Offset = default;
        _source = null;
        Status("正在讀取來源…");
        var mode = _git ? _profile.GitHub.Mode : _profile.Azure.Mode;
        _mode.Children.Add(mode switch
        {
            "Mock" => Tag("離線模擬", "#76500D", "#FFF0CE"),
            "Write" => Tag("實際連線 · 允許開單", "#922D21", "#FFE4DF"),
            _ => Tag("實際連線 · 唯讀")
        });
        if (_git)
        {
            var source = _profile.OpenGitHub();
            var data = await Task.Run(() => source.ReadAsync(_lifetime.Token));
            ShowGitHub(data);
            return;
        }
        var settings = _profile.Azure;
        if (_active != settings)
        {
            _active = settings;
            _calendar = "";
            _calendars = null;
            _iteration = null;
            _criteria.Clear();
            _number.Text = _search.Text = "";
        }
        _source = _profile.OpenAzure(_calendar);
        _scope.Text = mode == "Mock" ? "澄河   /   預約服務   ·   範例 #90 Epic、#91 Feature、#101 Story、#102 Bug   ·   資料只儲存在本機"
            : $"{settings.Collection}   /   {settings.Project}   ·   REST {settings.Version}";
        ToolTip.SetTip(_scope, _scope.Text);
        _iterations = [];
        string? iterationError = null;
        try { _iterations = await Task.Run(() => _source.IterationsAsync(_lifetime.Token)); }
        catch (SprintFault error) { iterationError = error.Message; }
        var portfolio = _iteration == PortfolioId;
        var current = portfolio ? null : _iterations.FirstOrDefault(i => i.Id == _iteration) ??
            _iterations.FirstOrDefault(i => i.Current);
        _iteration = portfolio ? PortfolioId : current?.Id;
        var options = _iterations.Select(i => new Option<string>(i.Id,
            (i.Path.Length == 0 ? i.Name : i.Path) + (i.Current ? "   ·   當期" : "")))
            .Append(new(PortfolioId, PortfolioLabel)).ToArray();
        var select = Choice(options, "RemoteIteration", "迭代");
        select.PlaceholderText = "選擇迭代";
        select.SelectedIndex = Array.FindIndex(options, i => i.Value == _iteration);
        select.SelectionChanged += async (_, _) =>
        {
            if (_busy || select.SelectedItem is not Option<string> next || next.Value == _iteration) return;
            if (portfolio || next.Value == PortfolioId)
            {
                _criteria.Clear();
                _search.Text = "";
            }
            _iteration = next.Value;
            await LoadAsync();
        };
        var byId = Ui.Button("查單", "", "FindParent", () => _ = ByNumberAsync());
        var calendar = new Border();
        if (mode != "Mock")
        {
            calendar.Width = 148;
            calendar.Margin = new Thickness(0, 0, 10, 0);
            calendar.Child = CalendarPicker();
        }
        _filters.Children.Add(Across("Auto,220,10,*,14,135,8,Auto", calendar, select, new Border(), _search, new Border(), _number, new Border(), byId));
        if (portfolio)
        {
            ShowAzure(null, await Task.Run(() => _source.PortfolioAsync(_lifetime.Token)));
            return;
        }
        if (current == null)
        {
            Status((iterationError ?? "沒有當期迭代，請從清單選擇或切換迭代來源。") + " 仍可查單或選擇跨迭代 Epic / Feature。", iterationError != null);
            return;
        }
        var rows = await Task.Run(() => _source.SprintAsync(current.Id, _lifetime.Token));
        ShowAzure(current, rows);
    });

    private Control CalendarPicker()
    {
        const string hint = "可切換團隊的迭代清單，不會限制 Area。";
        if (_calendars == null)
        {
            var load = Ui.Button("其他迭代來源", "", "LoadCalendars");
            ToolTip.SetTip(load, hint);
            load.Click += async (_, _) => await RunAsync(async () =>
            {
                Status("正在讀取可用的團隊迭代清單…");
                _calendars = await Task.Run(() => _profile.CalendarsAsync(_lifetime.Token));
                if (load.Parent is Border host) host.Child = CalendarPicker();
                Status(_calendars.Length == 0 ? "沒有其他可見的迭代來源。" : hint);
            });
            return load;
        }
        var names = _calendars.Select(c => new Option<string>(c.Name, c.Name)).Prepend(new("", "專案預設")).ToArray();
        var picker = Choice(names, "IterationCalendar", "迭代來源");
        ToolTip.SetTip(picker, hint);
        picker.SelectedIndex = Array.FindIndex(names, n => n.Value == _calendar);
        picker.SelectionChanged += async (_, _) =>
        {
            if (_busy || picker.SelectedItem is not Option<string> name || name.Value == _calendar) return;
            _calendar = name.Value;
            _iteration = null;
            _criteria.Clear();
            _search.Text = "";
            await LoadAsync();
        };
        return picker;
    }

    private Task ByNumberAsync()
    {
        if (!int.TryParse(_number.Text?.Trim().TrimStart('#'), out int id) || id <= 0)
        {
            Status("請輸入工作項目的正整數編號。", true);
            return Task.CompletedTask;
        }
        return OpenParentAsync(id);
    }

    private async Task OpenParentAsync(int id)
    {
        if (_source == null || _busy) return;
        Window? dialog = null;
        await RunAsync(async () =>
        {
            var source = _source;
            Status($"正在核對 #{id} 的子項…");
            var parent = await Task.Run(() => source.InspectAsync(id, _lifetime.Token));
            if (_lifetime.IsCancellationRequested) return;
            if (!TaskTemplates.IsParent(parent.Item.Type))
            {
                dialog = ReadOnlyDetails(parent);
                return;
            }
            var templates = _profile.Templates().Where(t => t.ParentTypes.Contains(parent.Item.Type)).ToArray();
            if (templates.Length == 0) throw new SprintFault("沒有適用範本，請開啟「Task 範本」調整父項類型。");
            if (!_lifetime.IsCancellationRequested)
                dialog = new QuickTaskWindow(_profile, source, parent, _iterations, templates);
        });
        if (dialog == null) return;
        await dialog.ShowDialog(this);
        if (_lifetime.IsCancellationRequested) return;
        if (dialog is QuickTaskWindow) await LoadAsync();
        else Status($"已查看 #{id}   ·   唯讀，未修改工作項目。");
    }

    private void ShowAzure(Iteration? current, AzureItem[] rows)
    {
        const int pageSize = 15;
        var byId = rows.ToDictionary(i => i.Id);
        var parents = rows.Where(i => TaskTemplates.IsParent(i.Type)).ToArray();
        var parentIds = parents.Select(i => i.Id).ToHashSet();
        var tasks = rows.Where(i => i.Type == "Task").ToArray();
        var standalone = rows.Where(i => !TaskTemplates.IsParent(i.Type) &&
            (i.Type != "Task" || !parentIds.Contains(i.Parent ?? 0))).ToArray();
        var states = new[] { "New", "Active", "Closed" }.Concat(tasks.Select(t => t.State)).Distinct().ToArray();
        var sizes = "285," + string.Join(",", states.Select(_ => "*"));
        var pages = new PageControls(_filters, pageSize);
        _filters.Children.Insert(1, _criteria.Controls(rows, _search, pages.Reset));
        bool Outside(AzureItem item) => current?.Path is { Length: > 0 } path &&
            !path.Equals(item.Iteration, StringComparison.OrdinalIgnoreCase);

        void Render()
        {
            _board.Children.Clear();
            _scroll.Offset = default;
            var match = _criteria.Predicate(_search.Text?.Trim().TrimStart('#') ?? "");
            var chosen = tasks.Where(match).ToArray();
            var groups = chosen.ToLookup(i => i.Parent);
            var visible = parents.Where(p => match(p) || groups[p.Id].Any()).ToArray();
            var rest = standalone.Where(match).ToArray();
            var count = visible.Length + rest.Length;
            var totals = chosen.CountBy(t => t.State).ToDictionary();
            pages.Update(count);
            var slice = visible.Concat(rest).Skip(pages.Offset).Take(pageSize).ToArray();
            _board.MinWidth = 0;
            if (slice.Any(i => parentIds.Contains(i.Id)))
            {
                var header = Across(sizes, [Text($"User Story / Bug   ·   {visible.Length}", 13, Muted, true),
                    .. states.Select(s => Text($"{s}   ·   {totals.GetValueOrDefault(s)}", 13, Muted, true))]);
                header.Margin = new Thickness(14, 0);
                _board.MinWidth = 314 + states.Length * 175;
                _board.Children.Add(header);
            }
            foreach (var item in slice.Where(i => parentIds.Contains(i.Id)))
            {
                var kind = item.Type == "Bug" ? Tag("Bug", "#AD382E", "#FFEAE7") : Tag("User Story", "#275CA9", "#E7F1FF");
                var action = Ui.Button(_source!.CanWrite ? "＋ 快速開 Task" : "查看與預覽", "link", "Quick-" + item.Id,
                    () => _ = OpenParentAsync(item.Id));
                var title = Paragraph(item.Title, 16, Ink);
                title.FontWeight = FontWeight.SemiBold;
                var identity = Column(5, Row(9, kind, Text($"#{item.Id}   ·   {item.State}", 12, Muted)),
                    title, Paragraph(SprintFilterIndex.Identity(item), 13), Paragraph(item.Area, 12), action);
                if (!match(item)) identity.Children.Insert(1, Text("父項參考", 12, Muted));
                if (Outside(item)) identity.Children.Insert(1, Paragraph($"跨迭代上層   ·   {item.Iteration}", 12));
                if (item.Parent != null) identity.Children.Insert(0, Paragraph(Ancestors(item, byId), 12));
                identity.Margin = new Thickness(0, 0, 12, 0);
                var byState = groups[item.Id].ToLookup(t => t.State);
                _board.Children.Add(Card(Across(sizes, [identity, .. states.Select(s =>
                {
                    var lane = Column(6);
                    lane.Margin = new Thickness(0, 0, 8, 0);
                    foreach (var task in byState[s].Take(20))
                    {
                        var info = Column(5, Text($"#{task.Id}   ·   {task.Tags}", 12, Green),
                            Paragraph(task.Title, 14, Ink), Paragraph(SprintFilterIndex.Identity(task), 12), Paragraph(task.Area, 12));
                        lane.Children.Add(new Border { Background = Paint("#F0F6F6"), Child = info,
                            Padding = new Thickness(11), CornerRadius = new CornerRadius(7) });
                    }
                    if (byState[s].Count() > 20) lane.Children.Add(Text($"另有 {byState[s].Count() - 20} 張，請縮小搜尋範圍", 12, Muted));
                    if (lane.Children.Count == 0) lane.Children.Add(Text("—", 14, "#96A9B0"));
                    return lane;
                })]), 14));
            }
            foreach (var item in slice.Where(i => !parentIds.Contains(i.Id)))
            {
                var caption = Row(10, Tag(item.Type), Text($"#{item.Id}   ·   {item.State}", 13, Muted));
                if (Outside(item)) caption.Children.Add(Tag("跨迭代上層", "#76500D", "#FFF0CE"));
                var inspect = Ui.Button("查看 #" + item.Id, "link", "Inspect-" + item.Id, () => _ = OpenParentAsync(item.Id));
                var info = Column(6, Across("*,Auto", caption, inspect), Paragraph(item.Title, 17, Ink),
                    Paragraph($"{SprintFilterIndex.Identity(item)}   ·   {item.Area}   ·   {item.Iteration}", 13));
                if (item.Parent != null) info.Children.Insert(1, Paragraph(Ancestors(item, byId), 12));
                _board.Children.Add(Card(info, 14));
            }
            if (count == 0) _board.Children.Add(Paragraph(rows.Length == 0 ? "此範圍還沒有工作項目。" : "沒有符合的工作項目，請調整搜尋條件。"));
            var scope = current == null ? PortfolioLabel : current.Path.Length == 0 ? current.Name : current.Path;
            var epics = rest.Count(i => i.Type == "Epic");
            var features = rest.Count(i => i.Type == "Feature");
            Status($"{scope}   ·   Epic {epics}   ·   Feature {features}   ·   Story / Bug {visible.Length} 組   ·   Task {chosen.Length}   ·   F5 重新整理");
        }
        pages.Changed += Render;
        _onSearch = (_, _) => pages.Reset();
        _search.TextChanged += _onSearch;
        Render();
    }

    private EventHandler<TextChangedEventArgs>? _onSearch;
    // Keep paging outside the rebuilt cards. Keyboard focus should survive navigation,
    // including when a button becomes unavailable on the first or last page.
    private sealed class PageControls
    {
        private readonly Button _back = Ui.Button("上一頁", "", "PageBack");
        private readonly Button _next = Ui.Button("下一頁", "", "PageNext");
        private readonly TextBlock _label = Text("");
        private readonly StackPanel _bar;
        private readonly int _size;
        public int Offset { get; private set; }
        public event Action? Changed;

        public PageControls(StackPanel filters, int size)
        {
            _size = size;
            _bar = Row(10, _back, _label, _next);
            _back.Click += (_, _) => Navigate(Offset - _size);
            _next.Click += (_, _) => Navigate(Offset + _size);
            filters.Children.Add(_bar);
        }

        public void Update(int count)
        {
            bool goBack = _next.IsFocused && Offset + _size >= count;
            bool goForward = _back.IsFocused && Offset == 0;
            _bar.IsVisible = count > _size;
            _label.Text = $"第 {Offset / _size + 1} / {(count + _size - 1) / _size} 頁";
            _back.IsEnabled = Offset > 0;
            _next.IsEnabled = Offset + _size < count;
            if (goBack && _back.IsEnabled) _back.Focus();
            if (goForward && _next.IsEnabled) _next.Focus();
        }

        public void Reset() => Navigate(0);
        private void Navigate(int offset)
        {
            Offset = offset;
            Changed?.Invoke();
        }
    }
    private static string Person(string value) => value.Length > 0 ? value : "未指派";
}
