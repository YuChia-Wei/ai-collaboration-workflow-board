using System.Runtime;
using System.Runtime.InteropServices;
using System.Text.Json;

namespace Board.Desktop.Performance;

internal static class Program
{
    private const string Usage = "Board.Desktop.Performance --data-root <existing scratch directory> [--window|--large-window]";

    [STAThread]
    public static int Main(string[] args)
    {
        try
        {
            if (args is ["--window-worker" or "--large-window-worker", var folder] && Console.IsOutputRedirected &&
                Path.IsPathFullyQualified(folder) && Directory.Exists(folder) &&
                Path.GetFileName(folder) is { } name && name.StartsWith("board-desktop-", StringComparison.Ordinal) &&
                Guid.TryParseExact(name["board-desktop-".Length..], "N", out _))
                return WindowSample.Run(folder, args[0] == "--large-window-worker");

            if (args is not (["--data-root", _] or ["--data-root", _, "--window" or "--large-window"]) ||
                !Directory.Exists(args[1]))
                throw new ArgumentException(Usage);
            var root = Path.Join(Path.GetFullPath(args[1]), $"board-desktop-{Guid.NewGuid():N}");
            Directory.CreateDirectory(root);
            var window = args.Length == 3;
            var large = window && args[2] == "--large-window";
            var size = Fixture.Size(large);
            var result = window
                ? WindowSample.LaunchAsync(root, large).GetAwaiter().GetResult()
                : WorkspaceSample.RunAsync(root).WaitAsync(TimeSpan.FromMinutes(3)).GetAwaiter().GetResult();
            var report = new
            {
                version = "board-desktop-v1",
                mode = window ? args[2][2..] : "workspace",
                platform = RuntimeInformation.OSDescription,
                architecture = RuntimeInformation.ProcessArchitecture.ToString(),
                runtime = RuntimeInformation.FrameworkDescription,
                serverGc = GCSettings.IsServerGC,
#if DEBUG
                configuration = "Debug",
#else
                configuration = "Release",
#endif
                dataset = new { products = size.Products, itemsPerProduct = size.Cards },
                warmup = Measurements.Warmup,
                samples = Measurements.Samples,
                result
            };
            Console.WriteLine(JsonSerializer.Serialize(report, JsonSerializerOptions.Web));
            return 0;
        }
        catch (Exception error)
        {
            Console.Error.WriteLine(error);
            return 1;
        }
    }
}
