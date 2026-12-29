using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.ApplicationLifetimes;
using Avalonia.Markup.Xaml;
using Avalonia.Media;
using SprintSources.Http;

namespace WorkflowBoard.Desktop;

public static class Program
{
    [STAThread]
    public static int Main(string[] args)
    {
        if (string.Equals(Path.GetFileNameWithoutExtension(Environment.ProcessPath), "WorkflowBoard.Sprints",
            StringComparison.OrdinalIgnoreCase)) args = ["--sprints", .. args];
        var builder = BuildAvaloniaApp();
        if (OperatingSystem.IsWindows() && args is ["--sprints", ..])
            builder.With(new Win32PlatformOptions { RenderingMode = [Win32RenderingMode.Software] });
        return builder.StartWithClassicDesktopLifetime(args);
    }
    public static AppBuilder BuildAvaloniaApp() => AppBuilder.Configure<App>().UsePlatformDetect();
}

public sealed partial class App : Application
{
    public override void Initialize() => AvaloniaXamlLoader.Load(this);

    public override void OnFrameworkInitializationCompleted()
    {
        if (ApplicationLifetime is IClassicDesktopStyleApplicationLifetime lifetime)
        {
            try
            {
                if (lifetime.Args is ["--sprints", .. var sprintArgs])
                {
                    var folder = sprintArgs switch
                    {
                        [] => SprintProfile.DefaultFolder,
                        ["--profile", string path] when !string.IsNullOrWhiteSpace(path) => Path.GetFullPath(path),
                        _ => throw new ArgumentException("外部 Sprint 看板可用參數為 --profile <資料夾>。")
                    };
                    lifetime.MainWindow = new ExternalSprintWindow(new SprintProfile(folder))
                    {
                        WindowStartupLocation = WindowStartupLocation.CenterScreen
                    };
                    base.OnFrameworkInitializationCompleted();
                    return;
                }
                var directory = lifetime.Args switch
                {
                    null or [] => DesktopWorkspace.DefaultDirectory,
                    ["--data-dir", string path] when !string.IsNullOrWhiteSpace(path) => Path.GetFullPath(path),
                    _ => throw new ArgumentException("可用參數為 --data-dir <資料目錄>。")
                };
                var workspace = DesktopWorkspace.Open(directory);
                lifetime.Exit += (_, _) => workspace.Dispose();
                lifetime.ShutdownMode = ShutdownMode.OnLastWindowClose;
                lifetime.MainWindow = new MainWindow(workspace);
            }
            catch (Exception exception)
            {
                var close = Ui.Button("關閉", "primary");
                close.Click += (_, _) => lifetime.Shutdown(1);
                lifetime.MainWindow = new Window
                {
                    Title = "Workflow Board", Width = 520, Height = 300,
                    WindowStartupLocation = WindowStartupLocation.CenterScreen,
                    Content = new ScrollViewer { Content = new StackPanel
                    {
                        Margin = new Thickness(28), Spacing = 16, Children =
                        {
                            Ui.Text("無法開啟本機工作區", 21, bold: true),
                            new TextBlock { Text = exception.Message, TextWrapping = TextWrapping.Wrap },
                            Ui.Text("請確認資料夾權限，並關閉使用同一資料夾的其他程序。", 13),
                            close
                        }
                    }}
                };
            }
        }
        base.OnFrameworkInitializationCompleted();
    }
}
