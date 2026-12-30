using Avalonia.Automation;
using Avalonia.Controls;
using Avalonia.Interactivity;
using Avalonia.VisualTree;
using Microsoft.Data.Sqlite;
using WorkRecords.Applications;
using Xunit;

namespace WorkflowBoard.Desktop.Tests;

public sealed partial class DesktopJourneyTests
{
    private static async Task ExerciseFeaturesAsync()
    {
        var directory = Directory.CreateTempSubdirectory("desktop-features-");
        try
        {
            using var workspace = DesktopWorkspace.Open(directory.FullName);
            var window = new MainWindow(workspace);
            window.Show();
            await WhenSubmitting(window, "NewProduct", "ProductName", "門診服務");
            await WhenSubmitting(window, "AddItem", "ItemTitle", "週日門診");
            await Until(() => Find<ListBox>(window, "BacklogList")?.ItemCount == 1);
            var product = Assert.Single(await workspace.ListProductsAsync());
            var card = Assert.Single((await workspace.ReadAsync(product.Id)).Backlog.Items);
            await ExerciseWorkflowAsync(window);
            await ExerciseDeliveryAsync(window);
            await ExerciseRecordsAsync(window);
            window.Close();
            workspace.Dispose();

            using var reopened = DesktopWorkspace.Open(directory.FullName);
            var flow = Assert.Single(reopened.Storage.Collaboration.Overview(product.Id)["items"]!.AsArray());
            Assert.Equal("completed", (string?)flow!["status"]);
            Assert.Equal(card.Id.ToString(), (string?)Assert.Single(flow["pbis"]!.AsArray())!["item_id"]);
            var env = Assert.Single(reopened.Storage.Delivery.Get(product.Id).Environments);
            Assert.True(reopened.Storage.Delivery.GetItem(product.Id, card.Id, null, env.EnvironmentId).Deployed);
            var scope = new RecordScope(product.Id, true, "personal");
            var record = Assert.Single(reopened.Storage.Records.List(scope));
            Assert.Equal("completed", (string?)record!["status"]);
            Assert.Equal("班表已公告", (string?)Assert.Single(record["logs"]!.AsArray())!["text"]);
            var docId = Assert.Single(record["documents"]!.AsObject()).Key;
            var id = (string)record["id"]!;
            Assert.Equal("原始班表", (string?)reopened.Storage.Records.Document(scope, id, docId, 1)!["content"]);
            Assert.Equal("調整後的班表", (string?)reopened.Storage.Records.Document(scope, id, docId, 2)!["content"]);
            Assert.Empty(await reopened.PendingAsync());
        }
        finally
        {
            using var db = new SqliteConnection("Data Source=" + Path.Combine(directory.FullName, "workflow-board.sqlite"));
            SqliteConnection.ClearPool(db);
            directory.Delete(true);
        }
    }

    private static async Task ExerciseWorkflowAsync(Window window)
    {
        Click(window, "Tab-workflow");
        await PressFeatureAsync(window, "新增工作流");
        Enter(window, "工作流名稱", "確認排班");
        var page = Assert.Single(window.GetVisualDescendants().OfType<WorkflowPage>());
        Assert.True(page.HasUnsavedInput);
        Click(window, "Tab-delivery");
        await Until(() => window.OwnedWindows.Count > 0);
        var confirmation = Assert.IsType<EditDialog>(window.OwnedWindows.Single());
        Assert.Equal("捨棄未儲存的內容？", confirmation.Title);
        Click(confirmation, "Cancel");
        await Until(() => !confirmation.IsVisible);
        await FeatureReadyAsync(window, "建立工作流");
        Assert.Same(page, Assert.Single(window.GetVisualDescendants().OfType<FeaturePage>()));
        Assert.Contains("current", Widget<Button>(window, "Tab-workflow").Classes);
        Assert.Equal("確認排班", FeatureField<TextBox>(window, "工作流名稱").Text);
        await PressFeatureAsync(window, "重新讀取");
        await Until(() => window.OwnedWindows.Count > 0);
        Click(window.OwnedWindows.Single(), "Cancel");
        await FeatureReadyAsync(window, "建立工作流");
        Assert.Equal("確認排班", FeatureField<TextBox>(window, "工作流名稱").Text);
        Enter(window, "目標", "完成週日班表");
        FeatureField<ListBox>(window, "關聯需求（選填，可點選多項，最多 30 項）").SelectedIndex = 0;
        await PressFeatureAsync(window, "建立工作流");
        await FeatureReadyAsync(window, "儲存計畫");
        Assert.False(page.HasUnsavedInput);
        await PressFeatureAsync(window, "狀態看板");
        Enter(window, "篩選工作名稱或識別碼", "無符合的排班");
        await Until(() => FeatureButton(window, "儲存計畫")?.IsEffectivelyVisible != true);
        Assert.False(page.HasUnsavedInput);
        Click(window, "ExternalSprints");
        await Until(() => Find<Button>(window, "WorkspaceHome")?.IsEffectivelyVisible == true);
        Click(window, "WorkspaceHome");
        Assert.Equal("無符合的排班", FeatureField<TextBox>(window, "篩選工作名稱或識別碼").Text);
        await PressFeatureAsync(window, "清除工作篩選");
        await Until(() => FeatureButton(window, "儲存計畫")?.IsEffectivelyVisible == true);
        Enter(window, "任務清單", "比對時段");
        Enter(window, "共同完成條件", "勤務未衝突");
        await PressFeatureAsync(window, "儲存計畫");
        await PressFeatureAsync(window, "開始工作流");
        await PressFeatureAsync(window, "認領這項任務");
        await FeatureReadyAsync(window, "儲存進度");
        await CaptureAsync(window, "workflow-active");
        Enter(window, "進度或成果說明", "沒有重疊時段");
        await PressFeatureAsync(window, "確認符合條件並完成任務");
        await FeatureReadyAsync(window, "完成工作流");
        Enter(window, "工作流成果摘要", "已確認");
        await PressFeatureAsync(window, "完成工作流");
        await FeatureReadyAsync(window, "查看關聯歷程");
    }

