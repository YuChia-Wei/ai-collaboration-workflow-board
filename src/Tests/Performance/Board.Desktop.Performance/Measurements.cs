using System.Diagnostics;

namespace Board.Desktop.Performance;

internal static class Measurements
{
    public const int Warmup = 5;
    public const int Samples = 50;
    public const int Total = Warmup + Samples;

    public static object Latency(double[] values)
    {
        if (values.Length != Samples || values.Any(value => value < 0 || !double.IsFinite(value)))
            throw new InvalidDataException("Invalid desktop sample.");
        var sorted = values.Order().ToArray();
        double NearestRank(int percent) => sorted[(Samples * percent + 99) / 100 - 1];
        return new { p50Ms = NearestRank(50), p95Ms = NearestRank(95), maxMs = sorted[^1], samplesMs = values };
    }

    public static async Task<object> MeasureAsync<T>(
        string name, bool memory, Func<int, Task<T>> perform, Action<int, T> verify)
    {
        var durations = new double[Samples];
        var allocated = new long[Samples];
        long pauseTicks = 0;
        int gen0 = 0, gen1 = 0, gen2 = 0;
        for (var i = 0; i < Total; i++)
        {
            try
            {
                var before = memory ? Counters.Read() : default;
                var start = Stopwatch.GetTimestamp();
                var result = await perform(i);
                var elapsed = Stopwatch.GetElapsedTime(start);
                var after = memory ? Counters.Read() : default;
                if (elapsed > TimeSpan.FromSeconds(5))
                    throw new TimeoutException($"Operation took {elapsed.TotalMilliseconds} ms.");
                verify(i, result);
                if (i < Warmup) continue;
                durations[i - Warmup] = elapsed.TotalMilliseconds;
                if (!memory) continue;
                allocated[i - Warmup] = after.Bytes - before.Bytes;
                gen0 += after.Gen0 - before.Gen0;
                gen1 += after.Gen1 - before.Gen1;
                gen2 += after.Gen2 - before.Gen2;
                pauseTicks += after.PauseTicks - before.PauseTicks;
            }
            catch (Exception error)
            {
                throw new InvalidOperationException($"{name} {(memory ? "memory" : "timing")} iteration {i + 1} failed.", error);
            }
        }

        if (!memory) return Latency(durations);
        return new
        {
            bytesPerOperation = allocated.Average(),
            samplesBytes = allocated,
            gen0, gen1, gen2,
            pauseMs = TimeSpan.FromTicks(pauseTicks).TotalMilliseconds
        };
    }

    private readonly record struct Counters(long Bytes, int Gen0, int Gen1, int Gen2, long PauseTicks)
    {
        public static Counters Read() => new(GC.GetTotalAllocatedBytes(true),
            GC.CollectionCount(0), GC.CollectionCount(1), GC.CollectionCount(2), GC.GetTotalPauseDuration().Ticks);
    }
}

internal readonly record struct Footprint(long LiveManagedBytes, long WorkingSetBytes, long? ProcessPeakBytes, int? Handles)
{
    public static Footprint Read()
    {
        var managed = GC.GetTotalMemory(true);
        using var process = Process.GetCurrentProcess();
        var peak = process.PeakWorkingSet64;
        return new(managed, process.WorkingSet64, peak > 0 ? peak : null,
            OperatingSystem.IsWindows() ? process.HandleCount : null);
    }
}
