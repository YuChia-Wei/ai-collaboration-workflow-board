using System.Collections.Immutable;
using System.Globalization;
using System.Numerics;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.Primitives;
using Avalonia.Controls.Templates;
using Avalonia.Input;
using Avalonia.Layout;
using ProductBacklog.Domains;
using static WorkflowBoard.Desktop.Ui;

namespace WorkflowBoard.Desktop;

internal sealed class SprintPage : UserControl
{
    private static readonly string[] Weekdays = ["星期一", "星期二", "星期三", "星期四", "星期五", "星期六", "星期日"];
    private Func<bool>? _changed;

    public bool HasUnsavedInput => _changed?.Invoke() == true;

    public static Control Create(DesktopSnapshot snapshot, Func<CalendarChange, Task<bool>> save,
        Action<Guid> openItem, Action<string, bool> notify)
    {
        var plan = snapshot.Backlog;
        var periods = plan.Sprints;
        var settings = plan.SprintSettings;
        var today = DateOnly.FromDateTime(DateTime.Today);
        var calendar = SprintCalendar.Restore(snapshot.Product.Id, plan.CalendarRevision, settings, periods);
        var assigned = plan.Items.ToLookup(item => item.SprintId?.Value);
        var body = new SprintPage
        {
            HorizontalContentAlignment = HorizontalAlignment.Stretch,
            VerticalContentAlignment = VerticalAlignment.Stretch,
            Margin = new(0, 0, 12, 18)
        };
        var active = periods.FirstOrDefault(s => s.StartDate <= today && today <= s.EndDate)
            ?? periods.FirstOrDefault(s => today < s.StartDate) ?? periods.LastOrDefault();
        var selection = active is null ? 0 : periods.IndexOf(active) + 1;

        void Browse()
        {
            body._changed = null;
            var defaults = Button("預設週期", id: "SprintDefaults", click: () => Edit(defaultsOnly: true));
            var add = Button("建立 Sprint", "primary", "NewSprint", click: () => Edit());
            var summary = Column(4, Text($"Sprint 排程   ·   {periods.Count} 期", 18, bold: true),
                Text($"預設每 {settings.DurationWeeks} 週，{Weekdays[settings.StartWeekday - 1]}開始", 13, Muted));
            var heading = Across("*,Auto", summary, Row(8, defaults, add));

            var choices = periods.Select(s => $"{s.Name}   ·   {Range(s)}")
                .Prepend($"未排期   ·   {assigned[null].Count()} 張需求");
            var list = Choice(choices, "SprintSelection", "選擇 Sprint 或未排期需求");
            list.SelectedIndex = selection;
            var adjust = Button("調整日期", id: "AdjustSprint", click: () =>
            {
                if (selection > 0) Edit(periods[selection - 1]);
            });
            adjust.Margin = new Thickness(10, 0, 0, 0);
            var details = Column(8);
            var cards = Identify(new ListBox(), "SprintCards", "本期需求");
            cards.Classes.Add("backlog");
            cards.ItemTemplate = new FuncDataTemplate<Item>((item, _) =>
            {
                if (item is null) return null;
                var state = plan.Flows[item.Kind].States.First(s => s.Id == item.StateId);
                var button = Button(item.Title, id: "SprintCard-" + item.Id.ToString("N"), click: () => openItem(item.Id));
                button.HorizontalAlignment = HorizontalAlignment.Stretch;
                button.HorizontalContentAlignment = HorizontalAlignment.Stretch;
                button.Margin = new Thickness(0, 0, 4, 8);
                button.Content = Across("155,*,Auto", item.Kind == "Task"
                    ? SprintVisuals.TaskBadge(item.Id.ToString("N")[..8].ToUpperInvariant())
                    : Text(item.Kind, 13, Muted), Text(item.Title),
                    Ui.Tag(state.Label, item.Status == "closed" ? Green : Muted, item.Status == "closed" ? "#E0F2ED" : "#EFF3F7"));
                ToolTip.SetTip(button, $"{item.Title}  ·  {item.Id}");
                return button;
            });
            cards.KeyDown += (_, e) =>
            {
                if (!e.Handled && e.Key == Key.Enter && cards.SelectedItem is Item item)
                {
                    e.Handled = true;
                    openItem(item.Id);
                }
            };
            void ListCards()
            {
                if (list.SelectedIndex < 0) return;
                selection = list.SelectedIndex;
                var period = selection > 0 ? periods[selection - 1] : null;
                adjust.IsEnabled = period is not null;
                var items = assigned[period?.Id];
                var count = items.Count();
                var done = items.Count(i => i.Status == "closed");
                details.Children.Clear();
                var title = period is null ? "未排期" : period.Name;
                details.Children.Add(Across("*,Auto", Text(title, 17, bold: true), Ui.Tag($"{done} / {count} 已關閉")));
                if (period is not null)
                    details.Children.Add(Text($"{Range(period)}   ·   {Weeks(period)} 週", 13, Muted));
                if (count == 0)
                {
                    details.Children.Add(Paragraph(period is null
                        ? "目前沒有未排期需求。新增需求時可以直接指定 Sprint。"
                        : "本期還沒有需求。從「未排期」開啟一張卡，在編輯時選擇本期。"));
                }
                cards.ItemsSource = items;
                cards.IsVisible = count > 0;
            }
            list.SelectionChanged += (_, _) => ListCards();
            ListCards();
            heading.Margin = new Thickness(0, 0, 0, 14);
            details.Margin = new Thickness(0, 14, 0, 14);
            // A finite viewport lets Avalonia realize only visible cards, even for the entire unscheduled backlog.
            body.Content = Down("Auto,*", heading, Card(Down("Auto,Auto,*", Across("*,Auto", list, adjust), details, cards)));
        }

        void Edit(Sprint? selected = null, bool defaultsOnly = false)
        {
            var create = !defaultsOnly && selected is null;
            var weeks = Choice(Enumerable.Range(1, 4).Select(n => $"{n} 週"), "SprintWeeks", "每期週數");
            weeks.SelectedIndex = (selected is null ? settings.DurationWeeks : Weeks(selected)) - 1;
            var weekday = Choice(Weekdays, "SprintWeekday", "起始星期");
            var firstDay = selected?.StartDate ?? SuggestStart(periods.LastOrDefault(), today, settings.StartWeekday);
            weekday.SelectedIndex = (selected is null ? settings.StartWeekday : Day(firstDay)) - 1;
            var start = Identify(new CalendarDatePicker
            {
                SelectedDate = firstDay.ToDateTime(TimeOnly.MinValue), HorizontalAlignment = HorizontalAlignment.Stretch,
                SelectedDateFormat = CalendarDatePickerFormat.Custom, CustomDateFormatString = "yyyy-MM-dd"
            }, "SprintStart", "開始日期");
            var name = Field("例如年度 08", "SprintName");
            name.MaxLength = 160;
            var count = Choice(Enumerable.Range(1, 52).Select(n => $"{n} 期"), "SprintCount", "連續建立期數");
            var scope = Choice(new[] { "只改本期", "本期及之後" }, "SprintScope", "調整範圍");
            var setDefault = Identify(new CheckBox { Content = "將週數與起始星期一併設為產品預設" },
                "SprintSetDefault", "將本次週期設成產品預設");
            var hint = Identify(Paragraph(""), "SprintHint", "排程預覽與檢查結果");
            var preview = Paragraph("", 13, Ink);
            var submit = Button(defaultsOnly ? "儲存預設" : create ? "確認建立" : "儲存調整", "primary", "SaveSprint");
            var cancel = Button("取消並返回", id: "CancelSprint", click: Browse);
            var title = defaultsOnly ? "設定預設週期" : create ? "建立 Sprint" : $"調整「{selected!.Name}」";
            var form = Column(14, Text(title, 18, bold: true));
            var header = defaultsOnly ? "新建 Sprint 時會帶入這組週期。既有日期與需求排期不受影響。"
                : create ? "可以連續建立多期。若名稱以數字結尾，後續名稱會依序編號。"
                : $"原日期　{Range(selected!)}。調整日期會保留所有已排入的需求。";
            form.Children.Add(Paragraph(header, 13));

            if (create)
                form.Children.Add(Fields("首期名稱", name, "連續建立", count));
            if (!defaultsOnly)
            {
                Control action = selected is null ? Button("接續上一期", id: "ContinueSprint", click: ContinueLast) : scope;
                action.IsEnabled = periods.Count > 0;
                form.Children.Add(Fields("開始日期", start, selected is null ? "沿用上一期的節奏" : "調整範圍", action));
            }
            form.Children.Add(Fields("起始星期", weekday, "每期週數", weeks));
            if (create) form.Children.Add(setDefault);
            form.Children.Add(hint);
            form.Children.Add(Row(8, submit, cancel));
            if (!defaultsOnly) form.Children.Add(preview);

            CalendarChange? proposed = null;
            var updating = false;
            void ContinueLast()
            {
                if (periods.LastOrDefault() is not { } last) return;
                if (last.EndDate == DateOnly.MaxValue)
                {
                    notify("上一期已到日期上限，無法接續。", true);
                    return;
                }
                var next = last.EndDate.AddDays(1);
                updating = true;
                start.SelectedDate = next.ToDateTime(TimeOnly.MinValue);
                weekday.SelectedIndex = Day(next) - 1;
                weeks.SelectedIndex = Weeks(last) - 1;
                updating = false;
                Preview();
            }

            void Invalid(string message)
            {
                proposed = null;
                submit.IsEnabled = false;
                hint.Foreground = Paint("#9D3A28");
                hint.Text = message;
                preview.Text = "";
            }

            void Preview()
            {
                if (updating) return;
                var duration = weeks.SelectedIndex + 1;
                var day = weekday.SelectedIndex + 1;
                var total = count.SelectedIndex + 1;
                setDefault.IsVisible = create && (duration != settings.DurationWeeks || day != settings.StartWeekday);
                if (!setDefault.IsVisible) setDefault.IsChecked = false;
                if (create && string.IsNullOrWhiteSpace(name.Text))
                {
                    Invalid("填寫首期名稱後即可預覽日期。");
                    hint.Foreground = Paint(Muted);
                    return;
                }
                if (!defaultsOnly && !start.SelectedDate.HasValue)
                {
                    Invalid("請選擇開始日期。");
                    return;
                }
                var date = DateOnly.FromDateTime(start.SelectedDate ?? DateTime.Today);
                try
                {
                    CalendarChange change = defaultsOnly ? new ConfigureSprints(duration, day)
                        : selected is not null ? new RescheduleSprint(selected.Id, date, duration, day, scope.SelectedIndex == 1)
                        : NewPeriods(name.Text!.Trim(), date, total, duration, day, setDefault.IsChecked == true);
                    var result = calendar.Apply(calendar.Revision, change);
                    var next = result.SprintSettings;
                    var summary = $"往後預設每 {next.DurationWeeks} 週，{Weekdays[next.StartWeekday - 1]}開始。";
                    if (create)
                    {
                        var end = date.AddDays(total * duration * 7 - 1);
                        var following = SuggestStart(result.Sprints.Last(), end, next.StartWeekday);
                        if (following > result.Sprints.Last().EndDate)
                            summary += $" 建議下一期從 {Format(following)} 開始。";
                    }
                    proposed = change;
                    submit.IsEnabled = true;
                    hint.Foreground = Paint(Green);
                    hint.Text = summary;
                    preview.Text = Describe(change, result, periods);
                }
                catch (BacklogConflict error)
                {
                    var collision = create
                        ? periods.FirstOrDefault(s => s.EndDate >= date && s.StartDate.DayNumber < date.DayNumber + 7 * total * duration)
                        : null;
                    Invalid(collision is null ? error.Message : $"與「{collision.Name}」重疊，請避開 {Range(collision)}。");
                }
                catch (ArgumentException error)
                {
                    Invalid(error.Message);
                }
            }

            start.SelectedDateChanged += (_, _) =>
            {
                if (updating) return;
                updating = true;
                if (start.SelectedDate is { } value) weekday.SelectedIndex = Day(DateOnly.FromDateTime(value)) - 1;
                updating = false;
                Preview();
            };
            weekday.SelectionChanged += (_, _) =>
            {
                if (updating) return;
                if (!defaultsOnly && start.SelectedDate is { } value)
                {
                    var moved = Align(DateOnly.FromDateTime(value), weekday.SelectedIndex + 1);
                    if (moved is null)
                    {
                        Invalid("下一個符合的起始星期超出有效日期。");
                        return;
                    }
                    updating = true;
                    start.SelectedDate = moved.Value.ToDateTime(TimeOnly.MinValue);
                    updating = false;
                }
                Preview();
            };
            weeks.SelectionChanged += (_, _) => Preview();
            count.SelectionChanged += (_, _) => Preview();
            scope.SelectionChanged += (_, _) => Preview();
            name.TextChanged += (_, _) => Preview();
            setDefault.IsCheckedChanged += (_, _) => Preview();
            submit.Click += async (_, _) =>
            {
                if (!form.IsEnabled) return;
                // TextChanged can still be queued after the last keystroke.
                Preview();
                if (proposed is null) return;
                form.IsEnabled = false;
                try
                {
                    if (!await save(proposed)) form.IsEnabled = true;
                }
                catch (Exception)
                {
                    notify("未能確認排程結果，請先核對待確認操作。", true);
                    form.IsEnabled = true;
                }
            };
            Preview();
            // Compare live fields even if validation failed or a TextChanged event is still queued.
            var initialName = name.Text;
            var initialDate = start.SelectedDate;
            var initialDay = weekday.SelectedIndex;
            var initialDuration = weeks.SelectedIndex;
            body._changed = () => name.Text != initialName || start.SelectedDate != initialDate ||
                weekday.SelectedIndex != initialDay || weeks.SelectedIndex != initialDuration ||
                count.SelectedIndex != 0 || scope.SelectedIndex != 0 || setDefault.IsChecked == true;
            body.Content = new ScrollViewer
            {
                HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled,
                Content = Card(form)
            };
        }

        Browse();
        return body;
    }

