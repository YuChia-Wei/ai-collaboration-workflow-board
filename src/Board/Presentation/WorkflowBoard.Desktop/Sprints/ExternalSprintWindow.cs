using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.Primitives;
using Avalonia.Input;
using Avalonia.Layout;
using Avalonia.Media;
using SourceObservation.Applications.Sprints;
using SprintSources.Http;
using static WorkflowBoard.Desktop.Ui;
using static WorkflowBoard.Desktop.SprintVisuals;

namespace WorkflowBoard.Desktop;

internal sealed class ExternalSprintWindow : Window
{
    public ExternalSprintWindow(SprintProfile profile)
    {
        Title = "Sprint 看板 · Workflow Board";
        Width = 1180;
        Height = 780;
        MinWidth = 940;
        MinHeight = 560;
        WindowStartupLocation = WindowStartupLocation.CenterOwner;
        var board = new ExternalSprintView(profile, this);
        Content = board;
        NavigationInput.Bind(this, () => board.Back());
        Closing += (_, e) => { if (OwnedWindows.Count > 0 || board.Writing) e.Cancel = true; };
    }
}

internal sealed partial class ExternalSprintView : UserControl
{
    private readonly Window _host;
    private readonly Action? _home;
    private readonly Action? _product;
    private readonly ComboBox _sources = Sources("SprintSource", "Azure DevOps");
    private bool _moving;
    public bool Writing => _moving;
    private readonly SprintProfile _profile;
    private readonly CancellationTokenSource _lifetime = new();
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
    private IAzureSprintBoard? _source;
    private readonly TextBox _search = Field("搜尋標題、單號、狀態或標籤", "RemoteSearch");
    private readonly TextBox _number = Field("工作項目單號", "ParentNumber");

    public ExternalSprintView(SprintProfile profile, Window host, Action? home = null, Action? product = null)
    {
        _profile = profile;
        _host = host;
        _home = home;
        _product = product;
        HorizontalContentAlignment = Avalonia.Layout.HorizontalAlignment.Stretch;
        VerticalContentAlignment = Avalonia.Layout.VerticalAlignment.Stretch;
        Content = _content = CreateShell(profile);
        BindCardDragging();
        host.KeyDown += (_, e) => { if (IsVisible) FocusFilter(host, e); };
        _number.KeyDown += (_, e) =>
        {
            if (e.Key == Key.Enter) { e.Handled = true; _ = ByNumberAsync(); }
        };
        host.KeyDown += (_, e) =>
        {
            if (!IsVisible || e.Handled || _busy) return;
            if (e.Key == Key.F5) { e.Handled = true; _ = LoadAsync(); }
            if (e.Key == Key.Escape)
            {
                e.Handled = true;
                if (!Back()) { if (_home != null) _home(); else host.Close(); }
            }
        };
        bool started = false;
        Loaded += async (_, _) => { if (!started) { started = true; await LoadAsync(); } };
        host.Closed += (_, _) => { _lifetime.Cancel(); CloseInspection(); _lifetime.Dispose(); };
    }

    public void FocusNavigation() => _sources.Focus();

    public void ShowSource(string source)
    {
        if (_busy || _git == (source == "GitHub")) return;
        _git = source == "GitHub";
        _ = LoadAsync();
    }

    public void CancelDrag() => _drag?.Cancel();

    public bool Back()
    {
        if (_busy) return true;
        if (_drag?.Cancel() == true) return true;
        if (BackInspection()) return true;
        if (_git || _iteration == PortfolioId)
        {
            _ = NavigateAzureAsync(false);
            return true;
        }
        return false;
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
        CloseInspection();
        _azure.Classes.Set("current", !_git && _iteration != PortfolioId);
        _portfolio.Classes.Set("current", !_git && _iteration == PortfolioId);
        _github.Classes.Set("current", _git);
        _templates.IsVisible = _reference.IsVisible = !_git;
        _resetView = null;
        _gitSearch = null;
        _selection.Child = null;
        _sourceLabel.Text = _git ? "GitHub" : "Azure DevOps";
        _sources.SelectedItem = _sourceLabel.Text;
        _heading.Text = _git ? "Issues / Projects" : _iteration == PortfolioId ? "跨迭代總覽" : "Sprint 看板";
        _signOut.IsVisible = _profile.HasSession(_git);
        _search.TextChanged -= _onSearch;
        _onSearch = null;
        if (_search.Parent is Panel previous) previous.Children.Remove(_search);
        if (_views.Parent is Panel previousBar) previousBar.Children.Remove(_views);
        _filters.Children.Clear();
        _board.Children.Clear();
        _mode.Children.Clear();
        _scope.Text = "";
        _scroll.Offset = default;
        _scroll.HorizontalScrollBarVisibility = ScrollBarVisibility.Auto;
        _source = null;
        _items = [];
        _sprint = null;
        Status("正在讀取來源…");
        var mode = _git ? _profile.GitHub.Mode : _profile.Azure.Mode;
        _hint.Text = mode == "Mock" ? _git ? "本機模擬資料" : "變更只影響本機" :
            _git ? "唯讀來源" : "REST API   " + _profile.Azure.Version;
        _mode.Children.Add(mode switch
        {
            "Mock" => Tag("離線模擬", "#76500D", "#FFF0CE"),
            "Write" => Tag("實際連線 · 可寫入", "#922D21", "#FFE4DF"),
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
            var initial = _active == null;
            _active = settings;
            _calendar = "";
            _calendars = null;
            _previousIteration = null;
            if (!initial) _iteration = null;
            _criteria.Clear();
            _number.Text = _search.Text = "";
        }
        _source = _profile.OpenAzure(_calendar);
        _scope.Text = mode == "Mock" ? "澄河 / 預約服務" : settings.Project;
        ToolTip.SetTip(_scope, mode == "Mock" ? _scope.Text : $"{settings.Collection}   /   {settings.Project}   ·   REST {settings.Version}");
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
            if (next.Value == PortfolioId) _previousIteration = _iteration;
            _iteration = next.Value;
            await LoadAsync();
        };

        var calendar = new Border();
        if (mode != "Mock")
        {
            calendar.Width = 148;
            calendar.Margin = new Thickness(0, 0, 10, 0);
            calendar.Child = CalendarPicker();
        }
        select.Width = 230;
        _selection.Child = Row(9, Text("迭代", 14, Muted, true), select, calendar);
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
            _previousIteration = _iteration = null;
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
        return InspectAsync(id);
    }

