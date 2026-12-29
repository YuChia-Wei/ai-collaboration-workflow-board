using System.Globalization;
using Avalonia.Controls;
using Delivery.Domains;

namespace WorkflowBoard.Desktop;

internal sealed class DeliveryPage(DesktopWorkspace workspace, Guid productId, Action<string, bool> notify)
    : FeaturePage(workspace, productId, notify)
{
    private string? _handoff;
    private string? _environment;

    protected override async Task ReloadAsync()
    {
        var state = await Workspace.RunAsync(storage => storage.Delivery.Get(Product));
        var sections = new List<Control>
        {
            Card(Title("交付與部署分開確認"), Note("本機只登錄已發生的事。登錄部署不會送出檔案或連線，實際版本以各環境的讀回紀錄為準。"),
                Row(ActionButton("新增交付草案", () => DraftAsync(state), true),
                    ButtonFor("新增環境", () => EnvironmentEditor(state, null)),
                    ButtonFor("交付政策", () => Policy(state))))
        };
        if (state.Handoffs.Count > 0) sections.Add(Handoffs(state));
        if (state.Environments.Count > 0) sections.Add(Environments(state));
        Show($"修訂 {state.Revision}  ·  {state.Handoffs.Count(h => h.Status == "recorded")} 筆已交付  ·  {state.Environments.Count} 個環境",
            sections.ToArray());
    }

    private Task Submit(ProductDelivery state, DeliveryChange command, Action? success = null) =>
        SaveAsync(FeatureCommand.Delivery(state.Revision, command), success);

    private async Task DraftAsync(ProductDelivery state)
    {
        var sources = await Workspace.RunAsync(storage => storage.Backlog.Get(Product).Items
            .Select(c => new WorkSource(c.Title, c.Id.ToString(), c.SourceVersion)).ToArray());
        if (sources.Length == 0) throw new FormError("請先在待辦清單建立卡片。");
        var cards = Multiple(sources);
        var artifact = Input("例如 v1.2.0 或精確的提交編號");
        var recipient = Recipient(state, "");
        var coverage = ValueChoice(new[] { "部分成果", "完整成果" });
        var outcome = Input("說明這批卡片本次交付的成果", lines: 2);
        var id = NewId();
        Show("新增交付草案", Card(Title("選擇本次交付範圍"), Field("本機卡片（點選可多選，最多 30 張）", cards),
            Pair(Field("版本", artifact), Field("受領人", recipient)), Field("各張卡片的交付程度", coverage),
            Field("共同成果說明", outcome), Note("儲存草案會保留當下的卡片版本。確認交付時還需要受領證據。"),
            Row(ActionButton("儲存草案", () =>
            {
                var summary = Required(outcome, "成果說明");
                var scope = Selected<WorkSource>(cards).Select(c => new SelectOutcome(Guid.Parse(c.Id),
                    summary, true, coverage.SelectedIndex == 1 ? "full" : "partial")).ToArray();
                return Submit(state, new DraftHandoff(id, Required(artifact, "版本"), Required(recipient, "受領人"), scope),
                    () => _handoff = id);
            }, true), ActionButton("取消", ReloadAsync))));
    }

    private static TextBox Recipient(ProductDelivery state, string previous)
    {
        var fixedByPolicy = state.Policy.Recipient.Length > 0;
        var box = Input(value: fixedByPolicy ? state.Policy.Recipient : previous);
        box.IsReadOnly = fixedByPolicy;
        return box;
    }

    private Control Handoffs(ProductDelivery state)
    {
        var all = state.Handoffs.Reverse().ToArray();
        var index = Math.Max(0, Array.FindIndex(all, row => row.HandoffId == _handoff));
        var handoff = all[index];
        var picker = Choice(all.Select(row =>
            $"{(row.Status == "draft" ? "草案" : "已交付")}  ·  {row.Artifact}  /  {row.Recipient}  ·  {Short(row.HandoffId)}").ToArray(), index);
        var panel = Stack(Field("交付清單", picker), ActionButton("查看所選交付", () =>
        {
            _handoff = all[picker.SelectedIndex].HandoffId;
            return ReloadAsync();
        }), Title($"{handoff.Artifact}　→　{handoff.Recipient}"), Body(Scope(handoff.Scope)));
        if (handoff.Status == "draft")
            panel.Children.Add(ButtonFor("登錄受領證據", () => Confirm(state, handoff), true));
        else
        {
            panel.Children.Add(Note($"已交付  ·  {LocalTime(handoff.OccurredAt)}  ·  {handoff.EvidenceKind}"));
            panel.Children.Add(Body(handoff.Evidence ?? ""));
            if (state.Environments.Any(e => !e.Retired))
                panel.Children.Add(ButtonFor("登錄這個版本的部署嘗試", () => Attempt(state, handoff), true));
            else panel.Children.Add(Note("若需追蹤部署，請先新增使用中的環境。"));
        }
        return Card(panel);
    }

    private static string Scope(IEnumerable<ScopeOutcome> rows) => string.Join("\n", rows.Select(row =>
        $"{(!row.Included ? "排除" : row.Coverage == "full" ? "完整" : "部分")}  ·  {row.Title}（版本 {row.SourceVersion}）  ·  {row.Outcome}"));

    private void Confirm(ProductDelivery state, Handoff handoff)
    {
        var artifact = Input(value: handoff.Artifact);
        var recipient = Recipient(state, handoff.Recipient);
        Show("登錄受領證據", Card(Title("核對實際交付範圍"), Body(Scope(handoff.Scope)),
            Pair(Field("交付版本", artifact), Field("受領人", recipient)),
            EvidenceForm("確認交付", state.Policy.EvidenceKind, (evidence, at) =>
                Submit(state, new RecordHandoff(handoff.HandoffId, Required(artifact, "交付版本"),
                    Required(recipient, "受領人"), state.Policy.EvidenceKind, evidence, at)))));
    }

    private void Attempt(ProductDelivery state, Handoff handoff)
    {
        var environments = state.Environments.Where(e => !e.Retired).ToArray();
        var picker = ValueChoice(environments.Select(e => $"{e.Name}  /  {Short(e.EnvironmentId)}").ToArray(),
            Array.FindIndex(environments, e => e.EnvironmentId == (_environment ?? state.Policy.PrimaryEnvironmentId)));
        var result = ValueChoice(new[] { "請選擇實際結果", "成功", "失敗" });
        var scope = handoff.Scope.Select(s => new SelectOutcome(s.ItemId, s.Outcome, s.Included, s.Coverage)).ToArray();
        Show("登錄部署嘗試", Card(Title($"版本 {handoff.Artifact}"), Body(Scope(handoff.Scope)),
            Pair(Field("目標環境", picker), Field("嘗試結果", result)),
            EvidenceForm("儲存部署嘗試", "部署證據", (evidence, at) =>
            {
                if (result.SelectedIndex < 1) throw new FormError("請選擇這次部署的實際結果。");
                var id = environments[picker.SelectedIndex].EnvironmentId;
                return Submit(state, new RecordAttempt(NewId(), id, handoff.Artifact, "deploy", null,
                    result.SelectedIndex == 1 ? "succeeded" : "failed", evidence, at, scope, handoff.HandoffId), () => _environment = id);
            })));
    }

    private Control Environments(ProductDelivery state)
    {
        var all = state.Environments.ToArray();
        var index = Math.Max(0, Array.FindIndex(all, e => e.EnvironmentId == (_environment ?? state.Policy.PrimaryEnvironmentId)));
        var env = all[index];
        var picker = Choice(all.Select(e => $"{e.Name}  ·  {(e.Retired ? "已停用" : e.Purpose)}  /  {Short(e.EnvironmentId)}").ToArray(), index);
        var view = DeliveryProjection.Milestones(state, null, env.EnvironmentId);
        var status = view.AwaitingObservation ? "待讀回" : view.LastObservation is null ? "尚無讀回" : "已讀回";
        var latest = view.LastObservation is { } observation
            ? $"最近讀回 {observation.Artifact}  ·  {LocalTime(observation.OccurredAt)}" : "請登錄實際查到的環境版本。";
        return Card(Field("環境清單", picker), ActionButton("查看所選環境", () =>
        {
            _environment = all[picker.SelectedIndex].EnvironmentId;
            return ReloadAsync();
        }), Title($"{env.Name}  ·  {status}"), Body(latest),
            Note($"目前可確認完整部署的卡片共 {view.Deployed.Count} 張。部署成功仍須有相符的環境讀回。"),
            Row(ButtonFor("登錄環境讀回", () => Observe(state, env), true),
                ButtonFor("查看歷程", () => History(state, env)), ButtonFor("編輯環境", () => EnvironmentEditor(state, env))));
    }

    private void Observe(ProductDelivery state, DeliveryEnvironment env)
    {
        var artifact = Input("請填入環境實際回報的版本");
        Show("環境讀回", Card(Title(env.Name), Field("實際版本", artifact),
            EvidenceForm("儲存讀回", "讀回證據", (evidence, at) =>
                Submit(state, new ObserveEnvironment(NewId(), env.EnvironmentId, Required(artifact, "實際版本"), evidence, at)))));
    }

    private Control EvidenceForm(string action, string label, Func<string, string, Task> save)
    {
        var evidence = Input("填寫可供核對的內容或參考位置", lines: 2);
        var time = Input("留空使用目前時間，或輸入 2026-12-01 15:30:00");
        return Stack(Field(label, evidence), Field("發生時間（本機時區）", time), Row(ActionButton(action, () =>
        {
            var at = UtcNow();
            if (!string.IsNullOrWhiteSpace(time.Text))
            {
                if (!DateTimeOffset.TryParseExact(time.Text.Trim(), "yyyy-MM-dd HH:mm:ss", CultureInfo.InvariantCulture,
                    DateTimeStyles.AssumeLocal, out var value))
                    throw new FormError("時間格式請使用 yyyy-MM-dd HH:mm:ss。");
                at = value.UtcDateTime.ToString("yyyy-MM-dd'T'HH:mm:ss.fff'Z'", CultureInfo.InvariantCulture);
            }
            return save(Required(evidence, label), at);
        }, true), ActionButton("取消", ReloadAsync)));
    }

    private void History(ProductDelivery state, DeliveryEnvironment env)
    {
        var rows = state.Attempts.Where(a => a.EnvironmentId == env.EnvironmentId)
            .Select(a => (a.OccurredAt, Label: $"部署{(a.Result == "succeeded" ? "成功" : "失敗")}  ·  {a.Artifact}",
                Text: a.Evidence + "\n" + Scope(a.Scope)))
            .Concat(state.Observations.Where(o => o.EnvironmentId == env.EnvironmentId)
                .Select(o => (o.OccurredAt, Label: $"讀回  ·  {o.Artifact}", Text: o.Evidence)));
        var sections = new List<Control> { ActionButton("返回交付", ReloadAsync) };
        foreach (var row in rows.OrderByDescending(r => r.OccurredAt, StringComparer.Ordinal))
            sections.Add(Card(Title(row.Label), Note(LocalTime(row.OccurredAt)), Body(row.Text)));
        if (sections.Count == 1) sections.Add(Note("這個環境尚無紀錄。"));
        Show($"{env.Name}  /  部署與讀回歷程", sections.ToArray());
    }

    private void EnvironmentEditor(ProductDelivery state, DeliveryEnvironment? entry)
    {
        var name = Input("例如，驗收環境", entry?.Name);
        var purpose = Input(value: entry?.Purpose);
        var retired = new CheckBox { Content = "停用此環境", IsChecked = entry?.Retired ?? false };
        var id = entry?.EnvironmentId ?? NewId();
        Show(entry is null ? "新增環境" : "編輯環境", Card(Title("環境資料"), Field("名稱", name), Field("用途（選填）", purpose),
            entry is null ? Note("建立環境後，即可登錄這裡的部署與實際版本。") : retired,
            Row(ActionButton("儲存環境", () => Submit(state, new SetEnvironment(id, Required(name, "名稱"),
                purpose.Text?.Trim() ?? "", retired.IsChecked == true), () => _environment = id), true), ActionButton("取消", ReloadAsync))));
    }

    private void Policy(ProductDelivery state)
    {
        var active = state.Environments.Where(e => !e.Retired).ToArray();
        var environments = ValueChoice(active.Select(e => $"{e.Name}  /  {Short(e.EnvironmentId)}").Prepend("不指定").ToArray(),
            Array.FindIndex(active, e => e.EnvironmentId == state.Policy.PrimaryEnvironmentId) + 1);
        var recipient = Input("留空可在交付時指定", state.Policy.Recipient);
        var kind = Input(value: state.Policy.EvidenceKind);
        Show("交付政策", Card(Title("確認交付時適用的規則"), Field("主要環境", environments),
            Field("指定受領人（選填）", recipient), Field("證據類型", kind),
            Row(ActionButton("儲存政策", () =>
            {
                var id = environments.SelectedIndex > 0 ? active[environments.SelectedIndex - 1].EnvironmentId : null;
                return Submit(state, new SetPolicy(id, recipient.Text?.Trim() ?? "", Required(kind, "證據類型")), () => _environment = id);
            }, true), ActionButton("取消", ReloadAsync))));
    }
}
