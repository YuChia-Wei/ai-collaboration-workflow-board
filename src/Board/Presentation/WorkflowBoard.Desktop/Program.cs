using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.ApplicationLifetimes;
using Avalonia.Markup.Xaml;
using Avalonia.Media;

namespace WorkflowBoard.Desktop;

public static class Program
{
    [STAThread]
    public static int Main(string[] args) => BuildAvaloniaApp().StartWithClassicDesktopLifetime(args);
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