    private static async Task ExerciseDeliveryAsync(Window window)
    {
        Click(window, "Tab-delivery");
        await PressFeatureAsync(window, "新增環境");
        Enter(window, "名稱", "驗收");
        await PressFeatureAsync(window, "儲存環境");
        await PressFeatureAsync(window, "新增交付草案");
        await FeatureReadyAsync(window, "儲存草案");
        FeatureField<ListBox>(window, "本機卡片（點選可多選，最多 30 張）").SelectedIndex = 0;
        Enter(window, "版本", "v1.2.0");
        Enter(window, "受領人", "診所");
        FeatureField<ComboBox>(window, "各張卡片的交付程度").SelectedIndex = 1;
        Enter(window, "共同成果說明", "已完成排班");
        await PressFeatureAsync(window, "儲存草案");
        await PressFeatureAsync(window, "登錄受領證據");
        Enter(window, "交付紀錄", "門診主任回覆已收到");
        await PressFeatureAsync(window, "確認交付");
        await PressFeatureAsync(window, "登錄這個版本的部署嘗試");
        FeatureField<ComboBox>(window, "嘗試結果").SelectedIndex = 1;
        Enter(window, "部署證據", "完成更新");
        await PressFeatureAsync(window, "儲存部署嘗試");
        await FeatureReadyAsync(window, "登錄環境讀回");
        await CaptureAsync(window, "delivery-pending");
        await PressFeatureAsync(window, "登錄環境讀回");
        Enter(window, "實際版本", "v1.2.0");
        Enter(window, "讀回證據", "版本頁顯示");
        await PressFeatureAsync(window, "儲存讀回");
        await FeatureReadyAsync(window, "登錄環境讀回");
    }

    private static async Task ExerciseRecordsAsync(Window window)
    {
        Click(window, "Tab-records");
        await PressFeatureAsync(window, "新增人工紀錄");
        Enter(window, "標題", "門診記事");
        Enter(window, "目標", "公告班表");
        Enter(window, "授權範圍", "週日");
        Enter(window, "下一步", "交接給櫃台");
        await PressFeatureAsync(window, "儲存紀錄");
        await FeatureReadyAsync(window, "新增日誌");
        Enter(window, "日誌內容", "班表已公告");
        await PressFeatureAsync(window, "新增日誌");
        await FeatureReadyAsync(window, "新增任務");
        Enter(window, "新任務", "確認公告");
        await PressFeatureAsync(window, "新增任務");
        await PressFeatureAsync(window, "開始這項任務");
        await PressFeatureAsync(window, "填寫結果並完成任務");
        Enter(window, "成果摘要", "公告正確");
        FeatureField<ComboBox>(window, "問題處理").SelectedIndex = 1;
        await PressFeatureAsync(window, "確認完成任務");
        await PressFeatureAsync(window, "新增文件");
        Enter(window, "名稱", "公告");
        Enter(window, "內容", "原始班表");
        await PressFeatureAsync(window, "儲存新版本");
        await PressFeatureAsync(window, "檢視或修訂");
        await PressFeatureAsync(window, "修訂最新版本");
        Assert.Equal("原始班表", FeatureField<TextBox>(window, "內容").Text);
        Enter(window, "內容", "調整後的班表");
        await PressFeatureAsync(window, "儲存新版本");
        await FeatureReadyAsync(window, "結案並記錄成果");
        await CaptureAsync(window, "records-open");
        await PressFeatureAsync(window, "結案並記錄成果");
        Enter(window, "成果摘要", "已張貼");
        FeatureField<ComboBox>(window, "問題處理").SelectedIndex = 1;
        await PressFeatureAsync(window, "確認結案");
        await FeatureReadyAsync(window, "檢視或修訂");
    }

    private static IEnumerable<T> FeatureControls<T>(Window window) where T : Control =>
        window.GetVisualDescendants().OfType<FeaturePage>().SelectMany(p => p.GetVisualDescendants()).OfType<T>();

    private static T FeatureField<T>(Window window, string label) where T : Control =>
        Assert.Single(FeatureControls<T>(window), c => AutomationProperties.GetName(c) == label);

    private static void Enter(Window window, string label, string text) => FeatureField<TextBox>(window, label).Text = text;

    private static Button? FeatureButton(Window window, string text) => FeatureControls<Button>(window)
        .FirstOrDefault(b => b.IsEffectivelyEnabled && b.Content is string label && text == label);

    private static Task FeatureReadyAsync(Window window, string text) =>
        Until(() => FeatureButton(window, text) is not null, "Missing active feature button '" + text + "'");

    private static async Task PressFeatureAsync(Window window, string text)
    {
        await FeatureReadyAsync(window, text);
        FeatureButton(window, text)!.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
    }
}
