using Avalonia.Controls;
using Avalonia.Layout;
using static WorkflowBoard.Desktop.SprintVisuals;
using SourceObservation.Applications.Sprints;
using static WorkflowBoard.Desktop.Ui;

namespace WorkflowBoard.Desktop;

internal sealed class WorkItemFilters
{
    private SprintFilterIndex _index = new([]);
    private string _area = "", _who = "", _type = "";

    public void Clear() => _area = _who = _type = "";

    public bool Active(string? query) => _area != "" || _who != "" || _type != "" || !string.IsNullOrWhiteSpace(query);

    public Control Controls(AzureItem[] rows, TextBox search, Action changed, out Action clearAll)
    {
        _index = new(rows);
        var types = new[] { "全部類型", "Epic", "Feature", "User Story", "Bug", "Task" }
            .Concat(rows.Select(i => i.Type)).Distinct().ToArray();
        var type = Choice(types, "RemoteType", "類型");
        type.SelectedIndex = Math.Max(0, Array.IndexOf(types, _type));
        _type = type.SelectedIndex == 0 ? "" : _type;
        var clearing = false;
        var area = Editable(_index.Areas, _area, "RemoteArea", "Area", "全部區域", v => _area = v);
        var who = Editable(_index.People, _who, "RemoteAssignee", "指派人", "全部指派人", v => _who = v);
        type.SelectionChanged += (_, _) =>
        {
            _type = type.SelectedIndex < 1 ? "" : type.SelectedItem?.ToString() ?? "";
            if (!clearing) changed();
        };
        clearAll = () =>
        {
            clearing = true;
            Clear();
            search.Text = "";
            area.SelectedIndex = who.SelectedIndex = -1;
            area.Text = who.Text = "";
            type.SelectedIndex = 0;
            clearing = false;
            changed();
        };
        var clear = Button("清除篩選", "link", "ClearRemoteFilters", clearAll);
        clear.VerticalAlignment = VerticalAlignment.Bottom;
        return Across("1.15*,10,*,10,*,10,144,8,Auto", FieldLabel("搜尋", search), new Border(),
            FieldLabel("Area", area), new Border(), FieldLabel("指派人", who), new Border(),
            FieldLabel("類型", type), new Border(), clear);

        ComboBox Editable(IEnumerable<string> items, string value, string id, string name, string hint, Action<string> set)
        {
            var box = Choice(items, id, name);
            box.IsEditable = true;
            ToolTip.SetTip(box, name == "Area" ? "輸入部分路徑，選擇整個區域時包含子區域。" : "輸入姓名、帳號或未指派。");
            box.SelectedIndex = -1;
            box.PlaceholderText = hint;
            box.PlaceholderForeground = Paint(Muted);
            box.Text = value;
            box.PropertyChanged += (_, e) =>
            {
                if (e.Property != ComboBox.TextProperty || clearing) return;
                set(box.Text?.Trim() ?? "");
                changed();
            };
            return box;
        }
    }

    public Func<AzureItem, bool> Predicate(string query) => _index.Predicate(_area, _who, _type, query);
}
