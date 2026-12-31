using System.Text.RegularExpressions;

namespace SourceObservation.Applications.Sprints;

public static partial class TaskTemplates
{
    public static void Check(TaskTemplate[] templates)
    {
        if (templates is not { Length: >= 1 and <= 50 } ||
            templates.Any(t => t == null || !ValidKey(t.Id) || string.IsNullOrWhiteSpace(t.Name) ||
                t.ParentTypes is not { Length: > 0 } || t.ParentTypes.Any(p => !IsParent(p)) ||
                t.Tasks is not { Length: >= 1 and <= 20 } ||
                t.Tasks.Any(row => row == null || !ValidKey(row.Key) || string.IsNullOrWhiteSpace(row.Title) ||
                    row.RemainingWork < 0 || row.Tags == null) ||
                t.Tasks.DistinctBy(row => row.Key).Count() != t.Tasks.Length) ||
            templates.DistinctBy(t => t.Id).Count() != templates.Length)
            throw new SprintFault("請檢查範本。代號須唯一，父項須為 User Story 或 Bug，每份範本可放 1 至 20 筆 Task。");
    }

    public static bool IsParent(string type) => type is "User Story" or "Bug";

    public static TaskFields[] Expand(TaskTemplate template, AzureItem parent, string iteration,
        string? area = null, string? assignedTo = null, string[]? only = null)
    {
        if (!template.ParentTypes.Contains(parent.Type))
            throw new SprintFault("範本不適用這種父項。");
        if (only != null && (only.Length == 0 || only.Any(key => !template.Tasks.Any(row => row.Key == key))))
            throw new SprintFault("範本內沒有指定的 Task 代號。");
        string Render(string text) => text.Replace("{id}", parent.Id.ToString()).Replace("{title}", parent.Title);
        return template.Tasks.Where(row => only == null || only.Contains(row.Key))
            .Select(row => new TaskFields(row.Key, Render(row.Title), row.Tags, assignedTo ?? row.AssignedTo ?? parent.AssignedTo,
                iteration, area ?? parent.Area, row.RemainingWork, row.Activity,
                row.Description == null ? null : Render(row.Description))).ToArray();
    }

    internal static TaskFields[] Normalize(TaskFields[] fields)
    {
        if (fields is not { Length: >= 1 and <= 20 }) throw new SprintFault("請選擇 1 至 20 筆 Task。");
        var rows = fields.Select(f =>
        {
            if (!ValidKey(f.Key) || string.IsNullOrWhiteSpace(f.Title) || f.Title.Length > 255 ||
                string.IsNullOrWhiteSpace(f.Area) || string.IsNullOrWhiteSpace(f.Iteration) || f.RemainingWork < 0 ||
                new[] { f.Title, f.Tags, f.AssignedTo, f.Iteration, f.Area, f.Activity ?? "" }.Any(v => v == null || v.Any(char.IsControl)))
                throw new SprintFault("請檢查標題（1 至 255 字）、Area、迭代及非負的剩餘工時。欄位不可含控制字元。");
            return f with
            {
                Title = f.Title.Trim(), Area = f.Area.Trim(), Iteration = f.Iteration.Trim(), AssignedTo = f.AssignedTo.Trim(),
                Tags = string.Join("; ", f.Tags.Split(';', StringSplitOptions.TrimEntries | StringSplitOptions.RemoveEmptyEntries)
                    .Distinct(StringComparer.OrdinalIgnoreCase))
            };
        }).ToArray();
        if (rows.DistinctBy(r => r.Key).Count() != rows.Length ||
            rows.DistinctBy(r => r.Title, StringComparer.OrdinalIgnoreCase).Count() != rows.Length)
            throw new SprintFault("同一批 Task 的代號和標題不可重複。");
        return rows;
    }

    private static bool ValidKey(string key) => key is { Length: >= 1 and <= 64 } && Identifier().IsMatch(key);
    [GeneratedRegex(@"\A[A-Za-z0-9_-]+\z")]
    private static partial Regex Identifier();
}
