using Avalonia;
using Avalonia.Automation;
using Avalonia.Controls;
using Avalonia.Controls.Templates;
using Avalonia.Input;
using Avalonia.Layout;
using Avalonia.Media;
using ProductBacklog.Domains;
using ProductRegistry.Applications;
using static WorkflowBoard.Desktop.Ui;

namespace WorkflowBoard.Desktop;

public sealed partial class MainWindow : Window
{
    private readonly DesktopWorkspace _workspace;
    private readonly TextBox _search = Field("搜尋產品或識別碼", "ProductSearch");
    private readonly ListBox _products = Identify(new ListBox(), "Products", "產品目錄");
    private readonly TextBlock _productCount = Text("", 12, "#A0C1C7");
    private readonly TextBlock _title = Text("工作首頁", 24, bold: true);
    private readonly TextBlock _context = Text("本機工作區", 12, Muted);
    private readonly TextBlock _status = Identify(Text("正在讀取工作區…", 13, Muted), "Status", "操作結果");
    private readonly Button _rename = Ui.Button("改名", "link", "RenameProduct");
    private readonly Button _add = Ui.Button("＋ 新增待辦", "primary", "AddItem");
    private readonly ContentControl _page = new()
    {
        HorizontalContentAlignment = HorizontalAlignment.Stretch, VerticalContentAlignment = VerticalAlignment.Stretch,
        Margin = new Thickness(22, 18, 22, 8)
    };
    private readonly Dictionary<string, Button> _tabs = [];
    private readonly StackPanel _navigation = Row(5);
    private readonly Grid _top;
    private readonly Control _planning;
    private readonly Button _newProduct = Ui.Button("＋ 建立產品", "rail", "NewProduct");
    private IReadOnlyList<ProductSummary> _directory = [];
    private DesktopSnapshot? _current;
    private string _section = "backlog";
    private bool _binding, _closed, _writing, _confirmedClose;
    private int _read;
    private Guid? _requested;
    private Guid? _rememberItem;

    public MainWindow(DesktopWorkspace workspace) : this(workspace, null) { }

    private MainWindow(DesktopWorkspace workspace, Guid? selected)
    {
        _workspace = workspace;
        _requested = selected;
        Title = "Workflow Board";
        Width = 1260;
        Height = 806;
        MinWidth = 930;
        MinHeight = 620;
        WindowStartupLocation = WindowStartupLocation.CenterScreen;
        _planning = BuildPlanning();
        _top = Header();
        _status.Margin = new Thickness(22, 0, 22, 10);
        _local = Across("202,*", Rail(), Down("Auto,*,32", _top, _page, _status));
        _shell.Children.Add(_local);
        Content = _shell;
        Background = Paint(SprintVisuals.Surface);
        NavigationInput.Bind(this, () => _ = BackAsync());
        _rename.Click += (_, _) => EditProduct(_current?.Product);
        _newProduct.Click += (_, _) => EditProduct(null);
        _search.Background = Brushes.White;
        _add.Click += (_, _) => EditCard(null);
        _search.TextChanged += (_, _) => BindDirectory();
        _products.SelectionChanged += async (_, _) =>
        {
            if (!_binding && _products.SelectedItem is ProductSummary item && item.Id != _requested)
            {
                if (await CanLeaveAsync()) { Remember(); await LoadAsync(item.Id, false); }
                else BindDirectory();
            }
        };
        _newProduct.IsEnabled = _add.IsEnabled = false;
        _top.IsVisible = false;
        Opened += async (_, _) =>
        {
            await LoadAsync(_requested, true);
            if (!_closed) await ResolvePendingAsync(false);
        };
        Closing += async (_, args) =>
        {
            if (_confirmedClose) return;
            if (_writing || _external?.Writing == true || OwnedWindows.Count > 0 || _page.Content is FeaturePage { IsSubmitting: true })
            {
                args.Cancel = true;
                return;
            }
            if (!HasDraft) return;
            args.Cancel = true;
            if (await CanLeaveAsync())
            {
                _confirmedClose = true;
                Avalonia.Threading.Dispatcher.UIThread.Post(Close);
            }
        };
        Closed += (_, _) => { _closed = true; ++_read; };
        KeyDown += async (_, args) =>
        {
            if (_writing || args.Handled || _external?.IsVisible == true) return;
            bool shortcut = (args.KeyModifiers & (KeyModifiers.Control | KeyModifiers.Meta)) != 0;
            if (_view == View.Product)
            {
                if (shortcut && args.Key == Key.F) { args.Handled = true; _productSearch.Focus(); _productSearch.SelectAll(); }
                else if (args.Key == Key.F5 && !HasDraft) { args.Handled = true; await RefreshAsync(); }
                else if (args.Key == Key.Escape) { args.Handled = true; await BackAsync(); }
                return;
            }
            if (shortcut && args.Key == Key.N) { args.Handled = true; EditProduct(null); }
            else if (shortcut && args.Key == Key.F) { args.Handled = true; (_section == "backlog" && _current != null ? _itemSearch : _search).Focus(); }
            else if (shortcut && args.Key == Key.W && args.KeyModifiers.HasFlag(KeyModifiers.Shift)) { args.Handled = true; NewWindow(); }
            else if (args.Key == Key.F5) { args.Handled = true; await RefreshAsync(); }
        };
    }

