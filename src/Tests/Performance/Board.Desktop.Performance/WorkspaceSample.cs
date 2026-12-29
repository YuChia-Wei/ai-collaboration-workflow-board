using System.Diagnostics;
using ProductBacklog.Applications;
using ProductBacklog.Domains;
using ProductRegistry.Applications;
using WorkflowBoard.Desktop;
using static Board.Desktop.Performance.Fixture;
using static Board.Desktop.Performance.Measurements;

namespace Board.Desktop.Performance;

internal static class WorkspaceSample
{
    public static async Task<object> RunAsync(string root)
    {
        var latency = await RunPassAsync(Path.Join(root, "latency"), memory: false);
        var allocations = await RunPassAsync(Path.Join(root, "allocations"), memory: true);
        var retention = await ObserveReadsAsync(Path.Join(root, "retention"));
        return new { latency, allocations, retention };
    }

    private static async Task<object> RunPassAsync(string path, bool memory)
    {
        Directory.CreateDirectory(path);
        var expected = new RegistrationReceipt[Total][];
        object report;
        var started = Stopwatch.GetTimestamp();
        using (var workspace = DesktopWorkspace.Open(path))
        {
            var openMs = Stopwatch.GetElapsedTime(started).TotalMilliseconds;
            await SeedAsync(workspace);
            report = await RunWorkloadsAsync(workspace, openMs, memory, expected);
        }

        using var reopened = DesktopWorkspace.Open(path);
        var product = await reopened.ReadAsync(Id(1));
        if (product.Backlog.Revision != Cards + Total || product.Backlog.Items.Count != Cards ||
            product.Backlog.Items.Single(card => card.Id == Card(1, 1)).Title != $"新時段 {Total - 1:D2}" ||
            product.Product.Revision != 1 || product.Backlog.CalendarRevision != 0)
            throw new InvalidDataException("Editing or replay changed the wrong state.");
        var renamed = await reopened.ReadAsync(Id(2));
        if (renamed.Product != expected[^1].Single(receipt => receipt.Accepted).Product ||
            renamed.Backlog.Revision != Cards || renamed.Backlog.CalendarRevision != 0)
            throw new InvalidDataException("Rename not restored.");
        foreach (var result in expected.SelectMany(pair => pair))
            if (reopened.Storage.Registry.FindReceipt(result.ProductId, result.OperationId) != result)
                throw new InvalidDataException("Rename receipt not restored.");

        return report;
    }

    private static async Task<object> RunWorkloadsAsync(
        DesktopWorkspace workspace, double openMs, bool memory, RegistrationReceipt[][] expected)
    {
        var directory = await MeasureAsync("directory", memory, _ => workspace.ListProductsAsync(),
            (_, result) => CheckDirectory(result));
        var read = await MeasureAsync("read", memory, i => workspace.ReadAsync(Id(i % Products + 1)),
            (i, snapshot) => CheckSnapshot(i % Products + 1, snapshot));

        var edits = Enumerable.Range(0, Total).Select(i => new EditBacklogItem(Card(1, 1), $"新時段 {i:D2}",
            "", null, "", "", null, false)).ToArray();
        var receipts = new BacklogReceipt[Total];
        Task<BacklogReceipt> Apply(int i) => workspace.ExecuteAsync(Id(1), Id(5000 + i), Cards + i, edits[i]);

        var edit = await MeasureAsync("edit", memory, Apply, (i, receipt) =>
        {
            if (!receipt.Accepted || receipt.ProductId != Id(1) || receipt.OperationId != Id(5000 + i) ||
                receipt.Revision != Cards + i + 1)
                throw new InvalidDataException("Wrong edit receipt.");
            receipts[i] = receipt;
        });
        var replay = await MeasureAsync("replay", memory, Apply, (i, receipt) =>
        {
            if (receipt != receipts[i]) throw new InvalidDataException("Replay returned another receipt.");
        });

        var names = Enumerable.Range(0, Total).Select(i => new[]
        {
            new ProductChange(Id(2), Id(6000 + i), i + 1, $"早診 {i:D2}", RegistrationAction.Rename),
            new ProductChange(Id(2), Id(7000 + i), i + 1, $"晚診 {i:D2}", RegistrationAction.Rename)
        }).ToArray();
        var renamePair = await MeasureAsync("renamePair", memory,
            i => Task.WhenAll(workspace.ChangeProductAsync(names[i][0]), workspace.ChangeProductAsync(names[i][1])),
            (i, pair) =>
            {
                if (pair.Count(receipt => receipt.Accepted) != 1 ||
                    pair.Single(receipt => !receipt.Accepted).Error != "revision_conflict")
                    throw new InvalidDataException("Expected one accepted rename and one conflict.");
                for (var j = 0; j < 2; j++)
                {
                    var result = pair[j];
                    var command = names[i][j];
                    if (result.OperationId != command.OperationId || result.ProductId != Id(2) ||
                        result.Revision != i + 2 || result.Accepted &&
                        result.Product != new ProductSummary(Id(2), command.Name, i + 2))
                        throw new InvalidDataException("Incorrect rename receipt.");
                }
                expected[i] = pair;
            });

        return new { openMs, directory, read, edit, replay, renamePair };
    }

    private static async Task<Footprint[]> ObserveReadsAsync(string path)
    {
        Directory.CreateDirectory(path);
        using var workspace = DesktopWorkspace.Open(path);
        await SeedAsync(workspace);
        var checkpoints = new Footprint[11];
        checkpoints[0] = Footprint.Read();
        for (var batch = 1; batch < checkpoints.Length; batch++)
        {
            for (var i = 0; i < 100; i++)
            {
                CheckDirectory(await workspace.ListProductsAsync());
                CheckSnapshot(1, await workspace.ReadAsync(Id(1)));
            }
            checkpoints[batch] = Footprint.Read();
        }
        return checkpoints;
    }
}
