using Avalonia.Controls;
using Avalonia.Threading;
using SourceObservation.Applications.Sprints;

namespace WorkflowBoard.Desktop;

public sealed partial class MainWindow
{
    private readonly Grid _shell = new();
    private readonly Grid _local;
    private ExternalSprintView? _external;
    private enum View { Workspace, Connected, Product }
    private View _view, _lastSprint = View.Connected;
    private sealed record Location(View Panel, Guid? Product, string Section, Guid? Item);
    private readonly List<Location> _history = [];
    private bool _restoring;

    // Preserve both live views. History stores identifiers, never controls or service credentials.
    private void Remember()
    {
        if (_restoring) return;
        var previous = new Location(_view, _current?.Product.Id, _section, _rememberItem);
        if (_history.LastOrDefault() == previous) return;
        if (_history.Count == 32) _history.RemoveAt(0);
        _history.Add(previous);
    }

    private void SwitchPanel(bool sprint) => NavigateTo(sprint ? _lastSprint : View.Workspace);

    private void NavigateTo(View next, string? source = null)
    {
        if (_closed || _writing || _external?.Writing == true || OwnedWindows.Count != 0 ||
            _page.Content is FeaturePage { IsSubmitting: true } || next == _view) return;
        try
        {
            if (next == View.Connected && _external == null)
            {
                _external = new ExternalSprintView(_workspace.SprintWindowProfile(), this,
                    () => SwitchPanel(false), () => NavigateTo(View.Product));
                _shell.Children.Add(_external);
            }
            if (next == View.Product) PrepareProductSprint();
            CancelCardGesture();
            Remember();
            _view = next;
            if (next != View.Workspace) _lastSprint = next;
            _local.IsVisible = next == View.Workspace;
            if (_external != null) _external.IsVisible = next == View.Connected;
            if (_productPanel != null) _productPanel.IsVisible = next == View.Product;
            if (next == View.Connected && source != null) _external!.ShowSource(source);
            Title = next != View.Workspace ? "Workflow Board · Sprint 看板" :
                _current == null ? "Workflow Board" : _current.Product.Name + "  ·  Workflow Board";
            Dispatcher.UIThread.Post(() =>
            {
                if (_closed || _view != next) return;
                if (next == View.Workspace) _search.Focus();
                else if (next == View.Product) _productSearch.Focus();
                else _external!.FocusNavigation();
            }, DispatcherPriority.Loaded);
        }
        catch (SprintFault error) { Notify(error.Message, true); }
    }

    private bool CancelCardGesture()
    {
        if (_view == View.Connected) { _external?.CancelDrag(); return false; }
        var page = _view == View.Product ? _productCards.Content : _page.Content;
        return page is Grid { Tag: CardDrag<ProductBacklog.Domains.Item, LocalDrop> drag } && drag.Cancel();
    }

    private async Task BackAsync()
    {
        if (_closed || _writing || _restoring || OwnedWindows.Count > 0 || _external?.Writing == true) return;
        if (_external is { IsVisible: true } && _external.Back()) return;
        if (CancelCardGesture()) return;
        if (_view == View.Product && _productSelection != null) { FilterProductSprint(); return; }
        if (_history.Count == 0) return;
        _restoring = true;
        try
        {
            var previous = _history[^1];
            if (previous.Panel != _view)
            {
                NavigateTo(previous.Panel);
                if (_view == previous.Panel) _history.RemoveAt(_history.Count - 1);
                return;
            }
            if (!await CanLeaveAsync()) return;
            _history.RemoveAt(_history.Count - 1);
            _section = previous.Section;
            if (previous.Product != _current?.Product.Id)
            {
                await LoadAsync(previous.Product, false);
                BindDirectory();
            }
            if (_section == "backlog" && previous.Item is Guid id) SelectItem(id);
            else ShowSection(_section);
        }
        finally { _restoring = false; }
    }
}
