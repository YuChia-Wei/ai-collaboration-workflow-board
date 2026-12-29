using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.Json.Serialization.Metadata;
using ProductBacklog.Domains;

namespace WorkflowBoard.Desktop;

public sealed record PendingChange(Guid ProductId, Guid OperationId, string Description, DateTimeOffset SubmittedAt)
{
    public string Scope { get; init; } = "";
}

public sealed record RecoveryResult(PendingChange Change, bool? Accepted, long? Revision, string? Error);

internal sealed record PendingIntent(int Version, Guid WorkspaceId, string Actor, PendingChange Change, string Kind, JsonObject Payload);

// An entry becomes visible only once the complete command is durable. A staged file alone
// means the process never reached the application service and must not submit it on startup.
internal sealed class PendingJournal
{
    public const string Actor = "local-owner";
    private const int Format = 1;
    private readonly Guid _workspace;
    private readonly string _directory;

    public PendingJournal(WorkspaceLease lease)
    {
        _workspace = lease.Id;
        _directory = Path.Combine(lease.DirectoryPath, "pending");
        if (OperatingSystem.IsWindows())
            Directory.CreateDirectory(_directory);
        else
            Directory.CreateDirectory(_directory, UnixFileMode.UserRead | UnixFileMode.UserWrite | UnixFileMode.UserExecute);
        if (File.GetAttributes(_directory).HasFlag(FileAttributes.ReparsePoint))
            throw new InvalidDataException("待確認資料夾不得指向其他位置。");
    }

    // Persist stable command names. Never deserialize arbitrary CLR names from a local file.
    public static JsonSerializerOptions PlanningJson { get; } = new()
    {
        TypeInfoResolver = new DefaultJsonTypeInfoResolver
        {
            Modifiers =
            {
                type =>
                {
                    if (type.Type != typeof(PlanningChange)) return;
                    type.PolymorphismOptions = new JsonPolymorphismOptions
                    {
                        DerivedTypes =
                        {
                            new JsonDerivedType(typeof(CreateBacklogItem), "create"),
                            new JsonDerivedType(typeof(CreateStoryWithParents), "story"),
                            new JsonDerivedType(typeof(EditBacklogItem), "edit"),
                            new JsonDerivedType(typeof(MoveBacklogItem), "move"),
                            new JsonDerivedType(typeof(ConfigureSprints), "settings"),
                            new JsonDerivedType(typeof(CreateSprint), "sprint"),
                            new JsonDerivedType(typeof(RescheduleSprint), "reschedule"),
                            new JsonDerivedType(typeof(ConfigureFlow), "flow"),
                            new JsonDerivedType(typeof(TransitionBacklogItem), "transition")
                        }
                    };
                }
            }
        }
    };

    public PendingChange Save(Guid productId, Guid operationId, string kind, string description, JsonObject payload)
    {
        if (productId == Guid.Empty || operationId == Guid.Empty)
            throw new ArgumentException("產品和操作需要有效的識別碼。");
        var change = new PendingChange(productId, operationId, description, DateTimeOffset.UtcNow) { Scope = Scope(kind) };
        var destination = PathFor(change);
        if (File.Exists(destination))
            throw new InvalidOperationException("這筆操作仍待確認，請先查回原結果。");

        // A previous process may have been interrupted before moving its staging file.
        // Never overwrite that file, even if the caller retries the same operation ID.
        var staged = Path.Combine(_directory, $"{Guid.NewGuid():N}.writing");
        using (var file = File.Open(staged, FileMode.CreateNew, FileAccess.Write, FileShare.None))
        {
            JsonSerializer.Serialize(file, new PendingIntent(Format, _workspace, Actor, change, kind, payload));
            file.Flush(flushToDisk: true);
        }
        File.Move(staged, destination);
        return change;
    }

    public void Complete(PendingChange change) => File.Delete(PathFor(change));

    public PendingChange[] List() =>
        Directory.EnumerateFiles(_directory, "*.json").Select(path => Read(path).Change)
            .OrderBy(change => change.SubmittedAt).ToArray();

    public PendingIntent Get(Guid operationId)
    {
        var paths = Directory.EnumerateFiles(_directory, $"*-{operationId:N}.json").Take(2).ToArray();
        return paths.Length switch
        {
            0 => throw new KeyNotFoundException("找不到這筆待確認操作，請重新讀取。"),
            1 => Read(paths[0]),
            _ => throw new InvalidOperationException("不同產品或範圍有相同的操作識別，請依原資料確認。")
        };
    }

    public PendingIntent Get(PendingChange change)
    {
        var intent = Read(PathFor(change));
        if (intent.Change != change)
            throw new InvalidOperationException("待確認操作已變更，請重新讀取。");
        return intent;
    }

    private PendingIntent Read(string path)
    {
        if (File.GetAttributes(path).HasFlag(FileAttributes.ReparsePoint))
            throw new InvalidDataException("待確認操作不得指向其他位置。");
        using var file = File.OpenRead(path);
        var intent = JsonSerializer.Deserialize<PendingIntent>(file);
        if (intent is not { Version: Format, Actor: Actor, Payload: not null, Change: not null, Kind: not null } ||
            intent.WorkspaceId != _workspace || intent.Change.Scope != Scope(intent.Kind) || PathFor(intent.Change) != path)
            throw new InvalidDataException("無法核對原資料空間或命令版本，已保留待確認操作。");
        return intent;
    }

    private string PathFor(PendingChange change) =>
        Path.Combine(_directory, $"{change.ProductId:N}-{Scope(change.Scope)}-{change.OperationId:N}.json");

    private static string Scope(string kind)
    {
        var scope = kind.Split('.', 2)[0];
        if (scope.Length is < 1 or > 40 || !scope.All(char.IsAsciiLetterOrDigit))
            throw new InvalidDataException("無法辨認待確認操作的範圍。");
        return scope;
    }
}