    private bool HasDraft => _page.Content is FeaturePage { HasUnsavedInput: true } or SprintPage { HasUnsavedInput: true };

    private async Task<bool> CanLeaveAsync()
    {
        if (_writing || _closed || OwnedWindows.Count > 0 || _page.Content is FeaturePage { IsSubmitting: true }) return false;
        if (!HasDraft) return true;
        var confirm = new EditDialog("捨棄未儲存的內容？", "捨棄並繼續");
        confirm.Add(Paragraph("此頁還有未儲存的輸入。按「取消」可以留在這裡繼續編輯。"));
        return await confirm.ShowDialog<bool>(this);
    }

    private async Task RefreshAsync()
    {
        if (await CanLeaveAsync()) await LoadAsync(_requested, true);
    }

    private void NewWindow() => new MainWindow(_workspace, _current?.Product.Id) { WindowStartupLocation = WindowStartupLocation.Manual,
        Position = new PixelPoint(Position.X + 32, Position.Y + 32) }.Show();

    private Border Rail()
    {
        var brand = Row(9, SprintVisuals.Logo(), Text("Workflow Board", 17, "#FFFFFF", true));
        brand.Margin = new Thickness(0, 0, 0, 2);
        _products.Classes.Add("directory");
        _products.ItemTemplate = new FuncDataTemplate<ProductSummary>((p, _) =>
        {
            if (p == null) return null;
            var line = Column(3, Text(p.Name, 14, "#FFFFFF", true), Text(Short(p.Id), 11, "#B4D1D8"));
            line.Margin = new Thickness(12, 8);
            ToolTip.SetTip(line, p.Name + "  " + p.Id);
            return line;
        });
        var caption = Across("*,Auto", Text("我的產品", 13, "#C2DADF", true), _productCount);
        caption.Margin = new Thickness(3, 9, 4, 3);
        var links = SprintVisuals.WorkspaceLinks(false, () => SwitchPanel(true));
        var top = Column(10, brand, links, new Border { Height = 1, Background = Paint("#39506B") },
            _newProduct, _search, caption);
        var open = Ui.Button("另開視窗", "rail", "NewWindow", NewWindow);
        var recover = Ui.Button("核對操作", "rail", "Recover");
        recover.Click += async (_, _) => { if (await CanLeaveAsync()) await ResolvePendingAsync(true); };
        var tools = Across("*,8,*", open, new Border(), recover);
        var disk = Row(8, new Border { Background = Paint("#62DAC1"), Width = 8, Height = 8, CornerRadius = new CornerRadius(4) },
            Text("這台電腦  ·  SQLite", 12, "#BDDBDC"));
        ToolTip.SetTip(disk, _workspace.DatabasePath);
        return new Border { Background = Paint(SprintVisuals.Night), Padding = new Thickness(15, 20),
            Child = Down("Auto,*,Auto", top, _products, Column(16, tools, disk)) };
    }

