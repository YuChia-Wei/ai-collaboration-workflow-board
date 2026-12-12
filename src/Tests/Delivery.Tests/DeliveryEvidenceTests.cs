using Delivery.Domains;
using Xunit;

namespace Delivery.Tests;

public sealed class DeliveryEvidenceTests
{
    private static readonly Guid Feature = Guid.Parse("00000000-0000-4000-8000-000000000001");
    private static readonly Guid Story = Guid.Parse("00000000-0000-4000-8000-000000000002");
    private static readonly Guid Fix = Guid.Parse("00000000-0000-4000-8000-000000000003");
    private static readonly ProductItem[] Cards = [new(Feature, "預約", "r1", null), new(Story, "選擇日期", "r2", Feature), new(Fix, "週日停診", "r3", null)];
    private static readonly DateTimeOffset Recorded = DateTimeOffset.Parse("2026-12-01T03:00:00Z");
    private const string One = "2026-12-01T01:00:00.000Z", Two = "2026-12-01T02:00:00.000Z", Three = "2026-12-01T03:00:00.000Z";
    private const string Four = "2026-12-01T04:00:00.000Z", Five = "2026-12-01T05:00:00.000Z";
    private ProductDelivery _delivery = new();
    private readonly Dictionary<Guid, ProductItem> _items = Cards.ToDictionary(i => i.Id);
    private void Apply(DeliveryChange change) => _delivery = _delivery.Apply(_delivery.Revision, change, _items, Recorded);
    private ItemDelivery Read(Guid item, string recipient = "甲", string? environment = null) =>
        DeliveryProjection.ForItem(_delivery, item, _items, recipient, environment);
    private static SelectOutcome Include(Guid id) => new(id, "排程結果", true, "full");
    private static RecordAttempt Deploy(string id, string environment, string artifact, Guid item, string time, string mode = "deploy",
        string result = "succeeded", string? previous = null) =>
        new(id, environment, artifact, mode, previous, result, "部署紀錄", time, [Include(item)]);

    [Fact]
    public void Confirmed_scope_preserves_selected_title_version_policy_evidence_and_recipient()
    {
        Apply(new SetPolicy(null, "甲", "收件證明"));
        Apply(new DraftHandoff("drop", "", "", [Include(Story), new(Feature, "其餘成果延後", false)]));
        _items[Story] = _items[Story] with { Title = "已改名", SourceVersion = "r9" };
        Assert.False(Read(Story).Delivered);
        Assert.Throws<DeliveryConflict>(() => Apply(new RecordHandoff("drop", "v2", "乙", "收件證明", "簽收文件", Two)));
        Apply(new RecordHandoff("drop", "v2", "甲", "收件證明", "簽收文件", Two));
        Apply(new SetPolicy(null, "乙", "收據"));
        var actual = Assert.Single(Read(Story).Handoffs);
        Assert.Equal(("甲", "收件證明", "v2", "簽收文件"), (actual.Policy!.Recipient, actual.EvidenceKind, actual.Artifact, actual.Evidence));
        Assert.Equal(("選擇日期", "r2"), (actual.Scope[0].Title, actual.Scope[0].SourceVersion));
        Assert.True(Read(Story).Delivered);
        Assert.False(Read(Story, "乙").Delivered);
        Assert.True(Read(Feature).Partial);
        Assert.False(Read(Feature).Delivered);
        Assert.Contains(actual.Scope, s => !s.Included && s.Outcome == "其餘成果延後");
    }

