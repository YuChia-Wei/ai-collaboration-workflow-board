using Avalonia;
using Avalonia.Controls;
using Avalonia.Layout;
using Avalonia.Media;
using SourceObservation.Applications.Sprints;
using SprintSources.Http;
using static WorkflowBoard.Desktop.SprintVisuals;
using static WorkflowBoard.Desktop.Ui;

namespace WorkflowBoard.Desktop;

// Edit the existing contract in memory. Raw JSON remains available for all optional fields.
internal sealed class SprintTemplateEditor
{
    private readonly StackPanel _content = Column(10);
    private readonly TextBox _json;
    private readonly Button _toggle = Button("進階 JSON", "", "AdvancedTemplate");
    private readonly TextBlock _error = Paragraph("", 13, "#A32E23");
    private TaskTemplate[]? _templates;
    private int _selected;
    private bool _changed;
    private bool _raw;
    private int? _removing;

    public SprintTemplateEditor(SprintProfile profile, EditDialog dialog)
    {
        var original = profile.TemplateText();
        _json = Field("範本 JSON", "TemplateJson", original);
        _json.AcceptsReturn = true;
        _json.Height = 380;
        _json.Background = Brushes.White;
        _json.FontFamily = new FontFamily("Consolas, Microsoft JhengHei UI");
        _toggle.Click += (_, _) =>
        {
            if (_raw) UseForm();
            else
            {
                if (_changed) _json.Text = SprintProfile.FormatTemplates(_templates!);
                UseJson();
            }
        };
        var tip = Paragraph("桌面與 CLI 共用。標題可使用 {id}、{title}，標籤以分號分隔。請勿填入密碼。", 13);
        tip.VerticalAlignment = VerticalAlignment.Center;
        dialog.Add(Across("*,14,Auto", tip, new Border(), _toggle));
        dialog.Add(_content);
        dialog.Add(_error);
        dialog.TrackChanges(() => _changed || _json.Text != original);
        dialog.Submit = () =>
        {
            if (profile.TemplateText() != original)
                throw new SprintFault("範本已由其他視窗修改，請重新開啟範本。");
            profile.SaveTemplates(_raw || !_changed ? _json.Text ?? "" : SprintProfile.FormatTemplates(_templates!));
            return Task.FromResult<string?>(null);
        };
        UseForm();
    }

    private void UseJson()
    {
        if (_json.Parent is Panel parent) parent.Children.Remove(_json);
        _raw = true;
        _content.Children.Clear();
        _toggle.Content = "表單編輯";
        Identify(_toggle, "AdvancedTemplate", "表單編輯");
        _content.Children.Add(Section(Column(9,
            Paragraph("設定代號、適用類型、剩餘工時、活動與說明。切回表單時會驗證內容。", 13), _json)));
    }

    private void UseForm()
    {
        try
        {
            _templates = SprintProfile.ParseTemplates(_json.Text ?? "");
            _selected = Math.Min(_selected, _templates.Length - 1);
            _raw = false;
            _removing = null;
            _error.Text = "";
            _toggle.Content = "進階 JSON";
            Identify(_toggle, "AdvancedTemplate", "進階 JSON");
            BuildForm();
        }
        catch (SprintFault fault)
        {
            if (!_raw) UseJson();
            _error.Text = fault.Message;
        }
    }

    private void BuildForm()
    {
        var all = _templates!;
        var form = all[_selected];
        _content.Children.Clear();
        var picker = Choice(all.Select(t => new Option<string>(t.Id, t.Id + "  ·  " + t.Name)),
            "SelectTemplate", "選擇範本");
        picker.SelectedIndex = _selected;
        picker.SelectionChanged += (_, _) =>
        {
            if (picker.SelectedIndex < 0 || _selected == picker.SelectedIndex) return;
            _selected = picker.SelectedIndex;
            _removing = null;
            BuildForm();
        };
        var current = _selected;
        var name = Bind("範本名稱", "TemplateName", form.Name, v => all[current] = all[current] with { Name = v });
        var summary = Across("*,12,*,12,Auto", FieldLabel("選擇範本", picker), new Border(), FieldLabel("範本名稱", name),
            new Border(), FieldLabel("適用類型", Tag(string.Join(" / ", form.ParentTypes))));
        _content.Children.Add(Section(summary));
        var rows = form.Tasks;
        var append = Button("新增 Task 列", "sprintQuick", "AppendTask", () =>
        {
            var n = 1;
            while (rows.Any(r => r.Key == $"task-{n}")) n++;
            UpdateRows([.. rows, new TemplateTask($"task-{n}", "")]);
        });
        append.IsEnabled = rows.Length < 20;
        _content.Children.Add(Across("*,Auto", Text($"預設 Task    {rows.Length} / 20", 16, Ink, true), append));
        for (var i = 0; i < rows.Length; i++) AddRow(rows, i);
    }

    private void UpdateRows(TemplateTask[] rows)
    {
        _templates![_selected] = _templates[_selected] with { Tasks = rows };
        _removing = null;
        _changed = true;
        BuildForm();
    }

    private void AddRow(TemplateTask[] rows, int index)
    {
        var n = index + 1;
        var row = rows[index];
        var title = Bind("Task 標題 " + n, "TemplateTitle-" + n, row.Title,
            v => rows[index] = rows[index] with { Title = v });
        var tags = Bind("標籤 " + n, "TemplateTags-" + n, row.Tags,
            v => rows[index] = rows[index] with { Tags = v });
        var who = Bind("留空則不指定人員", "TemplateWho-" + n, row.AssignedTo ?? "",
            v => rows[index] = rows[index] with { AssignedTo = v });
        who.Width = 220;
        who.IsVisible = row.AssignedTo != null;
        var inherit = Identify(new CheckBox { Content = "沿用父項指派人", IsChecked = row.AssignedTo == null },
            "Inherit-" + n, "沿用父項指派人 " + n);
        inherit.IsCheckedChanged += (_, _) =>
        {
            _changed = true;
            who.IsVisible = inherit.IsChecked != true;
            rows[index] = rows[index] with { AssignedTo = who.IsVisible ? who.Text ?? "" : null };
        };
        var remove = Button(_removing == index ? "確認移除" : "移除第 " + n + " 列", "link", "RemoveTask-" + n, () =>
        {
            if (_removing == index) UpdateRows(rows.Where((_, i) => i != index).ToArray());
            else { _removing = index; BuildForm(); }
        });
        remove.IsEnabled = rows.Length > 1;
        var options = Row(10, inherit, who);
        if (_removing == index)
            options.Children.Add(Button("保留", "", "KeepTask-" + n, () => { _removing = null; BuildForm(); }));
        if (row.RemainingWork != null) options.Children.Add(Text($"剩餘工時 {row.RemainingWork}", 13, Muted));
        var inputs = Across("85,10,*,10,125,10,Auto", Tag(row.Key), new Border(), FieldLabel("Task 標題 " + n, title),
            new Border(), FieldLabel("標籤", tags), new Border(), remove);
        _content.Children.Add(Section(Column(7, inputs, options)));
    }

    private TextBox Bind(string label, string id, string value, Action<string> update)
    {
        var box = Field(label, id, value);
        box.PropertyChanged += (_, e) =>
        {
            if (e.Property != TextBox.TextProperty) return;
            update(box.Text ?? "");
            _changed = true;
        };
        return box;
    }
}
