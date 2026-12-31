using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.Primitives;
using Avalonia.Input;
using Avalonia.Layout;
using Avalonia.Media;
using SprintSources.Http;
using static WorkflowBoard.Desktop.SprintVisuals;
using static WorkflowBoard.Desktop.Ui;

namespace WorkflowBoard.Desktop;

internal sealed partial class ExternalSprintView
{
    private readonly Button _azure = Nav("迭代工作", "AzureTab", "M1,2 H17 V16 H1 Z M6,2 V16 M12,2 V16");
    private readonly Button _portfolio = Nav("跨迭代總覽", "PortfolioTab", "M1,6 L9,2 17,6 9,10 Z M1,9.5 L9,13.5 17,9.5 M1,13 L9,17 17,13");
    private readonly Button _github = Nav("GitHub", "GitHubTab", "M4,6 V12 M4,12 C4,8 14,12 14,6 M2,2 H6 V6 H2 Z M12,2 H16 V6 H12 Z M2,12 H6 V16 H2 Z");
    private readonly Button _templates = Nav("編輯範本", "EditTemplates", "M3,1 H15 V17 H3 Z M6,5 H12 M6,9 H12 M6,13 H12");
    private readonly Button _signOut = Nav("清除本次 PAT", "ClearSprintPat", "M3,7 H15 V17 H3 Z M6,7 V4 A3,3 0 0 1 12,4 V7 M9,11 V14");
    private readonly Button _settings = Nav("連線設定", "ConnectionSettings", "M1,4 H4 M8,4 H17 M1,10 H11 M15,10 H17 M1,16 H6 M10,16 H17 M4,2 H8 V6 H4 Z M11,8 H15 V12 H11 Z M6,14 H10 V18 H6 Z");
    private readonly Button _close = Nav("關閉看板", "CloseSprintWindow", "M16,9 H2 M8,3 L2,9 8,15");
    private readonly Button _reload = Ui.Button("重新整理  F5", "", "ReloadSprints");
    private readonly Button _byParent = Ui.Button("依父項", "sprintView", "ByParent");
    private readonly Button _byStatus = Ui.Button("狀態看板", "sprintView", "ByTaskState");
    private readonly StackPanel _mainNav = Column(4);
    private readonly StackPanel _tools = Column(4);
    private readonly StackPanel _reference = Column(5);
    private readonly Border _navigation = new() { Background = Paint(Night) };
    private readonly TextBlock _sourceLabel = Text("Azure DevOps", 13, Dim);
    private readonly TextBlock _hint = Text("", 13, Dim);
    private readonly TextBlock _counter = Text("", 13, Muted);
    private readonly Border _selection = new();
    private readonly TextBlock _heading = Text("Sprint 看板", 23, Ink, true);
    private readonly StackPanel _views = Row(13);
    private bool _byState;
    private bool? _compact;
    private string? _previousIteration;
    private Action? _resetView;
    private TextBox? _gitSearch;