    private Grid Header()
    {
        foreach (var (key, label) in new[] { ("backlog", "需求待辦"), ("board", "狀態看板"), ("sprints", "Sprint"),
            ("workflow", "工作流"), ("delivery", "交付追蹤"), ("records", "工作紀錄") })
        {
            var tab = Ui.Button(label, "tab", "Tab-" + key, async () =>
            {
                if (key != _section && await CanLeaveAsync()) { Remember(); ShowSection(key); }
            });
            _tabs.Add(key, tab);
            _navigation.Children.Add(tab);
        }
        var reload = Ui.Button("重新整理", "", "Refresh");
        reload.Click += async (_, _) => await RefreshAsync();
        ToolTip.SetTip(reload, "重新讀取目前產品及目錄  (F5)");
        var identity = Column(4, _context, Across("*,Auto", _title, _rename));
        var head = Across("*,18,Auto", identity, new Border(), Row(8, reload, _add));
        head.Margin = new Thickness(0, 0, 0, 10);
        return Down("Auto", new Border { Background = Brushes.White, Padding = new Thickness(22, 18, 22, 0),
            BorderBrush = Paint(Line), BorderThickness = new Thickness(0, 0, 0, 1), Child = Column(1, head, _navigation) });
    }

    private static string Short(Guid id) => id.ToString("N")[..8].ToUpperInvariant();

    private void BindDirectory()
    {
        _binding = true;
        try
        {
            var query = _search.Text?.Trim() ?? "";
            var list = _directory.Where(p => p.Name.Contains(query, StringComparison.OrdinalIgnoreCase) ||
                p.Id.ToString("D").Contains(query, StringComparison.OrdinalIgnoreCase)).ToArray();
            _productCount.Text = list.Length == 0 && _directory.Count > 0 ? "查無結果" : $"{list.Length} / {_directory.Count}";
            _products.ItemsSource = list;
            _products.SelectedItem = list.FirstOrDefault(p => p.Id == _requested);
        }
        finally { _binding = false; }
    }

    // A late response belongs to the original request and must not change the new product.
    private async Task LoadAsync(Guid? target, bool reload, string? success = null)
    {
        int request = ++_read;
        _requested = target;
        _top.IsEnabled = _page.IsEnabled = _add.IsEnabled = false;
        Notify("正在讀取…");
        try
        {
            var directory = reload ? await _workspace.ListProductsAsync() : _directory;
            if (_closed || request != _read) return;
            var selected = directory.FirstOrDefault(p => p.Id == target) ?? directory.FirstOrDefault();
            var snapshot = selected == null ? null : await _workspace.ReadAsync(selected.Id);
            if (_closed || request != _read) return;
            if (snapshot?.Product.Id != _current?.Product.Id) ResetFilters();
            _current = snapshot;
            _requested = snapshot?.Product.Id;
            bool renamed = snapshot != null && selected != snapshot.Product;
            _directory = renamed ? directory.Select(p => p.Id == snapshot!.Product.Id ? snapshot.Product : p).ToList() : directory;
            if (reload || renamed || selected?.Id != target) BindDirectory();
            _top.IsVisible = snapshot != null;
            if (snapshot == null) _page.Content = Welcome();
            else
            {
                if (_local.IsVisible) Title = snapshot.Product.Name + "  ·  Workflow Board";
                _title.Text = snapshot.Product.Name;
                ToolTip.SetTip(_title, snapshot.Product.Name + "  " + snapshot.Product.Id);
                _context.Text = $"本機產品   /   {Short(snapshot.Product.Id)}     ·     登錄 v{snapshot.Product.Revision}     ·     待辦 v{snapshot.Backlog.Revision}";
                ShowSection(_section);
                _add.IsEnabled = true;
            }
            if (_view == View.Product) PrepareProductSprint(refresh: true);
            else if (_productPanel != null)
            {
                _productCards.Content = null;
            }
            _page.IsEnabled = _top.IsEnabled = _newProduct.IsEnabled = true;
            Notify(success ?? (snapshot == null ? "已就緒，資料僅儲存在這台電腦。" : "已讀取本機資料"));
        }
        catch (Exception error)
        {
            if (_closed || request != _read) return;
            _page.IsEnabled = true;
            _top.IsVisible = false;
            _page.Content = Column(14, Paragraph("無法讀取工作區。原有資料保持不變。"), ErrorText(error.Message),
                Ui.Button("重試", "primary", "RetryLoad", async () => await LoadAsync(target, true)));
            Notify((success is null ? "讀取失敗。" : success + "，重新讀取失敗。") + error.Message, true);
        }
    }