    [Fact]
    public void Environment_readback_is_scoped_and_reports_an_unconfirmed_newer_attempt()
    {
        Apply(new SetEnvironment("qa", "QA", "", false));
        Apply(new SetEnvironment("uat", "客戶甲 UAT", "", false));
        Apply(new SetPolicy("qa", "", "交付紀錄"));
        Apply(Deploy("q1", "qa", "v1", Story, One));
        Assert.True(Read(Story).AwaitingObservation);
        Assert.False(Read(Story).Deployed);
        Apply(new ObserveEnvironment("q2", "qa", "v1", "版本回讀", Two));
        Assert.True(Read(Story).Deployed);
        Assert.False(Read(Story, environment: "uat").Deployed);
        Apply(Deploy("q3", "qa", "v2", Fix, Three, result: "failed"));
        var uncertain = Read(Story);
        Assert.True(uncertain.AwaitingObservation);
        Assert.False(uncertain.Deployed);
        Assert.Equal(("v1", Two), (uncertain.LastObservation!.Artifact, uncertain.LastObservation.OccurredAt));
        Apply(new ObserveEnvironment("q-old", "qa", "v0", "延遲送達", One));
        Assert.Equal("v1", Read(Story).LastObservation!.Artifact);
        Assert.Throws<DeliveryConflict>(() => Apply(new ObserveEnvironment("q-bad", "qa", "v9", "資料衝突", Two)));
        Apply(Deploy("q4", "qa", "v2", Fix, Four, "retry", previous: "q3"));
        Apply(new ObserveEnvironment("q5", "qa", "v2", "版本回讀", Five));
        Assert.True(Read(Fix).Deployed);
        Assert.False(Read(Story).Deployed);
    }

    [Fact]
    public void Retried_rollback_restores_prior_release_without_installing_affected_fix()
    {
        Apply(new SetEnvironment("qa", "QA", "", false));
        Apply(Deploy("v1", "qa", "app:1", Story, One));
        Apply(Deploy("v2", "qa", "app:2", Fix, Two));
        Apply(Deploy("revert", "qa", "app:1", Fix, Three, "rollback", "failed", "v2"));
        Apply(Deploy("retry", "qa", "app:1", Fix, Four, "retry", previous: "revert"));
        Apply(new ObserveEnvironment("restored", "qa", "app:1", "版本讀回", Five));
        Assert.Equal("restore", _delivery.Attempts[^1].Effect);
        Assert.False(Read(Fix, environment: "qa").Deployed);
        Assert.True(Read(Story, environment: "qa").Deployed);
        Apply(new SetApplicability(Story, false));
        Assert.False(Read(Story, environment: "qa").Deployed);
        Assert.Single(Read(Story, environment: "qa").Attempts);
        Assert.Throws<ArgumentException>(() => Apply(Deploy("blocked", "qa", "v3", Story, Five)));
    }

    [Theory]
    [InlineData("latest", "2026-12-01T01:00:00.000Z")]
    [InlineData("app:main", "2026-12-01T01:00:00.000Z")]
    [InlineData("app:1.4", "2026-02-30T01:00:00.000Z")]
    [InlineData("app:1.4", "2026-12-01T01:00:00+00:00")]
    public void Rejected_observation_preserves_previous_revision(string artifact, string time)
    {
        Apply(new SetEnvironment("qa", "QA", "", false));
        Assert.Throws<ArgumentException>(() => Apply(new ObserveEnvironment("o1", "qa", artifact, "版本讀回", time)));
        Assert.Equal(1, _delivery.Revision);
        Assert.Empty(_delivery.Observations);
    }

    [Fact]
    public void Retiring_primary_environment_and_invalid_scope_leave_product_unchanged()
    {
        Apply(new SetEnvironment("qa", "QA", "", false));
        Apply(new SetPolicy("qa", "", "證明"));
        Assert.Throws<DeliveryConflict>(() => Apply(new SetEnvironment("qa", "QA", "", true)));
        Assert.Throws<ArgumentException>(() => Apply(new DraftHandoff("bad", "", "", [Include(Story), Include(Story)])));
        Assert.Throws<KeyNotFoundException>(() => Apply(new DraftHandoff("unknown", "", "", [Include(Guid.NewGuid())])));
        Assert.Throws<ArgumentException>(() => Apply(new DraftHandoff("empty", "", "", [new(Feature, "待處理", false)])));
        Assert.Equal(2, _delivery.Revision);
        Assert.False(Assert.Single(_delivery.Environments).Retired);
    }
}
