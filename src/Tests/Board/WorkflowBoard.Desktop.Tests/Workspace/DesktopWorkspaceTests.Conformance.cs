using System.Text.Json;
using System.Text.Json.Serialization;
using ProductRegistry.Applications;
using ProductRegistry.Domains;
using Xunit;

namespace WorkflowBoard.Desktop.Tests.Workspace;

public sealed partial class DesktopWorkspaceTests
{
    private sealed record Request(Guid OperationId, int ExpectedRevision, string Name)
    {
        public ProductChange For(Guid id, RegistrationAction action) =>
            new(id, OperationId, ExpectedRevision, Name, action);
    }

    private sealed record State(string Name, int Revision);
    private sealed record RaceResult(int Revision, string Conflict);
    private sealed record Expected(State Created, string PayloadConflict, RaceResult Race, State Recovered);
    private sealed record History(string Scenario, Guid Target, Guid[] Peers, Request Create, string ChangedName,
        Request[] Race, Request Unconfirmed, Expected Expected);

    [Fact]
    public async Task Product_registry_conformance_preserves_each_original_decision_after_an_unconfirmed_rename()
    {
        var history = GivenRegistryHistory();
        Assert.Empty(await Current.ListProductsAsync());
        var creation = history.Create.For(history.Target, RegistrationAction.Create);
        var accepted = await Current.ChangeProductAsync(creation);
        await ThenCreationIsBoundToOneProduct(history, creation, accepted);

        var attempts = history.Race.Select(request => request.For(history.Target, RegistrationAction.Rename)).ToArray();
        var results = await WhenSubmittingRenames(attempts);
        await ThenOnlyTheWinningNameIsVisible(history, attempts, results);

        var last = history.Unconfirmed.For(history.Target, RegistrationAction.Rename);
        await GivenCommittedRenameWithUnconfirmedResponse(last);
        WhenReopening();
        var recovered = await WhenCheckingReceipt(last.OperationId);
        await ThenRecoveryConfirmsOnlyTheLastRename(history, last, recovered);

        foreach (var id in history.Peers)
            Assert.Equal(Accepted(creation with { ProductId = id }, history.Expected.Created),
                Current.Storage.Registry.FindReceipt(id, creation.OperationId));
        var decisions = attempts.Zip(results).Prepend((creation, accepted))
            .Append((last, Accepted(last, history.Expected.Recovered)));
        foreach (var (command, original) in decisions)
        {
            Assert.Equal(original, Current.Storage.Registry.FindReceipt(command.ProductId, command.OperationId));
            Assert.Equal(original, await Current.ChangeProductAsync(command));
            await ThenCatalogMatches(history, history.Expected.Recovered);
        }
        Assert.Empty(await Current.PendingAsync());
    }

    private static History GivenRegistryHistory()
    {
        using var stream = typeof(DesktopWorkspaceTests).Assembly
            .GetManifestResourceStream("ProductRegistry.rename-recovery.json")!;
        var history = JsonSerializer.Deserialize<History>(stream, new JsonSerializerOptions(JsonSerializerDefaults.Web)
        {
            RespectRequiredConstructorParameters = true,
            UnmappedMemberHandling = JsonUnmappedMemberHandling.Disallow
        })!;
        Assert.Equal("product-registry/rename-recovery/v1", history.Scenario);
        Assert.Equal(2, history.Race.Length);
        Assert.Equal(2, history.Peers.Length);
        return history;
    }

    private static RegistrationReceipt Accepted(ProductChange command, State state) =>
        new(command.ProductId, command.OperationId, true, state.Revision,
            new ProductSummary(command.ProductId, state.Name, state.Revision), null);

    private async Task ThenCreationIsBoundToOneProduct(History history, ProductChange create, RegistrationReceipt accepted)
    {
        Assert.Equal(Accepted(create, history.Expected.Created), accepted);
        Assert.Equal(accepted, await Current.ChangeProductAsync(create));
        var error = await Assert.ThrowsAsync<ProductIdentityConflict>(() =>
            Current.ChangeProductAsync(create with { Name = history.ChangedName }));
        Assert.Equal(history.Expected.PayloadConflict, error.Message);
        foreach (var id in history.Peers)
        {
            Assert.Null(Current.Storage.Registry.FindReceipt(id, create.OperationId));
            var peer = create with { ProductId = id };
            Assert.Equal(Accepted(peer, history.Expected.Created), await Current.ChangeProductAsync(peer));
        }
        await ThenCatalogMatches(history, history.Expected.Created);
    }

    private async Task ThenOnlyTheWinningNameIsVisible(History history, ProductChange[] attempts, RegistrationReceipt[] results)
    {
        var race = history.Expected.Race;
        var winner = Assert.Single(Enumerable.Range(0, attempts.Length), i => results[i].Accepted);
        var state = new State(attempts[winner].Name, race.Revision);
        Assert.Equal(Accepted(attempts[winner], state), results[winner]);
        var loser = 1 - winner;
        Assert.Equal(new RegistrationReceipt(history.Target, attempts[loser].OperationId, false,
            race.Revision, null, race.Conflict), results[loser]);
        await ThenCatalogMatches(history, state);
    }

    private async Task ThenRecoveryConfirmsOnlyTheLastRename(History history, ProductChange last, RecoveryResult recovered)
    {
        Assert.Equal(history.Target, recovered.Change.ProductId);
        Assert.Equal(last.OperationId, recovered.Change.OperationId);
        Assert.True(recovered.Accepted);
        Assert.Null(recovered.Error);
        Assert.Equal(history.Expected.Recovered.Revision, recovered.Revision);
        await ThenCatalogMatches(history, history.Expected.Recovered);
        Assert.Empty(await Current.PendingAsync());
    }

    private async Task ThenCatalogMatches(History history, State target)
    {
        var peer = history.Expected.Created;
        var expected = history.Peers.Select(id => new ProductSummary(id, peer.Name, peer.Revision))
            .Append(new ProductSummary(history.Target, target.Name, target.Revision));
        Assert.Equal(expected.OrderBy(product => product.Id), (await Current.ListProductsAsync()).OrderBy(product => product.Id));
        Assert.Equal(new ProductSummary(history.Target, target.Name, target.Revision), (await Current.ReadAsync(history.Target)).Product);
    }
}
