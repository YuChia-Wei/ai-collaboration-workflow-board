using System.Text.Json;
using System.Text.Json.Nodes;
using ProductBacklog.Applications;
using ProductBacklog.Domains;
using ProductRegistry.Applications;
using ProductRegistry.Domains;
using WorkflowBoard.Composition;

namespace WorkflowBoard.Desktop;

public sealed record DesktopSnapshot(ProductSummary Product, BacklogView Backlog);

// One application session owns the database. Windows hold their own selected IDs, draft
// contents and revisions, never a shared mutable "current product".
public sealed partial class DesktopWorkspace : IDisposable
{
    private const string Registration = "registry";
    private const string Planning = "planning";
    private readonly WorkspaceLease _lease;
    private readonly PendingJournal _journal;
    private readonly ProductRegistryService _registry;
    private readonly ProductBacklogService _planning;
    private readonly Lock _gate = new();
    private bool _closed;
    private SprintSources.Http.SprintProfile? _sprints;

    internal SprintSources.Http.SprintProfile SprintWindowProfile()
    {
        lock (_gate)
        {
            ObjectDisposedException.ThrowIf(_closed, this);
            return (_sprints ??= new(SprintFolder)).ForWindow();
        }
    }

    private DesktopWorkspace(WorkspaceLease lease)
    {
        _lease = lease;
        Storage = BoardStorage.OpenDesktop(lease.DatabasePath, lease.IsNew);
        _registry = new ProductRegistryService(Storage.Registry);
        _planning = new ProductBacklogService(Storage.Backlog);
        _journal = new PendingJournal(lease);
    }

