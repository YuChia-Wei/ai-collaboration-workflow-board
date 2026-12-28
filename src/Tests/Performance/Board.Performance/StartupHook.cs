using System.Runtime;
using System.Text.Json;

// Loaded only by the memory run in its two child processes. No HTTP surface or product dependency.
// The runtime looks for this exact type name in the global namespace.
internal static class StartupHook
{
    private const string Prefix = "BoardMemory/1 ";

    public static void Initialize() =>
        new Thread(Observe) { IsBackground = true, Name = "Board allocation counters" }.Start();

    private static void Observe()
    {
        using var input = Console.OpenStandardInput();
        var command = new byte[1];
        Counters? start = null;
        while (input.Read(command, 0, 1) == 1)
        {
            switch ((char)command[0])
            {
                case 'B' when start is null:
                    start = Counters.Read();
                    Console.WriteLine(Prefix + """{"begun":true}""");
                    break;
                case 'E' when start is { } before:
                    var end = Counters.Read();
                    start = null;
                    Write(new
                    {
                        allocatedBytes = end.Allocated - before.Allocated,
                        gen0 = end.Gen0 - before.Gen0,
                        gen1 = end.Gen1 - before.Gen1,
                        gen2 = end.Gen2 - before.Gen2,
                        pauseTicks = end.Pause - before.Pause
                    });
                    break;
                case 'H' when start is null:
                    // Collection is restricted to the edges of a scenario, outside every measurement.
                    Write(new
                    {
                        liveBytes = GC.GetTotalMemory(forceFullCollection: true),
                        workingSetBytes = Environment.WorkingSet,
                        runtime = Environment.Version.ToString(),
                        serverGC = GCSettings.IsServerGC
                    });
                    break;
                default:
                    throw new InvalidOperationException("Unexpected memory probe command");
            }
        }
    }

    private static void Write<T>(T result) => Console.WriteLine(Prefix + JsonSerializer.Serialize(result));

    private readonly record struct Counters(long Allocated, int Gen0, int Gen1, int Gen2, long Pause)
    {
        // One HTTP operation can span several thread-pool workers.
        public static Counters Read() => new(GC.GetTotalAllocatedBytes(precise: true),
            GC.CollectionCount(0), GC.CollectionCount(1), GC.CollectionCount(2), GC.GetTotalPauseDuration().Ticks);
    }
}
