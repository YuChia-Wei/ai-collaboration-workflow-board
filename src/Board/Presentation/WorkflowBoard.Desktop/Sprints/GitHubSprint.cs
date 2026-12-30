using Avalonia;
using Avalonia.Controls;
using SourceObservation.Applications.Sprints;
using static WorkflowBoard.Desktop.Ui;

namespace WorkflowBoard.Desktop;

internal sealed partial class ExternalSprintWindow
{
    private void ShowGitHub(GitHubBoard data)
    {
        _scope.Text = data.Repository + (data.Project == null ? "    /    僅 Issues" : "    /    " + data.Project);
        ToolTip.SetTip(_scope, _scope.Text);
        var sprints = data.Issues.Select(i => i.Iteration).Where(i => !string.IsNullOrEmpty(i)).Distinct().ToArray();
        var picker = Choice(new[] { "全部迭代" }.Concat(sprints).Append("未排期"), "GitHubIteration", "GitHub 迭代");
        picker.IsEnabled = data.Project != null;
        var filter = Field("搜尋 Issue、單號、指派人或狀態", "GitHubSearch");
        _gitSearch = filter;
        _selection.Child = Across("230,12,*", picker, new Border(), filter);
        _board.MinWidth = 810;
        const int pageSize = 40;
        var pages = new PageControls(_filters, pageSize);
        void Render()
        {
            var text = Value(filter).TrimStart('#');
            var filtered = data.Issues.Where(i =>
                (picker.SelectedIndex == 0 || (picker.SelectedIndex == sprints.Length + 1
                    ? string.IsNullOrEmpty(i.Iteration) : i.Iteration == picker.SelectedItem?.ToString())) &&
                $"{i.Number} {i.Title} {i.State} {i.ProjectStatus} {i.Assignees}".Contains(text, StringComparison.OrdinalIgnoreCase)).ToArray();
            _board.Children.Clear();
            _scroll.Offset = default;
            pages.Update(filtered.Length);
            const string widths = "*,105,160,150,150";
            var title = Across(widths, Text($"Issue   ·   {filtered.Length}", 13, Muted, true),
                Text("開關", 13, Muted, true), Text("Project 狀態", 13, Muted, true),
                Text("迭代", 13, Muted, true), Text("指派人", 13, Muted, true));
            title.Margin = new Thickness(14, 0);
            _board.Children.Add(title);
            foreach (var issue in filtered.Skip(pages.Offset).Take(pageSize))
            {
                var project = data.Project == null ? "—" : !issue.InProject ? (data.Partial ? "未知" : "未加入")
                    : string.IsNullOrEmpty(issue.ProjectStatus) ? "未設定" : issue.ProjectStatus;
                var name = Paragraph($"#{issue.Number}   {issue.Title}", 14, Ink);
                name.Margin = new Thickness(0, 0, 12, 0);
                if (issue.Url.Length > 0) ToolTip.SetTip(name, issue.Url);
                _board.Children.Add(Card(Across(widths, name, Tag(issue.State),
                    Text(project), Text(issue.Iteration ?? "—"), Text(Person(issue.Assignees))), 14));
            }
            if (filtered.Length == 0) _board.Children.Add(Paragraph(data.Partial ? "已取得的資料中沒有符合的 Issue。" : "沒有符合的 Issue。"));
            Status((data.Partial ? "來源未完整讀取，未列出的項目或 Project 歸屬仍未知。  " : "") +
                $"唯讀   ·   共讀取 {data.Issues.Length} 張 Issue，排除 Pull Request。", data.Partial);
        }
        pages.Changed += Render;
        filter.TextChanged += (_, _) => pages.Reset();
        picker.SelectionChanged += (_, _) => pages.Reset();
        Render();
    }
}
