using System.Security.Cryptography;
using System.Text.Json;

namespace SourceObservation.Applications.Sprints;

public sealed class QuickTasks(IAzureBoards source, ITaskAttempts attempts)
{
    public Task<TaskPlan> PreviewAsync(int parentId, TaskFields[] fields, CancellationToken token = default) =>
        PreviewAsync(parentId, _ => fields, token);

    // Expand CLI templates and check duplicates against one parent snapshot, including all direct children.
    public async Task<TaskPlan> PreviewAsync(int parentId, Func<AzureItem, TaskFields[]> select, CancellationToken token = default)
    {
        var parent = await source.ParentAsync(parentId, token);
        if (parent.Item.Id != parentId || !TaskTemplates.IsParent(parent.Item.Type))
            throw new SprintFault("只能在指定的 User Story 或 Bug 下建立 Task。");

        var rows = TaskTemplates.Normalize(select(parent.Item));
        var tasks = rows.Select(row =>
        {
            var existing = parent.Children.FirstOrDefault(c => c.Type == "Task" &&
                string.Equals(c.Title.Trim(), row.Title, StringComparison.OrdinalIgnoreCase));
            return new PlannedTask(row, existing?.Id, existing == null && attempts.Pending(source.Scope, parentId, row.Title));
        }).ToArray();
        var bytes = JsonSerializer.SerializeToUtf8Bytes(new { source.Scope, source.CanWrite, parent.Item, tasks });
        return new(source.Scope, parent.Item, tasks, Convert.ToHexStringLower(SHA256.HashData(bytes)), source.CanWrite);
    }

    // This is a separate, explicit human decision after checking the remote project. It never creates a task.
    public async Task ConfirmAbsentAsync(TaskPlan preview, string key, CancellationToken token = default)
    {
        using var lease = attempts.Acquire();
        var plan = await PreviewAsync(preview.Parent.Id, preview.Tasks.Select(t => t.Fields).ToArray(), token);
        var row = plan.Tasks.SingleOrDefault(t => t.Fields.Key == key);
        if (!source.CanWrite || plan.Confirmation != preview.Confirmation || row is not { NeedsReview: true })
            throw new SprintFault("狀態已變更，請重新核對。");
        attempts.Finish(source.Scope, plan.Parent.Id, row.Fields.Title);
    }

    public Task<TaskResult[]> ApplyAsync(int parentId, TaskFields[] fields, string confirmation,
        CancellationToken token = default) => ApplyAsync(parentId, _ => fields, confirmation, token);

    public async Task<TaskResult[]> ApplyAsync(int parentId, Func<AzureItem, TaskFields[]> select, string confirmation,
        CancellationToken token = default)
    {
        if (!source.CanWrite) throw new SprintFault("此連線為唯讀，無法建立 Task。");
        using var lease = attempts.Acquire();
        var plan = await PreviewAsync(parentId, select, token);
        if (plan.Confirmation != confirmation)
            throw new SprintFault("來源、父項或 Task 已變更。請核對最新資料並重新預覽。");

        // Validate the entire batch before sending the first create. There is no transaction across remote creates.
        if (plan.Tasks.FirstOrDefault(row => row.NeedsReview) is { } pending)
            throw new SprintFault($"「{pending.Fields.Title}」上次結果不明，請先到 Azure DevOps 核對子項，勿重複送出。", true);
        foreach (var row in plan.Tasks.Where(row => row.ExistingId == null))
        {
            await source.ValidateAsync(parentId, row.Fields, token);
        }
        if (plan.Tasks.Any(row => row.ExistingId == null) &&
            (await PreviewAsync(parentId, select, token)).Confirmation != confirmation)
            throw new SprintFault("欄位驗證期間來源內容已變更，尚未開單。請重新預覽。");

        var results = new List<TaskResult>();
        bool stopped = false;
        foreach (var row in plan.Tasks)
        {
            var task = row.Fields;
            TaskResult Outcome(string status, int? id = null, string? message = null) =>
                new(task.Key, task.Title, status, id, message);

            if (row.ExistingId is int existing)
            {
                attempts.Finish(plan.Scope, parentId, task.Title);
                results.Add(Outcome("existing", existing));
            }
            else if (stopped || token.IsCancellationRequested) results.Add(Outcome("notSent"));
            else
            {
                try
                {
                    attempts.Start(plan.Scope, parentId, task.Title);
                }
                catch (Exception error) when (error is IOException or UnauthorizedAccessException)
                {
                    results.Add(Outcome("notSent", message: "無法記錄本次操作，請確認資料目錄權限。"));
                    stopped = true;
                    continue;
                }
                try
                {
                    var id = await source.CreateAsync(parentId, task, token);
                    results.Add(Outcome("created", id));
                    attempts.Finish(plan.Scope, parentId, task.Title);
                }
                catch (SprintFault error)
                {
                    stopped = true;
                    if (!error.Uncertain) attempts.Finish(plan.Scope, parentId, task.Title);
                    results.Add(Outcome(error.Uncertain ? "unknown" : "rejected", message: error.Message));
                }
                catch (Exception error) when (error is OperationCanceledException or IOException or UnauthorizedAccessException)
                {
                    stopped = true;
                    if (results.LastOrDefault()?.Key != task.Key)
                        results.Add(Outcome("unknown", message: "操作中斷，請先核對子項。"));
                }
            }
        }
        return results.ToArray();
    }
}
