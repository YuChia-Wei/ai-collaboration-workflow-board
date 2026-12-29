using System.Diagnostics;
using System.Text.Json;
using Avalonia;
using Avalonia.Automation;
using Avalonia.Controls;
using Avalonia.Threading;
using Avalonia.VisualTree;
using ProductRegistry.Applications;
using WorkflowBoard.Desktop;
using static Board.Desktop.Performance.Measurements;

namespace Board.Desktop.Performance;

internal static class WindowSample
{
    private const string Ready = "board-desktop-ready";

    // Seed outside the measured process so first use of .NET, the UI and SQLite counts towards startup.
    public static async Task<object> LaunchAsync(string folder, bool large)
    {
        using (var workspace = DesktopWorkspace.Open(folder))
            await Fixture.SeedAsync(workspace, large);

        var host = Environment.ProcessPath ?? throw new InvalidOperationException("Missing process path.");
        var start = new ProcessStartInfo(host) { UseShellExecute = false, RedirectStandardOutput = true };
        if (Path.GetFileNameWithoutExtension(host).Equals("dotnet", StringComparison.OrdinalIgnoreCase))
            start.ArgumentList.Add(typeof(WindowSample).Assembly.Location);
        start.ArgumentList.Add(large ? "--large-window-worker" : "--window-worker");
        start.ArgumentList.Add(folder);

        using var timeout = new CancellationTokenSource(TimeSpan.FromMinutes(2));
        var timestamp = Stopwatch.GetTimestamp();
        using var process = Process.Start(start) ?? throw new InvalidOperationException("Window did not launch.");
        try
        {
            var signal = await process.StandardOutput.ReadLineAsync(timeout.Token);
            var startupMs = Stopwatch.GetElapsedTime(timestamp).TotalMilliseconds;
            if (signal != Ready) throw new InvalidDataException("Desktop closed before becoming ready.");
            var json = await process.StandardOutput.ReadToEndAsync(timeout.Token);
            await process.WaitForExitAsync(timeout.Token);
            if (process.ExitCode != 0) throw new InvalidOperationException("Desktop measurement failed.");
            return new { startupMs, interaction = JsonSerializer.Deserialize<JsonElement>(json) };
        }
        finally
        {
            if (!process.HasExited) process.Kill();
        }
    }

    // The worker runs the real desktop lifetime. No automation hooks are added to the product.
    public static int Run(string folder, bool large)
    {
        object? report = null;
        var exit = WorkflowBoard.Desktop.Program.BuildAvaloniaApp().StartWithClassicDesktopLifetime(
            ["--data-dir", folder], lifetime => lifetime.Startup += (_, _) =>
                Dispatcher.UIThread.Post(async () =>
                {
                    try
                    {
                        report = await MeasureWindowAsync(lifetime.MainWindow as MainWindow ??
                            throw new InvalidOperationException("Desktop main window missing."), large);
                    }
                    catch (Exception error)
                    {
                        Console.Error.WriteLine(error);
                    }
                    finally
                    {
                        lifetime.Shutdown(report is null ? 1 : 0);
                    }
                }, DispatcherPriority.Background));
        if (exit != 0 || report is null) return 1;
        Console.WriteLine(JsonSerializer.Serialize(report, JsonSerializerOptions.Web));
        return 0;
    }

