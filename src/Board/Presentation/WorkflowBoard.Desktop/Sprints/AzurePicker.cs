using Avalonia.Controls;
using Avalonia.Input;
using SourceObservation.Applications.Sprints;
using SprintSources.Http;
using static WorkflowBoard.Desktop.Ui;

namespace WorkflowBoard.Desktop;

internal sealed class AzurePicker
{
    private readonly SprintProfile _profile;
    private readonly AzureSettings _initial;
    private readonly ComboBox _mode, _version;
    private readonly TextBox _url, _suffix, _pat;
    private readonly CheckBox _remember;
    private readonly ComboBox _projects = Choice(Array.Empty<AzureChoice>(), "AzureProject", "專案");
    private readonly TextBox _projectText = Field("專案名稱", "ProjectText");
    private readonly CheckBox _manual = Identify(new CheckBox { Content = "手動輸入" }, "ManualAzure", "手動輸入");
    private readonly TextBlock _status = Identify(Paragraph("", 13), "AzureStatus", "連線測試結果");
    private readonly Button _reload = Button("重新讀取", "", "ReloadProjects");
    private readonly Button _test = Button("測試連線", "sprintQuick", "TestAzure");
    private CancellationTokenSource? _active;
    private bool _updating, _closed;
    private bool Manual => _manual.IsChecked == true;
    private string Mode => (_mode.SelectedItem as Option<string>)?.Value ?? "Mock";
    public Control View { get; }
    internal Func<AzureSettings, string, Guid?, SprintLog, CancellationToken, Task<AzureChoice[]>> Load { get; init; }
        = AzureDirectory.LoadAsync;
    internal Func<AzureSettings, string, CancellationToken, Task<int>> Probe { get; init; }

    public AzurePicker(SprintProfile profile, AzureSettings initial, ComboBox mode, ComboBox version,
        TextBox url, TextBox suffix, TextBox pat, CheckBox remember)
    {
        (_profile, _initial, _mode, _version, _url, _suffix, _pat, _remember) =
            (profile, initial, mode, version, url, suffix, pat, remember);
        Probe = profile.TestAzureAsync;
        _projects.PlaceholderText = "請先輸入 PAT";
        _projectText.IsVisible = false;
        var selection = Column(0, _projects, _projectText);
        View = Column(6, Text("專案", 13, Muted, true),
            Across("*,10,Auto", selection, new Border(), Row(9, _test, _reload, _manual)), _status);
        if (initial.Mode != "Mock")
        {
            var project = new AzureChoice(Guid.Empty, initial.Project);
            _projects.ItemsSource = new[] { project };
            _projects.SelectedItem = project;
        }
        else ResetLists();
        _status.Text = "測試只讀取清單或迭代，不會儲存或開單。";
        _projects.SelectionChanged += (_, _) => { if (!_updating) Stop(); };
        _manual.IsCheckedChanged += (_, _) =>
        {
            Stop();
            _updating = true;
            _projectText.Text = (_projects.SelectedItem as AzureChoice)?.Name ?? "";
            _updating = false;
            _projects.IsVisible = _reload.IsVisible = !Manual;
            _projectText.IsVisible = Manual;
            if (!Manual && _pat.Text?.Length > 0) _ = RunAsync();
        };
        _reload.Click += (_, _) => _ = RunAsync();
        _test.Click += (_, _) => _ = RunAsync(test: true);
        _mode.SelectionChanged += (_, _) => DestinationChanged();
        _version.SelectionChanged += (_, _) => DestinationChanged();
        OnEdit(_url, DestinationChanged);
        OnEdit(_suffix, DestinationChanged);
        OnEdit(_projectText, Stop);
        OnEdit(_pat, () =>
        {
            Stop();
            if (Manual) return;
            ResetLists();
            if (Mode != "Mock" && !string.IsNullOrWhiteSpace(_pat.Text) && !string.IsNullOrWhiteSpace(_url.Text))
                _ = RunAsync(delay: true);
        });
        _pat.KeyDown += (_, e) =>
        {
            if (e.Key != Key.Enter || Manual) return;
            e.Handled = true;
            _ = RunAsync();
        };
    }

    private void OnEdit(TextBox field, Action action) => field.PropertyChanged += (_, e) =>
    {
        if (!_closed && !_updating && e.Property == TextBox.TextProperty) action();
    };

    private void Stop()
    {
        var active = _active;
        _active = null;
        active?.Cancel();
        _status.Text = "測試只讀取清單或迭代，不會儲存或開單。";
    }

    public void Close() { _closed = true; Stop(); }

    private void DestinationChanged()
    {
        Stop();
        _updating = true;
        _pat.Text = _projectText.Text = "";
        _remember.IsChecked = false;
        _updating = false;
        ResetLists();
    }

    private void ResetLists()
    {
        _updating = true;
        _projects.ItemsSource = Array.Empty<AzureChoice>();
        _projects.IsEnabled = false;
        _updating = false;
    }

    private AzureSettings Draft()
    {
        if (Mode == "Mock") return new();
        var collection = (_url.Text ?? "").Trim().TrimEnd('/');
        var suffix = _suffix.Text?.Trim() ?? "";
        if (suffix.Length != 0)
        {
            if (suffix is "." or ".." || suffix.IndexOfAny(['/', '\\', '?', '#', '%']) >= 0 || suffix.Any(char.IsControl))
                throw new SprintFault("Collection 請只填集合名稱。完整網址請填在 URL。");
            collection += "/" + Uri.EscapeDataString(suffix);
        }
        var project = Manual ? _projectText.Text?.Trim() : (_projects.SelectedItem as AzureChoice)?.Name;
        return new(Mode, collection, project ?? "", "", _version.SelectedItem?.ToString() ?? "", _initial.Saved);
    }

    public void Save()
    {
        if (_active != null) throw new SprintFault("請等待清單或測試完成，或改用手動輸入。");
        _profile.Save(Draft(), _pat.Text ?? "", _remember.IsChecked == true);
    }

    private async Task RunAsync(bool test = false, bool delay = false)
    {
        Stop();
        if (_closed || Mode == "Mock") return;
        using var work = new CancellationTokenSource(TimeSpan.FromSeconds(45));
        _active = work;
        try
        {
            if (delay) await Task.Delay(900, work.Token);
            if (_active != work) return;
            var draft = Draft();
            var secret = _pat.Text ?? "";
            if (test && (Manual || draft.Project != ""))
            {
                _status.Text = "測試中 · 讀取迭代…";
                var count = await Probe(draft, secret, work.Token);
                if (_active == work) _status.Text = count == 0 ? "連線成功 · 專案尚無預設迭代。" : $"連線成功 · 可讀取 {count} 個迭代。";
                return;
            }
            ResetLists();
            _status.Text = "讀取專案…";
            var rows = await Load(draft, secret, null, _profile.Log, work.Token);
            if (_active != work) return;
            _projects.ItemsSource = rows;
            _projects.IsEnabled = rows.Length > 0;
            _projects.PlaceholderText = "請選擇專案";
            _status.Text = rows.Length == 0 ? "集合可連線，沒有可見專案。" : $"集合連線成功 · {rows.Length} 個專案。選取後可測試迭代。";
        }
        catch (Exception e)
        {
            if (_active == work) _status.Text = e is SprintFault ? e.Message : "無法讀取，請確認連線後重試。";
        }
        finally { if (_active == work) _active = null; }
    }
}
