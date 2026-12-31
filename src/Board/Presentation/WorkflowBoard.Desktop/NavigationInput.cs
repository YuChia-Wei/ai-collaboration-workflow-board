using Avalonia.Controls;
using Avalonia.Input;
using Avalonia.Interactivity;

namespace WorkflowBoard.Desktop;

internal static class NavigationInput
{
    // A mouse side button and the conventional browser shortcuts share the
    // window's normal return path, including pending-write and draft checks.
    public static void Bind(Window window, Action back)
    {
        window.AddHandler(InputElement.PointerPressedEvent, (_, args) =>
        {
            if (!args.GetCurrentPoint(window).Properties.IsXButton1Pressed) return;
            args.Handled = true;
            back();
        }, RoutingStrategies.Tunnel);
        window.AddHandler(InputElement.KeyDownEvent, (_, args) =>
        {
            if (args.Key != Key.BrowserBack && (args.Key != Key.Left || args.KeyModifiers != KeyModifiers.Alt)) return;
            args.Handled = true;
            back();
        }, RoutingStrategies.Tunnel);
    }
}
