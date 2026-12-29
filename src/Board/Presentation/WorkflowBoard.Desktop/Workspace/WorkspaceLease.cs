using System.Security.Principal;
using System.Text.Json;

namespace WorkflowBoard.Desktop;

// Keep the manifest open for the whole session, including startup and recovery.
internal sealed class WorkspaceLease : IDisposable
{
    private const int Format = 1;
    private sealed record Manifest(int Version, Guid WorkspaceId, string Owner);
    private readonly FileStream _lease;

    public string DirectoryPath { get; }
    public string DatabasePath { get; }
    public Guid Id { get; }
    public bool IsNew { get; }

    private WorkspaceLease(FileStream lease, string directory, bool create)
    {
        _lease = lease;
        IsNew = create;
        DirectoryPath = directory;
        DatabasePath = Path.Combine(directory, "workflow-board.sqlite");
        if (create)
        {
            Id = Guid.NewGuid();
            JsonSerializer.Serialize(lease, new Manifest(Format, Id, CurrentOwner()));
            lease.Flush(flushToDisk: true);
            return;
        }

        if (lease.Length is 0 or > 4096)
            throw new InvalidDataException("桌面資料識別檔不完整，請保留原資料並檢查。");
        Manifest? manifest;
        try
        {
            manifest = JsonSerializer.Deserialize<Manifest>(lease);
        }
        catch (JsonException error)
        {
            throw new InvalidDataException("無法讀取桌面資料識別檔，請保留原資料並檢查。", error);
        }
        if (manifest is not { Version: Format } || manifest.WorkspaceId == Guid.Empty)
            throw new InvalidDataException("這份資料的格式與目前版本不相容，未變更資料庫。");
        if (manifest.Owner != CurrentOwner())
            throw new UnauthorizedAccessException("這份本機資料屬於其他系統使用者。");
        Id = manifest.WorkspaceId;
        if (!File.Exists(DatabasePath) || new FileInfo(DatabasePath).Length < 100 ||
            File.GetAttributes(DatabasePath).HasFlag(FileAttributes.ReparsePoint))
            throw new InvalidDataException("找不到完整的桌面資料庫，請檢查原資料，未建立替代資料庫。");
        using var database = File.Open(DatabasePath, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete);
        Span<byte> signature = stackalloc byte[16];
        database.ReadExactly(signature);
        if (!signature.SequenceEqual("SQLite format 3\0"u8))
            throw new InvalidDataException("無法辨認桌面資料庫格式，未變更原資料。");
    }

    public static WorkspaceLease Acquire(string path)
    {
        ArgumentException.ThrowIfNullOrWhiteSpace(path);
        var directory = Path.GetFullPath(path);
        if (OperatingSystem.IsWindows())
            Directory.CreateDirectory(directory);
        else
            Directory.CreateDirectory(directory, UnixFileMode.UserRead | UnixFileMode.UserWrite | UnixFileMode.UserExecute);

        var manifest = Path.Combine(directory, "desktop.json");
        var create = !File.Exists(manifest);
        if (create && Directory.EnumerateFileSystemEntries(directory).Any())
            throw new InvalidDataException("請選擇空資料夾或已建立的桌面資料夾，原有檔案未變更。");
        if (!create && File.GetAttributes(manifest).HasFlag(FileAttributes.ReparsePoint))
            throw new InvalidDataException("桌面資料識別檔不得指向其他位置。");

        FileStream lease;
        try
        {
            lease = File.Open(manifest, create ? FileMode.CreateNew : FileMode.Open, FileAccess.ReadWrite, FileShare.None);
        }
        catch (IOException error)
        {
            throw new IOException("無法鎖定資料夾。若其他桌面程序已開啟此資料，請先關閉該程序。", error);
        }
        try
        {
            return new WorkspaceLease(lease, directory, create);
        }
        catch
        {
            lease.Dispose();
            throw;
        }
    }

    private static string CurrentOwner()
    {
        if (!OperatingSystem.IsWindows()) return Environment.UserName;
        using var identity = WindowsIdentity.GetCurrent();
        return identity.User?.Value ?? throw new UnauthorizedAccessException("找不到目前的系統使用者。");
    }

    public void Dispose() => _lease.Dispose();
}