    private static Control Fields(string label, Control input, string secondLabel, Control secondInput)
    {
        var fields = Across("3*,2*", Column(5, Text(label, 13, bold: true), input),
            Column(5, Text(secondLabel, 13, bold: true), secondInput));
        fields.ColumnSpacing = 12;
        return fields;
    }

    private static CreateSprint NewPeriods(string name, DateOnly first, int count, int weeks, int day, bool setDefault)
    {
        var split = name.Length;
        while (split > 0 && char.IsAsciiDigit(name[split - 1])) split--;
        var prefix = split == name.Length ? name + " " : name[..split];
        var number = split == name.Length ? BigInteger.One : BigInteger.Parse(name[split..], CultureInfo.InvariantCulture);
        var width = Math.Max(1, name.Length - split);
        var following = Enumerable.Range(1, count - 1).Select(i => new FollowingSprint(Guid.NewGuid(),
            prefix + (number + i).ToString($"D{width}", CultureInfo.InvariantCulture))).ToImmutableList();
        return new CreateSprint(Guid.NewGuid(), name, first, weeks, day, setDefault, following.Count > 0 ? following : null);
    }

    private static string Describe(CalendarChange change, SprintCalendar result, IImmutableList<Sprint> current)
    {
        if (change is ConfigureSprints) return "";
        if (change is CreateSprint create)
        {
            var added = result.Sprints.SkipWhile(s => s.Id != create.SprintId).Take(1 + (create.Following?.Count ?? 0));
            return string.Join("\n", added.Select(s => $"{s.Name}　{Range(s)}"));
        }
        var adjustment = (RescheduleSprint)change;
        var preview = current.Zip(result.Sprints).SkipWhile(pair => pair.First.Id != adjustment.SprintId);
        if (!adjustment.IncludeFollowing) preview = preview.Take(1);
        return string.Join("\n", preview.Select(pair => $"{pair.First.Name}　{Range(pair.First)} → {Range(pair.Second)}"));
    }

    private static DateOnly SuggestStart(Sprint? last, DateOnly today, int weekday)
    {
        var date = last is not null && last.EndDate >= today
            ? last.EndDate == DateOnly.MaxValue ? DateOnly.MaxValue : last.EndDate.AddDays(1)
            : today;
        return Align(date, weekday) ?? date;
    }

    private static DateOnly? Align(DateOnly date, int weekday)
    {
        var days = (weekday - Day(date) + 7) % 7;
        return date.DayNumber <= DateOnly.MaxValue.DayNumber - days ? date.AddDays(days) : null;
    }

    private static int Weeks(Sprint period) => (period.EndDate.DayNumber - period.StartDate.DayNumber + 1) / 7;

    private static int Day(DateOnly date) => date.DayOfWeek == DayOfWeek.Sunday ? 7 : (int)date.DayOfWeek;

    private static string Range(Sprint period) => $"{Format(period.StartDate)} – {Format(period.EndDate)}";

    private static string Format(DateOnly date) => date.ToString("yyyy/MM/dd", CultureInfo.InvariantCulture);
}
