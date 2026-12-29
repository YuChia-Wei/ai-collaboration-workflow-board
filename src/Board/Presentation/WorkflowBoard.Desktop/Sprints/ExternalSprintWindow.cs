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
    private readonly TextBlock _status = Identify(Paragraph("", 13), "SprintStatus", "來源狀態");
    private readonly StackPanel _filters = Column(8);
    private readonly StackPanel _board = Column(12);
    private readonly ScrollViewer _scroll = new() { HorizontalScrollBarVisibility = ScrollBarVisibility.Auto };
    private readonly Grid _content;
    private readonly TextBlock _scope = Text("", 13, Muted);
    private readonly StackPanel _mode = Row(8);
    private bool _git, _busy;
    private string? _iteration;
    private Iteration[] _iterations = [];
    private IAzureBoards? _source;
    private readonly TextBox _search = Field("搜尋標題、單號或指派人", "RemoteSearch");
    private readonly TextBox _number = Field("Story / Bug 單號", "ParentNumber");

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
            Child = Column(10, heading, _scope, Across("*,Auto", Row(6, _azure, _github), done)) };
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
        _source = _profile.OpenAzure();
        _scope.Text = mode == "Mock" ? "澄河   /   預約服務   ·   範例資料只儲存在本機"
            : $"{_profile.Azure.Collection}   /   {_profile.Azure.Project}   /   {_profile.Azure.Team}   ·   REST {_profile.Azure.Version}";
        ToolTip.SetTip(_scope, _scope.Text);
        _iterations = [];
        string? iterationError = null;
        try { _iterations = await Task.Run(() => _source.IterationsAsync(_lifetime.Token)); }
        catch (SprintFault error) { iterationError = error.Message; }
        var current = _iterations.FirstOrDefault(i => i.Id == _iteration) ??
            _iterations.FirstOrDefault(i => i.Current) ?? _iterations.FirstOrDefault();
        _iteration = current?.Id;
        var select = Choice(_iterations.Select(i => new Option<string>(i.Id, i.Name + (i.Current ? "   ·   當期" : ""))),
            "RemoteIteration", "團隊迭代");
        select.SelectedIndex = Array.IndexOf(_iterations, current);
        select.SelectionChanged += async (_, _) =>
        {
            if (_busy || select.SelectedItem is not Option<string> next || next.Value == _iteration) return;
            _iteration = next.Value;
            await LoadAsync();
        };
        var byId = Ui.Button("查單", "", "FindParent", () => _ = ByNumberAsync());
        _filters.Children.Add(Across("240,12,*,24,160,8,Auto", select, new Border(), _search, new Border(), _number, new Border(), byId));
        if (current == null)
        {
            Status((iterationError ?? "此團隊沒有迭代。") + " 仍可輸入單號，請核對父項的迭代。", iterationError != null);
            return;
        }
        var rows = await Task.Run(() => _source.SprintAsync(current.Id, _lifetime.Token));
        ShowAzure(current, rows);
    });

    private Task ByNumberAsync()
    {
        if (!int.TryParse(_number.Text?.Trim().TrimStart('#'), out int id) || id <= 0)
        {
            Status("請輸入 User Story 或 Bug 的正整數編號。", true);
            return Task.CompletedTask;
        }
        return OpenParentAsync(id);
    }

    private async Task OpenParentAsync(int id)
    {
        if (_source == null || _busy) return;
        QuickTaskWindow? dialog = null;
        await RunAsync(async () =>
        {
            var source = _source;
            Status($"正在核對 #{id} 的子項…");
            var parent = await Task.Run(() => source.ParentAsync(id, _lifetime.Token));
            var templates = _profile.Templates().Where(t => t.ParentTypes.Contains(parent.Item.Type)).ToArray();
            if (templates.Length == 0) throw new SprintFault("沒有適用範本，請開啟「Task 範本」調整父項類型。");
            if (!_lifetime.IsCancellationRequested)
                dialog = new QuickTaskWindow(_profile, source, parent, _iterations, templates);
        });
        if (dialog == null) return;
        await dialog.ShowDialog(this);
        if (!_lifetime.IsCancellationRequested) await LoadAsync();
    }

    private void ShowAzure(Iteration current, AzureItem[] rows)
    {
        const int pageSize = 15;
        var pages = new PageControls(_filters, pageSize);
        var parents = rows.Where(i => TaskTemplates.IsParent(i.Type)).ToArray();
        var parentIds = parents.Select(i => i.Id).ToHashSet();
        var tasks = rows.Where(i => i.Type == "Task").ToArray();
        var groups = tasks.ToLookup(i => i.Parent);
        var standalone = rows.Where(i => !TaskTemplates.IsParent(i.Type) &&
            (i.Type != "Task" || !parentIds.Contains(i.Parent ?? 0))).ToArray();
        var states = new[] { "New", "Active", "Closed" }.Concat(tasks.Select(t => t.State)).Distinct().ToArray();
        var sizes = "285," + string.Join(",", states.Select(_ => "*"));
        var totals = tasks.CountBy(t => t.State).ToDictionary();
        void Render()
        {
            _board.Children.Clear();
            _scroll.Offset = default;
            var q = _search.Text?.Trim().TrimStart('#') ?? "";
            bool Match(AzureItem i) => q == "" || i.Title.Contains(q, StringComparison.OrdinalIgnoreCase) ||
                i.AssignedTo.Contains(q, StringComparison.OrdinalIgnoreCase) || i.Id.ToString().Contains(q);
            var visible = parents.Where(p => Match(p) || groups[p.Id].Any(Match)).ToArray();
            var rest = standalone.Where(Match).ToArray();
            var count = visible.Length + rest.Length;
            pages.Update(count);
            var header = Across(sizes, [Text($"User Story / Bug   ·   {visible.Length}", 13, Muted, true),
                .. states.Select(s => Text($"{s}   ·   {totals.GetValueOrDefault(s)}", 13, Muted, true))]);
            header.Margin = new Thickness(14, 0);
            _board.MinWidth = 314 + states.Length * 175;
            _board.Children.Add(header);
            var slice = visible.Concat(rest).Skip(pages.Offset).Take(pageSize).ToArray();
            foreach (var item in slice.Where(i => parentIds.Contains(i.Id)))
            {
                var kind = item.Type == "Bug" ? Tag("Bug", "#AD382E", "#FFEAE7") : Tag("User Story", "#275CA9", "#E7F1FF");
                var action = Ui.Button(_source!.CanWrite ? "＋ 快速開 Task" : "查看與預覽", "link", "Quick-" + item.Id,
                    () => _ = OpenParentAsync(item.Id));
                var title = Paragraph(item.Title, 16, Ink);
                title.FontWeight = FontWeight.SemiBold;
                var identity = Column(6, Row(9, kind, Text($"#{item.Id}   ·   {item.State}", 12, Muted)),
                    title, Text(Person(item.AssignedTo), 13, Muted), action);
                identity.Margin = new Thickness(0, 0, 12, 0);
                var byState = groups[item.Id].ToLookup(t => t.State);
                _board.Children.Add(Card(Across(sizes, [identity, .. states.Select(s =>
                {
                    var lane = Column(6);
                    lane.Margin = new Thickness(0, 0, 8, 0);
                    foreach (var task in byState[s].Take(20))
                    {
                        var info = Column(5, Text($"#{task.Id}   ·   {task.Tags}", 12, Green),
                            Paragraph(task.Title, 14, Ink), Text(Person(task.AssignedTo), 12, Muted));
                        lane.Children.Add(new Border { Background = Paint("#F0F6F6"), Child = info,
                            Padding = new Thickness(11), CornerRadius = new CornerRadius(7) });
                    }
                    if (byState[s].Count() > 20) lane.Children.Add(Text($"另有 {byState[s].Count() - 20} 張，請用 CLI show 查閱", 12, Muted));
                    if (lane.Children.Count == 0) lane.Children.Add(Text("—", 14, "#96A9B0"));
                    return lane;
                })]), 14));
            }
            foreach (var item in slice.Where(i => !parentIds.Contains(i.Id)))
                _board.Children.Add(Card(Paragraph($"#{item.Id}  ·  {item.Type}  ·  {item.Title}  ·  {item.State}  ·  {Person(item.AssignedTo)}"), 12));
            if (visible.Length == 0 && rest.Length == 0) _board.Children.Add(Paragraph(q == "" ? "這期沒有工作項目。" : "找不到符合的工作項目。"));
            Status($"{(current.Path.Length == 0 ? current.Name : current.Path)}   ·   {parents.Length} 張 Story / Bug   ·   {tasks.Length} 張 Task   ·   F5 重新整理");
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
