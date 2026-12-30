using Avalonia.Controls;
using SourceObservation.Applications.Sprints;
using static WorkflowBoard.Desktop.Ui;

namespace WorkflowBoard.Desktop;

internal sealed class WorkItemFilters
{
    private SprintFilterIndex _index = new([]);
    private string _area = "", _who = "", _type = "";

    public void Clear() => _area = _who = _type = "";

    public Control Controls(AzureItem[] rows, TextBox search, Action changed)
    {
        _index = new(rows);
        var types = new[] { "全部類型", "Epic", "Feature", "User Story", "Bug", "Task" }
            .Concat(rows.Select(i => i.Type)).Distinct().ToArray();
        var type = Choice(types, "RemoteType", "類型");
        type.SelectedIndex = Math.Max(0, Array.IndexOf(types, _type));
        _type = type.SelectedIndex == 0 ? "" : _type;
        var clearing = false;
        var area = Editable(_index.Areas, _area, "RemoteArea", "Area", "全部區域（含子區域）", v => _area = v);
        var who = Editable(_index.People, _who, "RemoteAssignee", "指派人", "姓名、帳號或未指派", v => _who = v);
        type.SelectionChanged += (_, _) =>
        {
            _type = type.SelectedIndex < 1 ? "" : type.SelectedItem?.ToString() ?? "";
            if (!clearing) changed();
        };
        var clear = Button("清除篩選", "link", "ClearRemoteFilters", () =>
        {
            clearing = true;
            Clear();
            search.Text = "";
            area.SelectedIndex = who.SelectedIndex = -1;
            area.Text = who.Text = "";
            type.SelectedIndex = 0;
            clearing = false;
            changed();
        });
        return Across("Auto,8,*,12,Auto,8,*,12,Auto,8,150,8,Auto",
            Text("Area", 13, Muted, true), new Border(), area, new Border(),
            Text("指派人", 13, Muted, true), new Border(), who, new Border(),
            Text("類型", 13, Muted, true), new Border(), type, new Border(), clear);

        ComboBox Editable(IEnumerable<string> items, string value, string id, string name, string hint, Action<string> set)
        {
            var box = Choice(items, id, name);
            box.IsEditable = true;
            box.SelectedIndex = -1;
            box.PlaceholderText = hint;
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
