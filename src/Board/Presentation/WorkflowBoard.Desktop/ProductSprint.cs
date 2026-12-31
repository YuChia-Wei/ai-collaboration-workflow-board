using Avalonia;
using Avalonia.Controls;
using Avalonia.Layout;
using Avalonia.Media;
using ProductBacklog.Domains;
using static WorkflowBoard.Desktop.SprintVisuals;
using static WorkflowBoard.Desktop.Ui;

namespace WorkflowBoard.Desktop;

// The product and write boundary are the workspace's. Only the view state
// (filters, scroll offsets, selection) is specific to Sprint.
public sealed partial class MainWindow
{
    private Grid? _productPanel;
    private Guid? _shownProduct, _productSelection;
    private bool _bindingSprint, _hasHiddenDraft;
    private readonly TextBlock _productName = Text("", 16, Ink, true);
    private readonly TextBlock _productStatus = Identify(Text("", 13, Muted), "LocalSprintStatus", "本機看板狀態");
    private readonly TextBox _productSearch = Field("標題、說明或識別碼", "LocalSprintSearch");
    private readonly ComboBox _productPeriod = Choice(Array.Empty<string>(), "LocalSprintPeriod", "依 Sprint 篩選");
    private readonly ComboBox _productType = Choice(new[] { "全部類型", "Epic", "Feature", "User Story", "Task", "Bug" },
        "LocalSprintType", "依工作項目類型篩選");
    private readonly Button _refreshProduct = Ui.Button("重新整理  F5", id: "ReloadProductSprint");
    private readonly ContentControl _productCards = new()
    {
        HorizontalContentAlignment = HorizontalAlignment.Stretch,
        VerticalContentAlignment = VerticalAlignment.Stretch
    };

    private Grid CreateProductSprint()
    {
        var sources = Sources("LocalSprintSource", "本機產品");
        sources.SelectionChanged += (_, _) =>
        {
            if (_view != View.Product || sources.SelectedItem is not string source || source == "本機產品") return;
            sources.SelectedItem = "本機產品";
            NavigateTo(View.Connected, source);
        };
        var rail = new Border
        {
            Background = Paint(Night), Padding = new Thickness(15, 20),
            Child = Column(6, Row(9, Logo(), Text("Workflow Board", 17, "#FFFFFF", true)), new Border { Height = 6 },
                WorkspaceLinks(true, () => SwitchPanel(false), "LocalWorkspaceHome"),
                new Border { Height = 1, Background = Paint("#39506B"), Margin = new Thickness(0, 4) },
                Text("資料來源", 13, Dim), sources, Paragraph("使用 AI 工作區選取的產品", 13, Dim))
        };
        _productPeriod.SelectionChanged += (_, _) => FilterProductSprint();
        _productType.SelectionChanged += (_, _) => FilterProductSprint();
        _productSearch.TextChanged += (_, _) => FilterProductSprint();
        _refreshProduct.Click += async (_, _) => { if (!HasDraft) await RefreshAsync(); };
        var header = Across("Auto,14,*,Auto", Text("Sprint 看板", 23, Ink, true), new Border(), _productName, _refreshProduct);
        var filters = Across("*,12,*,12,150,Auto", FieldLabel("搜尋", _productSearch), new Border(),
            FieldLabel("迭代", _productPeriod), new Border(), FieldLabel("類型", _productType),
            Ui.Button("清除篩選", "link", "ClearLocalSprint", () =>
            {
                _bindingSprint = true;
                _productSearch.Text = "";
                _productType.SelectedIndex = _productPeriod.SelectedIndex = 0;
                _bindingSprint = false;
                FilterProductSprint();
            }));
        var bar = new Border { Child = Column(12, header, filters), Background = Brushes.White, Padding = new Thickness(22, 14) };
        _productCards.Margin = new Thickness(20, 14, 20, 6);
        _productStatus.Margin = new Thickness(22, 0);
        return Across("202,*", rail, Down("Auto,*,32", bar, _productCards, _productStatus));
    }

    private void PrepareProductSprint(bool refresh = false)
    {
        if (_productPanel == null)
        {
            _productPanel = CreateProductSprint();
            _shell.Children.Add(_productPanel);
        }
        else if (!refresh && _productCards.Content != null && _shownProduct == _current?.Product.Id && _hasHiddenDraft == HasDraft) return;
        _hasHiddenDraft = HasDraft;
        _refreshProduct.IsEnabled = !_hasHiddenDraft;
        _productStatus.Text = _hasHiddenDraft ? "AI 工作區有尚未儲存的草稿，先完成編輯即可移動或修改卡片。" : "本機產品";
        _bindingSprint = true;
        if (_shownProduct != _current?.Product.Id)
        {
            _productSearch.Text = "";
            _productType.SelectedIndex = 0;
            _productPeriod.SelectedIndex = -1;
            _productSelection = null;
        }
        _shownProduct = _current?.Product.Id;
        _productName.Text = _current?.Product.Name ?? "";
        var selected = (_productPeriod.SelectedItem as Option<Guid?>)?.Value;
        Option<Guid?>[] periods =
        [
            new(null, "所有 Sprint"), new(Guid.Empty, "尚未排期"),
            .. _current?.Backlog.Sprints.Select(s => new Option<Guid?>(s.Id, s.Name)) ?? []
        ];
        _productPeriod.ItemsSource = periods;
        _productPeriod.SelectedItem = periods.FirstOrDefault(p => p.Value == selected) ?? periods[0];
        _bindingSprint = false;
        if (_current?.Backlog.Items.FirstOrDefault(i => i.Id == _productSelection) is { } item) ShowProductCard(item);
        else FilterProductSprint();
    }

    private void FilterProductSprint()
    {
        if (_bindingSprint) return;
        _productSelection = null;
        if (_current is not { } data)
        {
            _productCards.Content = Column(12, Text("還沒有選取本機產品", 18, Ink, true),
                Paragraph("在 AI 工作區選擇產品，或建立範例產品來試用 Sprint 看板。"),
                Ui.Button("前往 AI 工作區", "primary", "ChooseProduct", () => SwitchPanel(false)));
            return;
        }
        var query = _productSearch.Text?.Trim() ?? "";
        var period = (_productPeriod.SelectedItem as Option<Guid?>)?.Value;
        var items = data.Backlog.Items.Where(item =>
            (_productType.SelectedIndex <= 0 || item.Kind == _productType.SelectedItem as string) &&
            (period == null || (item.SprintId?.Value ?? Guid.Empty) == period) &&
            (query.Length == 0 || item.Title.Contains(query, StringComparison.OrdinalIgnoreCase) ||
             item.Description.Contains(query, StringComparison.OrdinalIgnoreCase) ||
             item.Id.ToString().Contains(query, StringComparison.OrdinalIgnoreCase))).ToList();
        _productCards.Content = items.Count == 0 ? Paragraph("此篩選條件沒有卡片。請清除篩選或改選其他迭代。") : StatusBoard(data, items);
    }

    private void ShowProductCard(Item item)
    {
        if (_current is not { } data) return;
        _productSelection = item.Id;
        var detail = ItemDetails(data, item, true);
        detail.IsEnabled = !HasDraft;
        _productCards.Content = Down("Auto,*", Ui.Button("回到看板", "link", "CloseLocalCard", FilterProductSprint),
            Card(new ScrollViewer { Content = detail }));
    }
}