    private async Task OpenParentAsync(int id)
    {
        if (_source is not { } source || _busy) return;
        QuickTaskWindow? dialog = null;
        await RunAsync(async () =>
        {
            Status($"正在核對 #{id} 的子項…");
            var parent = await Task.Run(() => source.ParentAsync(id, _lifetime.Token));
            if (_lifetime.IsCancellationRequested) return;
            var templates = _profile.Templates().Where(t => t.ParentTypes.Contains(parent.Item.Type)).ToArray();
            if (templates.Length == 0) throw new SprintFault("沒有適用範本，請開啟「編輯範本」調整父項類型。");
            dialog = new QuickTaskWindow(_profile, source, parent, _iterations, templates);
        });
        if (dialog == null || _lifetime.IsCancellationRequested) return;
        await dialog.ShowDialog(_host);
        if (_lifetime.IsCancellationRequested) return;
        if (dialog.AttemptedWrite) await LoadAsync();
        else Status($"#{id}   ·   未送出 Task，已保留原本的瀏覽位置。");
    }

    private void ShowAzure(Iteration? current, AzureItem[] rows)
    {
        _items = rows;
        _sprint = current;
        const int pageSize = 15;
        var byId = rows.ToDictionary(i => i.Id);
        var parents = rows.Where(i => TaskTemplates.IsParent(i.Type)).ToArray();
        var parentIds = parents.Select(i => i.Id).ToHashSet();
        var tasks = rows.Where(i => i.Type == "Task").ToArray();
        var standalone = rows.Where(i => !TaskTemplates.IsParent(i.Type) &&
            (i.Type != "Task" || !parentIds.Contains(i.Parent ?? 0))).ToArray();
        var pages = new PageControls(_filters, pageSize, _views);
        _resetView = pages.Reset;
        _filters.Children.Insert(0, _criteria.Controls(rows, _search, pages.Reset, out var clear));
        bool Outside(AzureItem item) => current?.Path is { Length: > 0 } path &&
            !path.Equals(item.Iteration, StringComparison.OrdinalIgnoreCase);

        void Render()
        {
            _board.Children.Clear();
            _board.MinWidth = 0;
            _scroll.HorizontalScrollBarVisibility = _byState ? ScrollBarVisibility.Auto : ScrollBarVisibility.Disabled;
            _scroll.Offset = default;
            _byParent.Classes.Set("current", !_byState);
            _byStatus.Classes.Set("current", _byState);
            var match = _criteria.Predicate(_search.Text?.Trim().TrimStart('#') ?? "");
            var chosen = tasks.Where(match).ToArray();
            var groups = chosen.ToLookup(i => i.Parent);
            var visible = parents.Where(p => match(p) || groups.Contains(p.Id)).ToArray();
            var rest = standalone.Where(match).ToArray();
            var count = visible.Length + rest.Length;
            _counter.Text = $"{count} / {parents.Length + standalone.Length} 組";
            if (_byState)
            {
                var cards = rows.Where(match).Select(i => new LaneEntry(i,
                    i.Type == "Task" && i.Parent is int id ? byId.GetValueOrDefault(id) : null, i.State)).ToList();
                pages.Update(cards.Count);
                ShowLanes(cards, pages.Offset, pageSize);
            }
            else
            {
                pages.Update(count);
                foreach (var item in visible.Concat(rest).Skip(pages.Offset).Take(pageSize))
                    _board.Children.Add(WorkCard(item, byId, groups[item.Id], Outside(item), !match(item)));
            }
            if (count == 0)
            {
                var empty = Column(8, Text(rows.Length == 0 ? "此範圍還沒有工作項目" : "沒有符合的工作項目", 18, Ink, true),
                    Paragraph(rows.Length == 0 ? "選擇其他迭代，或輸入已知單號查閱。" : "請檢查 Area、指派人、類型及搜尋文字是否同時符合。"));
                if (rows.Length > 0) empty.Children.Add(Ui.Button("顯示全部項目", "sprintQuick", "ResetEmpty", clear));
                _board.Children.Add(Section(empty, 24));
            }
            var scope = current == null ? PortfolioLabel : current.Path.Length == 0 ? current.Name : current.Path;
            var epics = rest.Count(i => i.Type == "Epic");
            var features = rest.Count(i => i.Type == "Feature");
            Status($"{scope}   ·   Epic {epics}   ·   Feature {features}   ·   Story / Bug {visible.Count(match)} 組   ·   Task {chosen.Length}");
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

        public PageControls(StackPanel filters, int size, Control? views = null)
        {
            _size = size;
            _bar = Row(10, _back, _label, _next);
            _back.Click += (_, _) => Navigate(Offset - _size);
            _next.Click += (_, _) => Navigate(Offset + _size);
            filters.Children.Add(views == null ? _bar : Across("*,Auto", views, _bar));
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
