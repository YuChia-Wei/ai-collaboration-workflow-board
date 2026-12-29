using Avalonia.Controls;
using ProductBacklog.Domains;
using ProductRegistry.Applications;
using static WorkflowBoard.Desktop.Ui;

namespace WorkflowBoard.Desktop;

public sealed partial class MainWindow
{
    private async void EditProduct(ProductSummary? existing)
    {
        if (!_newProduct.IsEnabled || !await CanLeaveAsync()) return;
        var dialog = new EditDialog(existing == null ? "建立產品" : "產品改名");
        var input = Field("輸入產品名稱", "ProductName", existing?.Name);
        var id = existing?.Id ?? Guid.NewGuid();
        var revision = existing?.Revision ?? 0;
        var current = Paragraph(existing == null ? "每個產品都有自己的待辦、Sprint 和工作流。" :
            $"產品 {Short(id)}   ·   目前名稱 {existing.Name}");
        dialog.Add(current);
        dialog.AddField("產品名稱", input, true);
        var check = Ui.Button("重新讀取目前名稱並保留輸入", "link", "ReloadName");
        check.IsVisible = false;
        check.Click += async (_, _) =>
        {
            try
            {
                var latest = (await _workspace.ReadAsync(id)).Product;
                revision = latest.Revision;
                current.Text = $"產品 {Short(id)}  ·  目前名稱 {latest.Name}  ·  v{revision}。請比較後再儲存。";
                check.IsVisible = false;
                input.Focus();
            }
            catch (Exception error) { current.Text = error.Message; }
        };
        dialog.Add(check);
        dialog.Submit = async () =>
        {
            if (check.IsVisible) return "請先重新讀取名稱。";
            if (string.IsNullOrWhiteSpace(input.Text)) return "請輸入產品名稱。";
            if ((await _workspace.PendingAsync()).Count > 0) return PendingHint;
            var receipt = await _workspace.ChangeProductAsync(new ProductChange(id, Guid.NewGuid(), revision,
                input.Text, existing == null ? RegistrationAction.Create : RegistrationAction.Rename));
            if (receipt.Accepted) return null;
            check.IsVisible = receipt.Error == "revision_conflict";
            return check.IsVisible ? "另一個視窗已修改產品，你輸入的名稱仍在。" : receipt.Error ?? "未接受本次操作。";
        };
        if (await dialog.ShowDialog<bool>(this))
        {
            _search.Text = "";
            if (existing == null) _section = "backlog";
            await LoadAsync(id, true, existing == null ? "產品已建立" : "產品名稱已更新");
        }
    }

    private const string PendingHint = "上次送出的結果仍待確認。請先回到「核對操作」查詢原回條。";

    private async Task<string?> SubmitChange(DesktopSnapshot data, PlanningChange change, Action? stale = null)
    {
        if ((await _workspace.PendingAsync()).Count > 0) return PendingHint;
        var revision = change is CalendarChange ? data.Backlog.CalendarRevision : data.Backlog.Revision;
        var result = await _workspace.ExecuteAsync(data.Product.Id, Guid.NewGuid(), revision, change);
        if (result.Accepted) return null;
        if (result.Status == 409 && result.Revision != revision)
        {
            stale?.Invoke();
            return stale == null ? "其他視窗已修改資料。請重新整理後再編輯。" : "另一個視窗已修改待辦，請先比較目前版本。";
        }
        return result.Error ?? "未儲存這次變更，請重新整理後確認。";
    }

    private async Task<bool> SavePlanningAsync(DesktopSnapshot data, PlanningChange change)
    {
        if (_writing || data != _current) return false;
        _writing = true;
        _page.IsEnabled = _top.IsEnabled = _products.IsEnabled = _newProduct.IsEnabled = false;
        try
        {
            var error = await SubmitChange(data, change);
            if (error != null) { Notify(error, true); return false; }
            if (!_closed) await LoadAsync(data.Product.Id, false, "變更已儲存");
            return true;
        }
        catch (Exception error) { Notify(error.Message, true); return false; }
        finally
        {
            _writing = false;
            _page.IsEnabled = _top.IsEnabled = _products.IsEnabled = _newProduct.IsEnabled = true;
        }
    }

