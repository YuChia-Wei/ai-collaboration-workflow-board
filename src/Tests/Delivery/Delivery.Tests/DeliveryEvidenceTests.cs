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
        GivenDraftForRecipientBeforeStoryWasRenamed();

        var conflict = WhenConfirmingForAnotherRecipient();
        ThenStoryIsStillUndelivered();
        ThenDeliveryConflicts(conflict);

        WhenOriginalRecipientSignsAndPolicyLaterChanges();
        ThenEvidenceAndScopeStillDescribeTheOriginalDelivery();
    }

    [Fact]
    public void Same_artifact_in_two_handoffs_does_not_conflate_their_attempts_or_confirm_a_draft()
    {
        GivenTwoDraftsForDifferentRecipientsOfTheSameArtifact();

        WhenInstallingWithAndWithoutAHandoff();
        ThenStoryIsStillUndelivered();

        var mismatch = WhenConfirmingAnotherVersion();
        ThenDeliveryConflicts(mismatch, "handoff_artifact_mismatch");
        ThenFirstHandoffIsStillADraft();

        WhenConfirmingOnlyTheFirstHandoffAndInstallingBothInUat();
        ThenEachInstallationKeepsItsOwnHandoffAndRecipient();
    }

    [Fact]
    public void Linked_deployment_rejects_unversioned_mismatched_or_expanded_handoffs()
    {
        var attempt = GivenHandoffsWithMissingVersionAndLimitedScope();

        var unknown = WhenTargetingUnknownHandoff(attempt);
        ThenHandoffIsMissing(unknown);

        var unversioned = WhenTargetingUnversionedHandoff(attempt);
        ThenDeliveryConflicts(unversioned, "handoff_artifact_mismatch");

        var differentCase = WhenChangingArtifactCase(attempt);
        ThenDeliveryConflicts(differentCase, "handoff_artifact_mismatch");
        foreach (var expansion in GivenOutOfScopeSelections())
        {
            var expanded = WhenExpandingScope(attempt, expansion);
            ThenInvalidChange(expanded, "invalid_handoff_scope");
        }
        ThenNoAttemptWasRecorded();

        WhenInstallingOnlyTheAgreedScope(attempt);
        ThenAttemptIsLinkedTo("drop");
    }

    [Fact]
    public void Retry_preserves_installation_scope_limit_and_rollback_does_not_claim_a_target_handoff()
    {
        var retry = GivenFailedInstallationLinkedToHandoff();

        var extraLink = WhenAddingHandoffToRetry(retry);
        ThenInvalidChange(extraLink, "unexpected_handoff");

        var differentItem = WhenRetryingAnotherItem(retry);
        ThenInvalidChange(differentItem, "invalid_handoff_scope");

        WhenRetryingInstallation(retry);
        ThenRetryInheritsOriginalHandoff();

        var rollback = GivenRollbackToEarlierVersion();
        var targetLink = WhenAddingHandoffToRollback(rollback);
        ThenInvalidChange(targetLink, "unexpected_handoff");

        WhenRetryingFailedRollback(rollback);
        ThenRestorationHistoryHasNoTargetHandoff();
    }

    [Fact]
    public void Environment_readback_is_scoped_and_reports_an_unconfirmed_newer_attempt()
    {
        GivenQaAndUatWithQaAsDefault();

        WhenInstallingStoryInQa();
        ThenStoryIsWaitingForReadback();

        WhenQaReportsInstalledVersion();
        ThenStoryIsDeployedOnlyInQa();

        WhenNewerInstallationFails();
        ThenEarlierObservationIsPreservedButNoLongerConfirmsDeployment();

        WhenOlderReadbackArrivesLate();
        ThenLatestObservedVersionRemains("v1");

        var simultaneous = WhenSameTimeReportsAnotherVersion();
        ThenDeliveryConflicts(simultaneous);

        WhenRetrySucceedsAndQaConfirmsTheFix();
        ThenOnlyTheFixIsDeployed();
    }

    [Fact]
    public void Retried_rollback_restores_prior_release_without_installing_affected_fix()
    {
        GivenFailedRollbackOfTheFix();

        WhenRollbackRetryRestoresOriginalVersion();
        ThenStoryIsRestoredWithoutTheFix();

        WhenStoryNoLongerRequiresDeployment();
        ThenInstallationHistoryRemainsWithoutDeployment();
        var excluded = WhenDeployingExcludedStory();
        ThenInvalidChange(excluded);
    }

    [Theory]
    [InlineData("latest", "2026-12-01T01:00:00.000Z")]
    [InlineData("app:main", "2026-12-01T01:00:00.000Z")]
    [InlineData("app:1.4", "2026-02-30T01:00:00.000Z")]
    [InlineData("app:1.4", "2026-12-01T01:00:00+00:00")]
    public void Rejected_observation_preserves_previous_revision(string artifact, string time)
    {
        GivenQaEnvironment();

        var error = WhenReportingObservation(artifact, time);

        ThenInvalidChange(error);
        ThenRevisionAndObservationHistoryAreUnchanged();
    }

    [Fact]
    public void Retiring_primary_environment_and_invalid_scope_leave_product_unchanged()
    {
        GivenQaAsPrimaryEnvironment();

        var retirement = WhenRetiringPrimaryEnvironment();
        ThenDeliveryConflicts(retirement);

        var duplicate = WhenDraftingWithDuplicateItems();
        ThenInvalidChange(duplicate);

        var unknown = WhenDraftingWithUnknownItem();
        ThenItemIsMissing(unknown);

        var empty = WhenDraftingWithNothingIncluded();
        ThenInvalidChange(empty);

        ThenPrimaryEnvironmentAndRevisionAreUnchanged();
    }

    private void GivenDraftForRecipientBeforeStoryWasRenamed()
    {
        Apply(new SetPolicy(null, "甲", "收件證明"));
        Apply(new DraftHandoff("drop", "", "", [Include(Story), new(Feature, "其餘成果延後", false)]));
        _items[Story] = _items[Story] with { Title = "已改名", SourceVersion = "r9" };
        Assert.False(Read(Story).Delivered);
    }

    private void ThenStoryIsStillUndelivered() => Assert.False(Read(Story).Delivered);

    private void WhenOriginalRecipientSignsAndPolicyLaterChanges()
    {
        Apply(new RecordHandoff("drop", "v2", "甲", "收件證明", "簽收文件", Two));
        Apply(new SetPolicy(null, "乙", "收據"));
    }

    private void ThenEvidenceAndScopeStillDescribeTheOriginalDelivery()
    {
        var actual = Assert.Single(Read(Story).Handoffs);
        Assert.Equal(("甲", "收件證明", "v2", "簽收文件"), (actual.Policy!.Recipient, actual.EvidenceKind, actual.Artifact, actual.Evidence));
        Assert.Equal(("選擇日期", "r2"), (actual.Scope[0].Title, actual.Scope[0].SourceVersion));
        Assert.True(Read(Story).Delivered);
        Assert.False(Read(Story, "乙").Delivered);
        Assert.True(Read(Feature).Partial);
        Assert.False(Read(Feature).Delivered);
        Assert.Contains(actual.Scope, s => !s.Included && s.Outcome == "其餘成果延後");
    }

    private void GivenTwoDraftsForDifferentRecipientsOfTheSameArtifact()
    {
        Apply(new SetEnvironment("qa", "QA", "", false));
        Apply(new SetEnvironment("uat", "UAT", "", false));
        Apply(new DraftHandoff("a", "v1", "甲", [Include(Story), Include(Fix)]));
        Apply(new DraftHandoff("b", "v1", "乙", [Include(Story)]));
    }

    private void WhenInstallingWithAndWithoutAHandoff()
    {
        Apply(Deploy("q1", "qa", "v1", Story, One) with { HandoffId = "a" });
        Apply(Deploy("q2", "qa", "v1", Story, Two));
    }

    private static RecordHandoff FirstConfirmation() => new("a", "v1", "甲", "交付紀錄", "收據", Three);

    private Exception? WhenConfirmingAnotherVersion() => TryApply(FirstConfirmation() with { Artifact = "v2" });

    private void ThenFirstHandoffIsStillADraft() => Assert.Equal("draft", _delivery.Handoffs[0].Status);

    private void WhenConfirmingOnlyTheFirstHandoffAndInstallingBothInUat()
    {
        Apply(FirstConfirmation());
        Apply(Deploy("u1", "uat", "v1", Story, Four) with
        {
            HandoffId = "a",
            Scope = [new(Story, "只含平日", true), new(Fix, "延後", false)]
        });
        Apply(Deploy("u2", "uat", "v1", Story, Five) with { HandoffId = "b" });
    }

    private void ThenEachInstallationKeepsItsOwnHandoffAndRecipient()
    {
        Assert.True(Read(Story).Delivered);
        Assert.False(Read(Story, "乙").Delivered);
        Assert.Equal(["a", null, "a", "b"], _delivery.Attempts.Select(a => a.HandoffId));
        Assert.Equal(["qa", "uat"], _delivery.Attempts.Where(a => a.HandoffId == "a").Select(a => a.EnvironmentId));
        Assert.False(Read(Story, environment: "uat").Deployed);
    }

    private RecordAttempt GivenHandoffsWithMissingVersionAndLimitedScope()
    {
        GivenQaEnvironment();
        Apply(new DraftHandoff("unknown-version", "", "甲", [Include(Story)]));
        Apply(new DraftHandoff("drop", "v1", "甲", [new(Story, "只含平日", true), new(Fix, "延後", false)]));
        return Deploy("q", "qa", "v1", Story, One) with { HandoffId = "drop" };
    }

    private static SelectOutcome[] GivenOutOfScopeSelections() =>
        [Include(Feature), Include(Fix), new(Story, "只含平日", true, "full"), new(Story, "假日", true)];

    private Exception? WhenExpandingScope(RecordAttempt attempt, SelectOutcome row) => TryApply(attempt with { Scope = [row] });

    private void ThenNoAttemptWasRecorded()
    {
        Assert.Empty(_delivery.Attempts);
        Assert.Equal(3, _delivery.Revision);
    }

    private void WhenInstallingOnlyTheAgreedScope(RecordAttempt attempt)
    {
        Apply(attempt with { Scope = [new(Story, "只含平日", true), new(Fix, "延期", false)] });
    }

    private void ThenAttemptIsLinkedTo(string id) => Assert.Equal(id, Assert.Single(_delivery.Attempts).HandoffId);

    private RecordAttempt GivenFailedInstallationLinkedToHandoff()
    {
        GivenQaEnvironment();
        Apply(new DraftHandoff("drop", "v2", "甲", [Include(Story)]));
        Apply(Deploy("q", "qa", "v2", Story, One, result: "failed") with { HandoffId = "drop" });
        return Deploy("retry", "qa", "v2", Story, Two, "retry", previous: "q");
    }

    private void WhenRetryingInstallation(RecordAttempt retry) => Apply(retry);

    private void ThenRetryInheritsOriginalHandoff() => Assert.Equal("drop", _delivery.Attempts[^1].HandoffId);

    private static RecordAttempt GivenRollbackToEarlierVersion() =>
        Deploy("rollback", "qa", "v1", Story, Three, "rollback", "failed", "retry");

    private void WhenRetryingFailedRollback(RecordAttempt rollback)
    {
        Apply(rollback);
        Apply(Deploy("restore", "qa", "v1", Story, Four, "retry", previous: "rollback"));
    }

    private void ThenRestorationHistoryHasNoTargetHandoff()
    {
        Assert.Equal(["q", "retry", "rollback"], _delivery.Attempts.Skip(1).Select(a => a.PreviousId));
        Assert.All(_delivery.Attempts.Skip(2), a =>
        {
            Assert.Null(a.HandoffId);
            Assert.Equal("restore", a.Effect);
        });
    }

    private void GivenQaAndUatWithQaAsDefault()
    {
        Apply(new SetEnvironment("qa", "QA", "", false));
        Apply(new SetEnvironment("uat", "客戶甲 UAT", "", false));
        Apply(new SetPolicy("qa", "", "交付紀錄"));
    }

    private void WhenInstallingStoryInQa() => Apply(Deploy("q1", "qa", "v1", Story, One));

    private void ThenStoryIsWaitingForReadback()
    {
        Assert.True(Read(Story).AwaitingObservation);
        Assert.False(Read(Story).Deployed);
    }

    private void WhenQaReportsInstalledVersion() => Apply(new ObserveEnvironment("q2", "qa", "v1", "版本回讀", Two));

    private void ThenStoryIsDeployedOnlyInQa()
    {
        Assert.True(Read(Story).Deployed);
        Assert.False(Read(Story, environment: "uat").Deployed);
    }

    private void WhenNewerInstallationFails() => Apply(Deploy("q3", "qa", "v2", Fix, Three, result: "failed"));

    private void ThenEarlierObservationIsPreservedButNoLongerConfirmsDeployment()
    {
        var uncertain = Read(Story);
        Assert.True(uncertain.AwaitingObservation);
        Assert.False(uncertain.Deployed);
        Assert.Equal(("v1", Two), (uncertain.LastObservation!.Artifact, uncertain.LastObservation.OccurredAt));
    }

    private void WhenOlderReadbackArrivesLate() => Apply(new ObserveEnvironment("q-old", "qa", "v0", "延遲送達", One));

    private void WhenRetrySucceedsAndQaConfirmsTheFix()
    {
        Apply(Deploy("q4", "qa", "v2", Fix, Four, "retry", previous: "q3"));
        Apply(new ObserveEnvironment("q5", "qa", "v2", "版本回讀", Five));
    }

    private void ThenOnlyTheFixIsDeployed()
    {
        Assert.True(Read(Fix).Deployed);
        Assert.False(Read(Story).Deployed);
    }

    private void GivenFailedRollbackOfTheFix()
    {
        Apply(new SetEnvironment("qa", "QA", "", false));
        Apply(Deploy("v1", "qa", "app:1", Story, One));
        Apply(Deploy("v2", "qa", "app:2", Fix, Two));
        Apply(Deploy("revert", "qa", "app:1", Fix, Three, "rollback", "failed", "v2"));
    }

    private void WhenRollbackRetryRestoresOriginalVersion()
    {
        Apply(Deploy("retry", "qa", "app:1", Fix, Four, "retry", previous: "revert"));
        Apply(new ObserveEnvironment("restored", "qa", "app:1", "版本讀回", Five));
    }

    private void ThenStoryIsRestoredWithoutTheFix()
    {
        Assert.Equal("restore", _delivery.Attempts[^1].Effect);
        Assert.False(Read(Fix, environment: "qa").Deployed);
        Assert.True(Read(Story, environment: "qa").Deployed);
    }

    private void WhenStoryNoLongerRequiresDeployment() => Apply(new SetApplicability(Story, false));

    private void ThenInstallationHistoryRemainsWithoutDeployment()
    {
        Assert.False(Read(Story, environment: "qa").Deployed);
        Assert.Single(Read(Story, environment: "qa").Attempts);
    }

    private void GivenQaEnvironment() => Apply(new SetEnvironment("qa", "QA", "", false));

    private void ThenRevisionAndObservationHistoryAreUnchanged()
    {
        Assert.Equal(1, _delivery.Revision);
        Assert.Empty(_delivery.Observations);
    }

    private void GivenQaAsPrimaryEnvironment()
    {
        Apply(new SetEnvironment("qa", "QA", "", false));
        Apply(new SetPolicy("qa", "", "證明"));
    }

    private void ThenPrimaryEnvironmentAndRevisionAreUnchanged()
    {
        Assert.Equal(2, _delivery.Revision);
        Assert.False(Assert.Single(_delivery.Environments).Retired);
    }

    private void ThenLatestObservedVersionRemains(string version) => Assert.Equal(version, Read(Story).LastObservation!.Artifact);

    private Exception? TryApply(DeliveryChange change) => Record.Exception(() => Apply(change));

    private Exception? WhenConfirmingForAnotherRecipient() =>
        TryApply(new RecordHandoff("drop", "v2", "乙", "收件證明", "簽收文件", Two));

    private Exception? WhenTargetingUnknownHandoff(RecordAttempt attempt) =>
        TryApply(attempt with { HandoffId = "missing" });

    private Exception? WhenTargetingUnversionedHandoff(RecordAttempt attempt) =>
        TryApply(attempt with { HandoffId = "unknown-version" });

    private Exception? WhenChangingArtifactCase(RecordAttempt attempt) =>
        TryApply(attempt with { Artifact = "V1" });

    private Exception? WhenAddingHandoffToRetry(RecordAttempt retry) =>
        TryApply(retry with { HandoffId = "drop" });

    private Exception? WhenRetryingAnotherItem(RecordAttempt retry) =>
        TryApply(retry with { Scope = [Include(Fix)] });

    private Exception? WhenAddingHandoffToRollback(RecordAttempt rollback) =>
        TryApply(rollback with { HandoffId = "drop" });

    private Exception? WhenSameTimeReportsAnotherVersion() =>
        TryApply(new ObserveEnvironment("q-bad", "qa", "v9", "資料衝突", Two));

    private Exception? WhenDeployingExcludedStory() =>
        TryApply(Deploy("blocked", "qa", "v3", Story, Five));

    private Exception? WhenReportingObservation(string artifact, string time) =>
        TryApply(new ObserveEnvironment("o1", "qa", artifact, "版本讀回", time));

    private Exception? WhenRetiringPrimaryEnvironment() =>
        TryApply(new SetEnvironment("qa", "QA", "", true));

    private Exception? WhenDraftingWithDuplicateItems() =>
        TryApply(new DraftHandoff("bad", "", "", [Include(Story), Include(Story)]));

    private Exception? WhenDraftingWithUnknownItem() =>
        TryApply(new DraftHandoff("unknown", "", "", [Include(Guid.NewGuid())]));

    private Exception? WhenDraftingWithNothingIncluded() =>
        TryApply(new DraftHandoff("empty", "", "", [new(Feature, "待處理", false)]));

    private static void ThenHandoffIsMissing(Exception? error) =>
        Assert.Equal("handoff_not_found", Assert.IsType<KeyNotFoundException>(error).Message);

    private static void ThenItemIsMissing(Exception? error) => Assert.IsType<KeyNotFoundException>(error);

    private static void ThenDeliveryConflicts(Exception? error, string? reason = null)
    {
        var conflict = Assert.IsType<DeliveryConflict>(error);
        if (reason is not null) Assert.Equal(reason, conflict.Message);
    }

    private static void ThenInvalidChange(Exception? error, string? reason = null)
    {
        var invalid = Assert.IsType<ArgumentException>(error);
        if (reason is not null) Assert.Equal(reason, invalid.Message);
    }
}