    private static async Task<object> MeasureWindowAsync(MainWindow window, bool large)
    {
        T? Find<T>(string id) where T : Control => window.GetVisualDescendants().OfType<T>()
            .SingleOrDefault(control => AutomationProperties.GetAutomationId(control) == id);

        var size = Fixture.Size(large);
        bool Loaded(ListBox products, ListBox cards, Button add, int product, int count, bool cleared = false)
        {
            // Clearing a search keeps the selection. The last row remains visible in the virtualized list.
            var index = large && cleared ? size.Focus - 1 : 0;
            var title = Fixture.Title(product, count == 1 ? size.Focus : index + 1);
            return products.Items.Count == size.Products && products.SelectedItem is ProductSummary row &&
                row.Id == Fixture.Id(product) && cards.Items.Count == count && add.IsEffectivelyEnabled &&
                add.IsEffectivelyVisible && (!large || cards.SelectedIndex == index) &&
                cards.ContainerFromIndex(index) is { IsEffectivelyVisible: true } shown &&
                shown.GetVisualDescendants().OfType<TextBlock>().Any(text => text.IsEffectivelyVisible &&
                    text.Bounds.Width > 0 && text.Text == title);
        }

        // MainWindow.Opened performs two asynchronous reads before attaching the backlog page.
        await WaitForFrameAsync(window, () => window.IsVisible && window.IsLoaded &&
            Find<ListBox>("Products") is { } list && Find<ListBox>("BacklogList") is { } backlog &&
            Find<Button>("AddItem") is { } create && Find<TextBox>("ItemSearch") is { IsEffectivelyEnabled: true } &&
            Loaded(list, backlog, create, 1, size.Cards), "initial product");
        var products = Find<ListBox>("Products")!;
        var cards = Find<ListBox>("BacklogList")!;
        var filter = Find<TextBox>("ItemSearch")!;
        var add = Find<Button>("AddItem")!;
        Console.WriteLine(Ready);
        var initial = Footprint.Read();
        var switches = new double[Samples];
        var filters = new double[Samples];
        for (var i = 0; i < Total; i++)
        {
            var next = i % 2 == 0 ? 2 : 1;
            var from = Stopwatch.GetTimestamp();
            products.SelectedIndex = next - 1;
            await WaitForFrameAsync(window, () => Loaded(products, cards, add, next, size.Cards),
                $"product switch {i + 1}");
            if (i >= Warmup) switches[i - Warmup] = Stopwatch.GetElapsedTime(from).TotalMilliseconds;
        }
        var selected = products.SelectedIndex + 1;
        for (var i = 0; i < Total; i++)
        {
            var narrow = i % 2 == 0;
            var from = Stopwatch.GetTimestamp();
            filter.Text = narrow ? Fixture.Title(selected, size.Focus) : "";
            await WaitForFrameAsync(window, () => Loaded(products, cards, add, selected, narrow ? 1 : size.Cards, !narrow),
                $"filter {i + 1}");
            if (i >= Warmup) filters[i - Warmup] = Stopwatch.GetElapsedTime(from).TotalMilliseconds;
        }
        return new { initial, after = Footprint.Read(), selectProduct = Latency(switches), filterItems = Latency(filters) };
    }

    private static async Task WaitForFrameAsync(Window window, Func<bool> ready, string operation)
    {
        var deadline = Stopwatch.GetTimestamp();
        do
        {
            var frame = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
            window.RequestAnimationFrame(_ => frame.TrySetResult());
            try { await frame.Task.WaitAsync(TimeSpan.FromSeconds(5)); }
            catch (TimeoutException) { break; }
            if (ready()) return;
        } while (Stopwatch.GetElapsedTime(deadline) < TimeSpan.FromSeconds(5));
        var controls = window.GetVisualDescendants().OfType<Control>().ToArray();
        T? Find<T>(string id) where T : Control => controls.OfType<T>()
            .FirstOrDefault(control => AutomationProperties.GetAutomationId(control) == id);
        var products = Find<ListBox>("Products");
        var cards = Find<ListBox>("BacklogList");
        var add = Find<Button>("AddItem");
        var labels = cards?.ContainerFromIndex(0)?.GetVisualDescendants().OfType<TextBlock>()
            .Where(label => label.IsEffectivelyVisible).Select(label => label.Text).ToArray() ?? [];
        var visible = cards?.GetVisualDescendants().OfType<TextBlock>()
            .Where(label => label.IsEffectivelyVisible && label.Text?.StartsWith("時段 ", StringComparison.Ordinal) == true)
            .Select(label => label.Text).Take(12).ToArray() ?? [];
        throw new TimeoutException($"No matching controls after {operation}. " +
            $"Selected index={products?.SelectedIndex}, id={(products?.SelectedItem as ProductSummary)?.Id}, " +
            $"cards={cards?.Items.Count}, first=[{string.Join(" | ", labels)}], " +
            $"card selection={cards?.SelectedIndex}, titles=[{string.Join(" | ", visible)}], " +
            $"enabled={add?.IsEffectivelyEnabled}, visible={add?.IsEffectivelyVisible}, " +
            $"status={Find<TextBlock>("Status")?.Text}.");
    }
}