    private Grid CreateShell(SprintProfile profile)
    {
        Background = Paint(Surface);
        _scope.Foreground = Brushes.White;
        _scope.FontSize = 15;
        _scope.FontWeight = FontWeight.SemiBold;
        _mainNav.Children.AddRange([_azure, _portfolio, _templates]);
        if (_product == null) _mainNav.Children.Add(_github);
        else
        {
            _sources.SelectionChanged += (_, _) =>
            {
                if (_busy || !IsVisible || _sources.SelectedItem is not string selected) return;
                if (selected == "本機產品")
                {
                    _sources.SelectedItem = _sourceLabel.Text;
                    _product();
                }
                else ShowSource(selected);
            };
        }
        _tools.Children.AddRange([_signOut, _settings]);
        if (_home == null) _tools.Children.Add(_close);
        _views.Children.Add(new Border { Background = Paint("#E3EAF2"), CornerRadius = new CornerRadius(8),
            Padding = new Thickness(3), Child = Row(2, _byParent, _byStatus) });
        _views.Children.Add(_counter);
        _views.Children.Add(_dropStrip);
        _number.PlaceholderText = "# 編號";
        _number.Background = Brushes.White;
        _number.PlaceholderForeground = _search.PlaceholderForeground = Paint(Muted);
        var find = Ui.Button("查單", "", "FindParent", () => _ = ByNumberAsync());
        find.Background = Paint(Mint);
        find.Foreground = Paint(Night);
        find.FontWeight = FontWeight.SemiBold;
        _reference.Children.AddRange([Text("單號查詢   Ctrl+G", 13, Dim), Across("*,7,Auto", _number, new Border(), find)]);
        _reference.Width = 172;
        _search.PlaceholderText = "標題、單號、標籤…";
        ToolTip.SetTip(_search, "搜尋標題、單號、標籤、指派人或狀態   Ctrl+F");
        ToolTip.SetTip(_github, "GitHub Issues / Projects");
        _azure.Click += async (_, _) => await NavigateAzureAsync(false);
        _portfolio.Click += async (_, _) => await NavigateAzureAsync(true);
        _github.Click += async (_, _) => { if (!_git) { _git = true; await LoadAsync(); } };
        _templates.Click += async (_, _) => await EditTemplatesAsync();
        _settings.Click += async (_, _) => await ConfigureAsync();
        _reload.Click += async (_, _) => await LoadAsync();
        _close.Click += (_, _) => _host.Close();
        _signOut.Click += async (_, _) =>
        {
            _profile.ClearSession(_git);
            await LoadAsync();
            Status("已清除本次 PAT，請在連線設定重新登入。");
        };
        _byParent.Click += (_, _) => ChangeView(false);
        _byStatus.Click += (_, _) => ChangeView(true);
        var diagnostics = Identify(new CheckBox { Content = "診斷紀錄" }, "SprintDiagnostics", "診斷紀錄");
        ToolTip.SetTip(diagnostics, "只記錄操作、耗時及狀態，關閉看板即停止。\n" + profile.Log.FilePath);
        diagnostics.IsCheckedChanged += (_, _) =>
        {
            profile.Log.Enabled = diagnostics.IsChecked == true;
            Status(profile.Log.Enabled ? "已啟用診斷，請重現問題。紀錄位置  " + profile.Log.FilePath : "已停止診斷紀錄。");
        };
        _scroll.Content = _board;
        _scroll.Margin = new Thickness(21, 14, 16, 4);
        var bar = Across("Auto,18,*,10,Auto", _heading, new Border(), _selection, new Border(), _reload);
        var commands = Column(10, bar, _filters);
        commands.Margin = new Thickness(21, 14, 21, 12);
        var foot = Across("*,12,Auto", _status, new Border(), diagnostics);
        foot.Margin = new Thickness(22, 0, 22, 5);
        var toolbar = new Border { Background = Brushes.White, Child = commands,
            BorderBrush = Paint(Rule), BorderThickness = new Thickness(0, 0, 0, 1) };
        _listing = Down("Auto,*", toolbar, _scroll);
        var body = Down("*,Auto", new Grid { Children = { _listing, _inspection } }, foot);
        var shell = Across("Auto,*", _navigation, body);
        shell.RowDefinitions = new RowDefinitions("Auto,*");
        Grid.SetRow(body, 1);
        void ArrangeNavigation(bool compact)
        {
            if (_compact == compact) return;
            _compact = compact;
            _navigation.Child = null;
            foreach (var child in new Control[] { _mainNav, _tools, _reference, _scope, _mode, _hint, _sourceLabel })
                if (child.Parent is Panel old) old.Children.Remove(child);
            _mainNav.Orientation = _tools.Orientation = compact ? Orientation.Horizontal : Orientation.Vertical;
            _reference.Children[0].IsVisible = !compact;
            _navigation.Width = compact ? double.NaN : 202;
            _navigation.Padding = compact ? new Thickness(14, 8, 14, 5) : new Thickness(15, 14);
            Grid.SetRowSpan(_navigation, compact ? 1 : 2);
            Grid.SetColumnSpan(_navigation, compact ? 2 : 1);
            Grid.SetColumn(body, compact ? 0 : 1);
            Grid.SetColumnSpan(body, compact ? 2 : 1);
            var brand = Row(9, Logo(), Text("Workflow Board", 17, "#FFFFFF", true));
            if (compact)
            {
                var top = Across("Auto,14,Auto,10,*,12,Auto,12,Auto", brand, new Border(), _sourceLabel, new Border(),
                    _scope, new Border(), _mode, new Border(), _reference);
                _navigation.Child = Column(4, top, Across("*,Auto", _mainNav, _tools));
            }
            else
            {
                var upper = Column(4, brand, Gap(4));
                if (_home != null) upper.Children.AddRange([WorkspaceLinks(true, _home), Divider()]);
                if (_product == null) upper.Children.Add(_sourceLabel);
                else upper.Children.AddRange([Text("資料來源", 13, Dim), _sources]);
                upper.Children.AddRange([_scope, _mode, Divider(), _mainNav]);
                // Keep the lookup field and its button together above the pinned settings.
                _navigation.Child = Down("*,Auto", new ScrollViewer { Content = upper, HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled },
                    Column(6, Divider(), _reference, _hint, Divider(), _tools));
            }
        }
        ArrangeNavigation(_home == null && _host.Width < 1020);
        SizeChanged += (_, e) => ArrangeNavigation(_home == null && (e.NewSize.Width < 1020 || e.NewSize.Height < 610));
        return shell;

        static Border Gap(double height) => new() { Height = height };
        static Border Divider() => new() { Height = 1, Background = Paint("#39506B"), Margin = new Thickness(0, 4) };
    }

    private void ChangeView(bool state)
    {
        if (_byState == state) return;
        _byState = state;
        _resetView?.Invoke();
    }

    private async Task NavigateAzureAsync(bool portfolio)
    {
        if (!_git && (_iteration == PortfolioId) == portfolio) { CloseInspection(); return; }
        _git = false;
        if ((_iteration == PortfolioId) != portfolio)
        {
            if (portfolio) _previousIteration = _iteration;
            _iteration = portfolio ? PortfolioId : _previousIteration;
            _criteria.Clear();
            _search.Text = "";
        }
        await LoadAsync();
    }

    private void FocusFilter(object? sender, KeyEventArgs e)
    {
        if (_busy || e.Handled || e.KeyModifiers != KeyModifiers.Control) return;
        var target = e.Key switch
        {
            Key.F => _git ? _gitSearch : _search,
            Key.G when !_git => _number,
            _ => null
        };
        if (target?.IsEffectivelyVisible == true && target.Focus())
        {
            target.SelectAll();
            e.Handled = true;
        }
    }
}