    private async Task ResolvePendingAsync(bool manual)
    {
        try
        {
            var entries = await _workspace.PendingAsync();
            if (entries.Count == 0)
            {
                if (manual) Notify("所有操作都已核對。");
                return;
            }
            foreach (var pending in entries)
            {
                if (_closed) return;
                var result = await _workspace.RecoverAsync(pending);
                if (_closed) return;
                var message = result.Accepted switch
                {
                    true => "原操作已完成，無需再送出。",
                    false => "原操作未通過。" + result.Error,
                    null => "找不到已完成的回條。可使用原識別和原內容重送，或稍後回來核對。"
                };
                var dialog = new EditDialog("核對操作", result.Accepted == null ? "重送原操作" : "知道了");
                dialog.Add(Paragraph($"產品 {Short(pending.ProductId)}  ·  {pending.SubmittedAt.ToLocalTime():g}"));
                dialog.Add(Paragraph(pending.Description, 16, Ink));
                dialog.Add(Paragraph(message));
                if (await dialog.ShowDialog<bool>(this) && result.Accepted == null)
                    result = await _workspace.RecoverAsync(pending, true);
                if (result.Accepted == null) { Notify(PendingHint, true); return; }
                await LoadAsync(pending.ProductId, true);
                Notify(result.Accepted == true ? "已核對成功回條" : "原操作遭拒，" + result.Error, result.Accepted == false);
            }
        }
        catch (FileNotFoundException) { Notify("核對中的檔案已不存在，請重新整理並再次核對。", true); }
        catch (Exception e) { Notify("核對操作時發生錯誤。" + e.Message, true); }
    }

    private async void CreateExample()
    {
        if (_writing) return;
        _writing = true;
        _page.IsEnabled = _newProduct.IsEnabled = false;
        var id = Guid.NewGuid();
        try
        {
            if ((await _workspace.PendingAsync()).Count > 0) { Notify(PendingHint, true); return; }
            var receipt = await _workspace.ChangeProductAsync(
                new ProductChange(id, Guid.NewGuid(), 0, "預約服務", RegistrationAction.Create));
            if (!receipt.Accepted) throw new InvalidOperationException(receipt.Error);
            var epic = Guid.NewGuid();
            var feature = Guid.NewGuid();
            var story = Guid.NewGuid();
            var task = Guid.NewGuid();
            var sprint = Guid.NewGuid();
            var today = DateOnly.FromDateTime(DateTime.Today);
            int revision = 0;
            PlanningChange[] changes =
            [
                new CreateSprint(sprint, "Sprint 01", today, 2, today.DayOfWeek == DayOfWeek.Sunday ? 7 : (int)today.DayOfWeek),
                new CreateStoryWithParents(story, "查看本週可預約的時段", feature, "線上掛號", epic,
                    "門診預約", "讓病人先選日期，再查看可預約的醫師與時段。", sprint),
                new CreateBacklogItem(task, "Task", "整理門診時段與剩餘名額", ParentId: story, SprintId: sprint),
                new CreateBacklogItem(Guid.NewGuid(), "Task", "設計無空位的提示", ParentId: story, SprintId: sprint),
                new CreateBacklogItem(Guid.NewGuid(), "User Story", "訂閱候補通知", ParentId: feature),
                new CreateBacklogItem(Guid.NewGuid(), "Bug", "跨月時顯示前一日", RelatedStoryId: story,
                    ExpectedBehavior: "顯示下個月一號", ActualBehavior: "仍顯示上個月最後一天"),
                new TransitionBacklogItem(epic, "active"),
                new TransitionBacklogItem(feature, "active"),
                new TransitionBacklogItem(story, "active"),
                new TransitionBacklogItem(task, "active"),
                new TransitionBacklogItem(task, "done")
            ];
            foreach (var change in changes)
            {
                var item = await _workspace.ExecuteAsync(id, Guid.NewGuid(), change is CalendarChange ? 0 : revision, change);
                if (!item.Accepted) throw new InvalidOperationException(item.Error);
                if (change is not CalendarChange) revision = item.Revision;
            }
            await LoadAsync(id, true, "已建立範例產品。選取待辦可查看內容與狀態歷史。");
            if (_current?.Product.Id == id) SelectItem(story);
        }
        catch (Exception e)
        {
            await LoadAsync(id, true);
            Notify("範例未完整建立，已保存的資料仍會保留。" + e.Message, true);
        }
        finally { _writing = false; _page.IsEnabled = _newProduct.IsEnabled = true; }
    }
}
