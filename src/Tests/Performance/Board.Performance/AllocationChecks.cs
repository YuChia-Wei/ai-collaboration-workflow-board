using System.Runtime.CompilerServices;
using System.Text.Json;
using System.Text.Json.Nodes;
using ProductRegistry.Applications;
using ProductRegistry.Domains;
using WorkflowBoard.Composition;
using WorkflowCollaboration.Applications;

namespace Board.Performance;

internal static class AllocationChecks
{
    private const int Rounds = 7;

    // This executable runs separately from the two services, with its own disposable database.
    public static void Main(string[] args)
    {
        var storage = new BoardStorage(args.Single());
        var registry = new ProductRegistryService(storage.Registry);
        var planner = CollaborationAccess.Local("local-owner", true);
        var examples = JsonNode.Parse(File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "examples.json")))!;
        var query = examples.AsArray().Single(item => (string?)item!["id"] == "P03")!["value"]!.AsObject();
        var boxed = Box(100);
        var fullName = string.Concat(Enumerable.Repeat("🧪", 160));
        var control = new
        {
            boxAndUnbox = Measure(() => Unbox(Box(100)), 100, 10000),
            unbox = Measure(() => Unbox(boxed), 100, 10000),
            validateName = Measure(() => Product.ValidateName(fullName).Length, 320, 10000)
        };

        var pages = new List<object>();
        var count = 0;
        foreach (var size in new[] { 1, 12, 100 })
        {
            while (count < size)
            {
                count++;
                var receipt = registry.Change(new ProductChange(Id(count), Guid.NewGuid(), 0, Name(count), RegistrationAction.Create));
                if (!receipt.Accepted || receipt.Revision != 1) throw new InvalidDataException("Registration failed");
            }

            JsonObject Projects() => storage.Collaboration.Query(query, planner);
            CheckPage(registry.List(100, null), Projects(), size);
            pages.Add(new
            {
                size,
                registry = Measure(() => registry.List(100, null).Items.Count, size, 200),
                collaboration = Measure(() => Projects()["items"]!.AsArray().Count, size, 200)
            });
        }

        Console.WriteLine(JsonSerializer.Serialize(new { rounds = Rounds, control, pages, il = BoxingSites.Inspect() }));
    }

    private static Guid Id(int index) => Guid.Parse($"00000000-0000-0000-0000-{index:D12}");
    private static string Name(int index) => $"產品🧪 {index:D3}";

    private static void CheckPage(ProductPage page, JsonObject directory, int count)
    {
        var items = directory["items"]!.AsArray();
        if (page.Items.Count != count || items.Count != count || page.NextCursor != null ||
            (bool)directory["has_more"]! || directory["cursor"] != null)
            throw new InvalidDataException("Incomplete directory");

        for (var i = 0; i < count; i++)
        {
            var expected = new ProductSummary(Id(i + 1), Name(i + 1), 1);
            var row = items[i]!;
            if (page.Items[i] != expected || (string?)row["project_ref"]!["project_id"] != expected.Id.ToString() ||
                (string?)row["name"] != expected.Name || (int)row["revision"]! != 1)
                throw new InvalidDataException("Directory identity, order or revision changed");
        }
    }

    // Only synchronous work belongs in this thread-local measurement. Keep inputs and delegates outside.
    private static double Measure(Func<int> operation, int expected, int iterations)
    {
        var values = new double[Rounds];
        for (int round = -1; round < Rounds; round++)
        {
            var before = GC.GetAllocatedBytesForCurrentThread();
            for (var i = 0; i < iterations; i++)
                if (operation() != expected) throw new InvalidDataException("Allocation check returned an unexpected result");
            var bytes = GC.GetAllocatedBytesForCurrentThread() - before;
            if (round >= 0) values[round] = (double)bytes / iterations;
        }
        Array.Sort(values);
        return values[Rounds / 2];
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    internal static object Box(int value) => value;

    [MethodImpl(MethodImplOptions.NoInlining)]
    internal static int Unbox(object value) => (int)value;
}
