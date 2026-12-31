using SourceObservation.Applications.Sprints;
using SprintSources.Http;
using Xunit;

namespace SourceObservation.Tests;

public sealed class SprintCredentialTests : IDisposable
{
    private readonly DirectoryInfo _folder = Directory.CreateTempSubdirectory("mock-sprint-auth-");
    private readonly Vault _vault = new();
    private const string Secret = "fake-Sprint-credential-only";
    private static readonly AzureSettings ReadOnly = new("ReadOnly", "https://intranet.invalid/tfs/default", "Demo", "Team");
    public void Dispose() => _folder.Delete(true);

    [Fact]
    public void Session_token_survives_reopening_the_board_only_in_the_same_running_workspace()
    {
        var profile = GivenIsolatedProfile();
        profile.Save(ReadOnly, Secret);
        var failure = WhenOpeningFromAnotherProcess();
        ThenCredentialNotAvailable(failure);
        Assert.False(profile.OpenAzure().CanWrite);
        var anotherWindow = profile.ForWindow();
        Assert.False(anotherWindow.OpenAzure().CanWrite);
        Assert.Throws<SprintFault>(() => { anotherWindow.Save(ReadOnly with { Version = "6.0" }); });
        Assert.Throws<SprintFault>(() => { anotherWindow.Save(ReadOnly with { Mode = "Write" }); });
        Assert.Throws<SprintFault>(() => { anotherWindow.Save(ReadOnly with { Project = "another" }); });
        Assert.False(profile.OpenAzure().CanWrite);
        anotherWindow.ClearSession(false);
        Assert.Throws<SprintFault>(() => profile.OpenAzure());
        ThenNoSecretWasStored();
        Assert.Empty(_vault.Items);
    }

    [Fact]
    public void Changing_the_active_scope_drops_the_in_memory_token_even_if_the_file_is_later_restored()
    {
        var original = GivenIsolatedProfile();
        original.Save(ReadOnly, Secret);
        var other = GivenIsolatedProfile();
        other.Save(ReadOnly with { Project = "Other" }, "synthetic-other");
        Assert.Throws<SprintFault>(() => original.OpenAzure());
        other.Save(ReadOnly, "synthetic-other");
        Assert.Throws<SprintFault>(() => original.OpenAzure());
        Assert.False(original.HasSession(false));
        ThenNoSecretWasStored();
    }

    [Fact]
    public void A_project_link_cannot_persist_credentials_or_a_query_in_an_offline_profile()
    {
        var profile = GivenIsolatedProfile();
        var url = "https://github.com/users/demo/projects/1?token=" + Secret;
        profile.Save(new GitHubSettings("Mock", "org/demo", url), Secret, true);
        profile.Save(new AzureSettings("Mock", "https://" + Secret + "@example.invalid/tfs/Collection"), Secret, true);
        ThenNoSecretWasStored();
        Assert.Throws<SprintFault>(() => profile.Save(new GitHubSettings("ReadOnly", "org/demo", url), Secret, true));
        ThenNoSecretWasStored();
    }

    private void ThenNoSecretWasStored()
    {
        Assert.Empty(_vault.Items);
        Assert.All(_folder.EnumerateFiles(), file => Assert.DoesNotContain(Secret, File.ReadAllText(file.FullName)));
    }

    [Fact]
    public void Changing_the_GitHub_project_in_plain_settings_does_not_reuse_the_saved_token()
    {
        var profile = GivenIsolatedProfile();
        var settings = new GitHubSettings("ReadOnly", "org/demo", "https://github.com/orgs/org/projects/1");
        profile.Save(settings, Secret, true);
        var reopened = GivenIsolatedProfile();
        reopened.Write("github.json", reopened.GitHub with { ProjectUrl = "https://github.com/orgs/org/projects/2" });
        var failure = Record.Exception(() => reopened.OpenGitHub());
        ThenCredentialNotAvailable(failure);
    }

    [Fact]
    public void Switching_to_mock_releases_the_saved_credential_and_keeps_GitHub_separate()
    {
        var profile = GivenIsolatedProfile();
        profile.Save(ReadOnly, Secret, true);
        profile.Save(new GitHubSettings("ReadOnly", "org/demo"), "synthetic-github", true);
        profile.Save(new AzureSettings());
        ThenOnlyTheGitHubEntryRemains();
    }

    private void ThenOnlyTheGitHubEntryRemains()
    {
        var record = Assert.Single(_vault.Items);
        Assert.StartsWith("WorkflowBoard/Sprints/github/", record.Key);
        Assert.Equal("synthetic-github", record.Value.Token);
        Assert.Equal("Mock", GivenIsolatedProfile().Azure.Mode);
    }

    [Fact]
    public void Saved_secrets_cannot_be_redirected_or_elevated_by_editing_plain_settings()
    {
        var profile = GivenIsolatedProfile();
        profile.Save(ReadOnly, Secret, true);
        var reopened = GivenIsolatedProfile();
        Assert.False(reopened.OpenAzure().CanWrite);
        var stored = reopened.Azure;
        foreach (var modified in new[] { stored with { Collection = "https://other.invalid/" },
            stored with { Team = "other" }, stored with { Project = "other" }, stored with { Mode = "Write" } })
        {
            reopened.Write("azure.json", modified);
            var failure = WhenOpeningFromAnotherProcess();
            ThenCredentialNotAvailable(failure);
        }
        reopened.Save(new AzureSettings());
        Assert.Empty(_vault.Items);
        Assert.Equal("Mock", GivenIsolatedProfile().Azure.Mode);
    }

    private SprintProfile GivenIsolatedProfile() => new(_folder.FullName) { Credentials = _vault };
    private Exception? WhenOpeningFromAnotherProcess() => Record.Exception(() => GivenIsolatedProfile().OpenAzure());

    private void ThenCredentialNotAvailable(Exception? error)
    {
        Assert.DoesNotContain(Secret, Assert.IsType<SprintFault>(error).Message);
        Assert.All(_folder.EnumerateFiles(), file => Assert.DoesNotContain(Secret, File.ReadAllText(file.FullName)));
    }

    private sealed class Vault : ISprintCredentials
    {
        public readonly Dictionary<string, (string Binding, string Token)> Items = [];
        public string? Read(string target, string binding) =>
            Items.TryGetValue(target, out var record) && record.Binding == binding ? record.Token : null;
        public void Save(string target, string binding, string token) => Items[target] = (binding, token);
        public void Remove(string target) => Items.Remove(target);
    }
}