    private static TextBlock ErrorText(string message) => Paragraph(message, 14, "#A32E23");

    private void ShowSection(string key)
    {
        if (_current is not { } data) return;
        _section = key;
        foreach (var (id, button) in _tabs) button.Classes.Set("current", id == key);
        var request = _read;
        var view = key switch
        {
            "backlog" => PopulateList(data),
            "board" => StatusBoard(data),
            "sprints" => SprintPage.Create(data, c => SavePlanningAsync(data, c), id => SelectItem(id), Notify),
            _ => ProductFeatures.Create(key, _workspace, data.Product.Id,
                (message, error) => { if (!_closed && _section == key && _read == request) Notify(message, error); })
        };
        if (_page.Content != view) _page.Content = view;
    }

    private void Notify(string message, bool error = false)
    {
        if (_view == View.Product)
        {
            _productStatus.Text = message;
            _productStatus.Foreground = Paint(error ? "#9D3126" : Muted);
            ToolTip.SetTip(_productStatus, message);
            return;
        }
        _status.Text = message;
        _status.Foreground = Paint(error ? "#9D3126" : Green);
        ToolTip.SetTip(_status, message);
        AutomationProperties.SetName(_status, message);
    }

    private Control Welcome()
    {
        var art = Row(10);
        foreach (var (color, heights) in new[] { ("#7694D6", new[] { 36, 22, 32 }), ("#D59C41", new[] { 26, 42 }), ("#229481", new[] { 36 }) })
        {
            var cards = Column(7, new Border { Background = Paint(color), Width = 28, Height = 5,
                HorizontalAlignment = HorizontalAlignment.Left, CornerRadius = new CornerRadius(3) });
            foreach (var height in heights)
            {
                cards.Children.Add(new Border { Height = height, Background = Brushes.White, CornerRadius = new CornerRadius(5),
                    Child = new Border { Width = 25, Height = 4, Background = Paint("#D0DFE5"), CornerRadius = new CornerRadius(2),
                        VerticalAlignment = VerticalAlignment.Top, HorizontalAlignment = HorizontalAlignment.Left, Margin = new Thickness(7) } });
            }
            art.Children.Add(new Border { Background = Paint("#E7EEF1"), Width = 82, Height = 156, Padding = new Thickness(9),
                CornerRadius = new CornerRadius(8), Child = cards });
        }
        var example = Ui.Button("建立範例產品", "", "Example", CreateExample);
        var guard = Column(18, Text("本機工作區", 13, Green, true), Text("從第一個產品開始", 28, bold: true),
            Paragraph("整理需求、安排 Sprint，從工作流追蹤到交付。資料保存在這台電腦，斷網也能繼續工作。", 15),
            Row(10, Ui.Button("建立產品", "primary", "CreateFirst", () => EditProduct(null)), example),
            Paragraph("範例會建立可編輯的「預約服務」和示範待辦。", 12));
        var block = Column(30, art, guard);
        block.MaxWidth = 460;
        block.HorizontalAlignment = HorizontalAlignment.Center;
        block.VerticalAlignment = VerticalAlignment.Center;
        return Card(block, 32);
    }
}
