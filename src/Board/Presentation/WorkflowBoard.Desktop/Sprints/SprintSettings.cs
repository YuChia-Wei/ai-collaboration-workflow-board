using Avalonia.Controls;
using Avalonia.Media;
using SprintSources.Http;
using static WorkflowBoard.Desktop.Ui;
using static WorkflowBoard.Desktop.SprintVisuals;

namespace WorkflowBoard.Desktop;

internal sealed partial class ExternalSprintView
{
    private async Task EditTemplatesAsync()
    {
        try
        {
            var editor = new EditDialog("templates.json", "檢查並儲存", 582, "Task 範本") { Width = 880, MinWidth = 670 };
            _ = new SprintTemplateEditor(_profile, editor);
            if (await editor.ShowDialog<bool>(_host)) Status("已更新 Task 範本。下次開單與 CLI 預覽都會使用新內容。");
        }
        catch (Exception) { Status("無法讀取範本，請檢查本機資料夾及檔案權限。", true); }
    }

    private async Task ConfigureAsync()
    {
        try
        {
            var dialog = new EditDialog(_git ? "GitHub" : "Azure DevOps Server", "套用設定", 615, "連線設定")
                { Width = 780, MinWidth = 650 };
            var initial = _git ? _profile.GitHub.Mode : _profile.Azure.Mode;
            var modes = new List<Option<string>>
            {
                new("Mock", "離線模擬 · 清除此來源已保存的 PAT"),
                new("ReadOnly", "實際連線 · 唯讀")
            };
            if (!_git) modes.Add(new("Write", "實際連線 · 可建立 Task 與移動卡片"));
            var mode = Choice(modes, "ProviderMode", "連線模式");
            mode.SelectedIndex = modes.FindIndex(m => m.Value == initial);
            string Mode() => ((Option<string>)mode.SelectedItem!).Value;
            var modeGroup = dialog.FieldGroup("連線模式", mode);
            var pat = Field("變更來源或讀寫模式時請重新輸入", "ProviderPat");
            pat.PasswordChar = '●';
            pat.MaxLength = 1024;
            pat.IsUndoEnabled = false;
            var remember = Identify(new CheckBox
            {
                Content = "為 CLI 保存在 Windows 認證管理員（目前使用者）",
                IsChecked = _profile.Remembered(_git), IsEnabled = OperatingSystem.IsWindows()
            }, "RememberPat", "加密保存 PAT");
            var connectionFields = new List<Control>();
            StackPanel ConnectionField(string label, Control control)
            {
                var field = dialog.FieldGroup(label, control);
                connectionFields.Add(field);
                return field;
            }
            void Pair(Control first, Control second) => dialog.Add(Across("*,14,*", first, new Border(), second));
            Action save;
            if (_git)
            {
                var value = _profile.GitHub;
                var repo = Field("owner/repository", "Repository", value.Repository);
                var url = Field("https://github.com/orgs/…/projects/1", "ProjectUrl", value.ProjectUrl);
                var status = Field("Status", "StatusField", value.StatusField);
                var iteration = Field("Iteration", "IterationField", value.IterationField);
                Pair(modeGroup, ConnectionField("GitHub.com 儲存庫", repo));
                dialog.Add(ConnectionField("Project 網址（選填，留空只讀取 Issues）", url));
                Pair(ConnectionField("狀態欄名", status), ConnectionField("迭代欄名", iteration));
                dialog.Add(ConnectionField("個人存取權杖（PAT）", pat));
                save = () => _profile.Save(new GitHubSettings(Mode(), Value(repo), Value(url), Value(status), Value(iteration)),
                    pat.Text ?? "", remember.IsChecked == true);
            }
            else
            {
                var value = _profile.Azure;
                if (value.Team != "" && value.Mode != "Mock") pat.PlaceholderText = "套用新版的專案連線時，請重新輸入 PAT";
                else if (value.Saved || _profile.HasSession(false)) pat.PlaceholderText = "同一連線可留空沿用 PAT";
                var collection = Field("https://server/tfs/DefaultCollection", "CollectionUrl", value.Collection);
                var suffix = Field("網址已含集合可留空", "CollectionName");
                var version = Choice(new[] { "7.0", "7.1", "6.0" }, "ApiVersion", "API 版本");
                version.SelectedItem = value.Version;
                var connection = Across("*,14,*", modeGroup, new Border(),
                    ConnectionField("REST API 版本（Server 2022 可先試 7.0）", version));
                var address = Across("2*,14,*", ConnectionField("集合網址（HTTPS，含虛擬目錄）", collection),
                    new Border(), ConnectionField("Collection（選填）", suffix));
                dialog.Add(Section(Column(9, Step("01", "伺服器與連線模式"), connection, address)));
                var picker = new AzurePicker(_profile, value, mode, version, collection, suffix, pat, remember);
                dialog.Add(Section(Column(8, Step("02", "驗證與專案"),
                    ConnectionField("PAT · 輸入後自動讀取專案，僅使用上方網址", pat), picker.View)));
                connectionFields.Add(picker.View);
                dialog.Closed += (_, _) => picker.Close();
                save = picker.Save;
            }
            dialog.Add(Section(Column(5, _git ? Text("存取權限", 16, Ink, true) : Step("03", "存取權限"),
                remember, Paragraph("未勾選時，PAT 只在此工作區沿用到程式關閉。取消勾選並套用會清除已存認證。", 13))));
            void ShowConnection()
            {
                var live = mode.SelectedItem is Option<string> { Value: not "Mock" };
                foreach (var control in connectionFields) control.IsEnabled = live;
                remember.IsEnabled = live && OperatingSystem.IsWindows();
                if (!live) pat.Text = "";
            }
            mode.SelectionChanged += (_, _) => ShowConnection();
            ShowConnection();
            dialog.Submit = () => { save(); return Task.FromResult<string?>(null); };
            var saved = await dialog.ShowDialog<bool>(_host);
            pat.Text = "";
            if (saved)
            {
                _iteration = null;
                _criteria.Clear();
                _number.Text = "";
                _search.Text = "";
                await LoadAsync();
            }
        }
        catch (Exception) { Status("無法開啟連線設定，請檢查本機設定檔。", true); }
    }

    private static string Value(TextBox input) => input.Text?.Trim() ?? "";
}