    public static string DefaultDirectory
    {
        get
        {
            var root = Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData,
                Environment.SpecialFolderOption.DoNotVerify);
            if (string.IsNullOrWhiteSpace(root))
                throw new DirectoryNotFoundException("無法取得本機使用者的應用資料位置。");
            return Path.Combine(root, "WorkflowBoard", "Desktop");
        }
    }

    public string DatabasePath => _lease.DatabasePath;
    public string SprintFolder => Path.TrimEndingDirectorySeparator(_lease.DirectoryPath).Equals(DefaultDirectory,
        OperatingSystem.IsWindows() ? StringComparison.OrdinalIgnoreCase : StringComparison.Ordinal)
        ? SprintSources.Http.SprintProfile.DefaultFolder
        : Path.Combine(_lease.DirectoryPath, "sprints");
    public BoardStorage Storage { get; }

    public static DesktopWorkspace Open(string directory)
    {
        var lease = WorkspaceLease.Acquire(directory);
        try
        {
            return new DesktopWorkspace(lease);
        }
        catch
        {
            lease.Dispose();
            throw;
        }
    }

    // The existing local application services are synchronous. Keep storage calls off the
    // UI thread and finish an active transaction before releasing the shared workspace.
    public Task<T> RunAsync<T>(Func<BoardStorage, T> operation) => Task.Run(() =>
    {
        lock (_gate)
        {
            ObjectDisposedException.ThrowIf(_closed, this);
            return operation(Storage);
        }
    });

    public Task<IReadOnlyList<ProductSummary>> ListProductsAsync() => RunAsync<IReadOnlyList<ProductSummary>>(_ =>
    {
        var products = new List<ProductSummary>();
        Guid? cursor = null;
        do
        {
            var page = _registry.List(ProductRegistryService.MaximumPageSize, cursor);
            products.AddRange(page.Items);
            cursor = page.NextCursor;
        } while (cursor.HasValue);
        return products;
    });

    public Task<DesktopSnapshot> ReadAsync(Guid productId) => RunAsync(_ =>
        new DesktopSnapshot(_registry.Get(productId), _planning.GetBacklog(productId)));

    public Task<RegistrationReceipt> ChangeProductAsync(ProductChange command) => RunAsync(_ =>
    {
        if (!Enum.IsDefined(command.Action) || command.ExpectedRevision < 0)
            throw new ArgumentException("請提供有效的產品操作與預期修訂。");
        Product.ValidateName(command.Name);
        var action = command.Action == RegistrationAction.Create ? "建立產品" : "產品改名";
        var pending = _journal.Save(command.ProductId, command.OperationId, Registration,
            $"{action}「{command.Name}」", JsonSerializer.SerializeToNode(command)!.AsObject());

        return Submit(pending, () => _registry.Change(command));
    });

    public Task<BacklogReceipt> ExecuteAsync(Guid productId, Guid operationId, int expectedRevision, PlanningChange change) =>
        RunAsync(_ =>
        {
            if (expectedRevision is < 0 or int.MaxValue)
                throw new ArgumentException("請提供有效的待辦或行事曆修訂。");
            var command = new BacklogOperation(productId, operationId, expectedRevision, PendingJournal.Actor, change);
            var pending = _journal.Save(productId, operationId, Planning, Describe(change),
                JsonSerializer.SerializeToNode(command, PendingJournal.PlanningJson)!.AsObject());

            return Submit(pending, () => _planning.Execute(command));
        });

    private T Submit<T>(PendingChange pending, Func<T> execute)
    {
        T receipt;
        try
        {
            receipt = execute();
        }
        catch (Exception error) when (error is ArgumentException or KeyNotFoundException or ProductIdentityConflict or BacklogConflict)
        {
            // Known input errors and operation-ID conflicts precede any new commit.
            _journal.Complete(pending);
            throw;
        }
        Verify(pending, receipt);
        _journal.Complete(pending);
        return receipt;
    }

    private static void Verify<T>(PendingChange pending, T receipt)
    {
        var valid = receipt switch
        {
            RegistrationReceipt r => r.ProductId == pending.ProductId && r.OperationId == pending.OperationId,
            BacklogReceipt r => r.ProductId == pending.ProductId && r.OperationId == pending.OperationId,
            RecoveryResult r => r.Change == pending,
            _ => false
        };
        if (!valid) throw new InvalidDataException("回條的產品或操作識別不符，請先查回原結果。");
    }

    public Task<RecoveryResult> ExecuteExtraAsync(Guid productId, Guid operationId,
        string kind, string description, JsonObject payload)
    {
        if (kind is Registration or Planning) throw new ArgumentException("請使用產品或待辦入口。");
        var body = payload.DeepClone().AsObject();
        return RunAsync(_ =>
        {
            var pending = _journal.Save(productId, operationId, kind, description, body);
            return Confirm(pending, HandleExtra(pending, kind, body, submit: true));
        });
    }

    private partial RecoveryResult HandleExtra(PendingChange change, string kind, JsonObject payload, bool submit);

    public Task<IReadOnlyList<PendingChange>> PendingAsync() =>
        RunAsync<IReadOnlyList<PendingChange>>(_ => _journal.List());

    public Task<RecoveryResult> RecoverAsync(Guid operationId, bool retry = false) =>
        RunAsync(_ => Recover(_journal.Get(operationId), retry));

    public Task<RecoveryResult> RecoverAsync(PendingChange change, bool retry = false) =>
        RunAsync(_ => Recover(_journal.Get(change), retry));

    private RecoveryResult Recover(PendingIntent intent, bool retry)
    {
        var pending = intent.Change;
        var product = pending.ProductId;
        var operation = pending.OperationId;
        if (intent.Kind == Registration)
        {
            var command = intent.Payload.Deserialize<ProductChange>();
            if (command is null || command.ProductId != product || command.OperationId != operation || !Enum.IsDefined(command.Action))
                throw new InvalidDataException("無法核對原產品操作。");
            var existing = _registry.FindReceipt(product, operation);
            if (existing is null && !retry) return new RecoveryResult(pending, null, null, null);
            // A receipt lookup alone does not compare the payload. The service verifies
            // the digest before returning a previous outcome, even after later revisions.
            var receipt = _registry.Change(command);
            Verify(pending, receipt);
            return Confirm(pending, new RecoveryResult(pending, receipt.Accepted, receipt.Revision, receipt.Error));
        }
        if (intent.Kind == Planning)
        {
            var command = intent.Payload.Deserialize<BacklogOperation>(PendingJournal.PlanningJson);
            if (command is not { Change: not null, Actor: PendingJournal.Actor } ||
                command.ProductId != product || command.OperationId != operation)
                throw new InvalidDataException("無法核對原待辦操作。");
            var existing = _planning.FindReceipt(product, operation);
            if (existing is null && !retry) return new RecoveryResult(pending, null, null, null);
            var receipt = _planning.Execute(command);
            Verify(pending, receipt);
            return Confirm(pending, new RecoveryResult(pending, receipt.Accepted, receipt.Revision, receipt.Error));
        }

        var result = HandleExtra(pending, intent.Kind, intent.Payload, submit: false);
        Verify(pending, result);
        if (result.Accepted is null && retry)
            result = HandleExtra(pending, intent.Kind, intent.Payload, submit: true);
        return Confirm(pending, result);
    }

    private RecoveryResult Confirm(PendingChange pending, RecoveryResult result)
    {
        Verify(pending, result);
        if (result.Accepted.HasValue) _journal.Complete(pending);
        return result;
    }

    private static string Describe(PlanningChange change) => change switch
    {
        CreateBacklogItem c => $"新增 {c.Kind}「{c.Title}」",
        CreateStoryWithParents c => $"新增 User Story「{c.Title}」與上層需求",
        EditBacklogItem c => $"編輯需求「{c.Title}」",
        MoveBacklogItem => "調整需求順序",
        TransitionBacklogItem c => $"切換工作階段至 {c.ToState}",
        ConfigureFlow c => $"設定 {c.Kind} 狀態流程",
        ConfigureSprints => "設定 Sprint 週期",
        CreateSprint c => $"建立 Sprint「{c.Name}」",
        RescheduleSprint => "調整 Sprint 排程",
        _ => throw new ArgumentException("無法辨認規劃操作。")
    };

    public void Dispose()
    {
        lock (_gate)
        {
            if (_closed) return;
            _closed = true;
            _sprints?.ClearSession(false);
            _sprints?.ClearSession(true);
            _lease.Dispose();
        }
    }
}
