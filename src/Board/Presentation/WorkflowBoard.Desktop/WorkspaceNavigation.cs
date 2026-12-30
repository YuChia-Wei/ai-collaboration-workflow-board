using Avalonia.Controls;
using Avalonia.Threading;
using SourceObservation.Applications.Sprints;

namespace WorkflowBoard.Desktop;

public sealed partial class MainWindow
{
    private readonly Grid _shell = new();
    private readonly Grid _local;
    private ExternalSprintView? _external;
    private sealed record Location(bool External, Guid? Product, string Section, Guid? Item);
    private readonly List<Location> _history = [];
    private bool _restoring;

    // Preserve both live views. History stores identifiers, never controls or service credentials.
    private void Remember()
    {
        if (_restoring) return;
        var previous = new Location(!_local.IsVisible, _current?.Product.Id, _section, _rememberItem);
        if (_history.LastOrDefault() == previous) return;
        if (_history.Count == 32) _history.RemoveAt(0);
        _history.Add(previous);
    }

    private void SwitchPanel(bool external)
    {
        if (_closed || _writing || _external?.Writing == true || OwnedWindows.Count != 0 ||
            _page.Content is FeaturePage { IsSubmitting: true } || _local.IsVisible != external) return;
        try
        {
            if (_external == null)
            {
                _external = new ExternalSprintView(_workspace.SprintWindowProfile(), this, () => SwitchPanel(false));
                _shell.Children.Add(_external);
            }
            Remember();
            _local.IsVisible = !external;
            _external.IsVisible = external;
            Title = external ? "Workflow Board · 外部 Sprint" :
                _current == null ? "Workflow Board" : _current.Product.Name + "  ·  Workflow Board";
            Dispatcher.UIThread.Post(() =>
            {
                if (_closed) return;
                if (_local.IsVisible) _search.Focus();
                else _external.FocusNavigation();
            }, DispatcherPriority.Loaded);
        }
        catch (SprintFault error) { Notify(error.Message, true); }
    }

    private async Task BackAsync()
    {
        if (_closed || _writing || _restoring || OwnedWindows.Count > 0 || _external?.Writing == true) return;
        if (_external is { IsVisible: true } && _external.Back()) return;
        if (_local.IsVisible && _page.Content is Grid { Tag: CardDrag<ProductBacklog.Domains.Item, LocalDrop> drag } && drag.Cancel()) return;
        if (_history.Count == 0) return;
        _restoring = true;
        try
        {
            var previous = _history[^1];
            if (previous.External == _local.IsVisible)
            {
                SwitchPanel(previous.External);
                if (_local.IsVisible != previous.External) _history.RemoveAt(_history.Count - 1);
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
