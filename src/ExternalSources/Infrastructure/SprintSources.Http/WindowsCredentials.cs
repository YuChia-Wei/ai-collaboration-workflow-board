using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Text;
using SourceObservation.Applications.Sprints;

namespace SprintSources.Http;

internal interface ISprintCredentials
{
    string? Read(string target, string binding);
    void Save(string target, string binding, string token);
    void Remove(string target);
}

// Generic Windows credentials, local computer persistence, current logon user.
// The username holds a digest of the allowed destination and access mode, never a user identity.
internal sealed class WindowsCredentials : ISprintCredentials
{
    private const uint Generic = 1;
    private const uint LocalMachine = 2;
    private const int NotFound = 1168;

    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    private struct Credential
    {
        public uint Flags, Type;
        public string TargetName;
        public nint Comment;
        public System.Runtime.InteropServices.ComTypes.FILETIME LastWritten;
        public uint BlobSize;
        public nint Blob;
        public uint Persist, AttributeCount;
        public nint Attributes, TargetAlias;
        public string UserName;
    }

    [DllImport("advapi32.dll", CharSet = CharSet.Unicode, SetLastError = true, ExactSpelling = true)]
    [DefaultDllImportSearchPaths(DllImportSearchPath.System32)]
    private static extern bool CredWriteW(ref Credential credential, uint flags);

    [DllImport("advapi32.dll", CharSet = CharSet.Unicode, SetLastError = true, ExactSpelling = true)]
    [DefaultDllImportSearchPaths(DllImportSearchPath.System32)]
    private static extern bool CredReadW(string target, uint type, uint flags, out nint result);

    [DllImport("advapi32.dll", CharSet = CharSet.Unicode, SetLastError = true, ExactSpelling = true)]
    [DefaultDllImportSearchPaths(DllImportSearchPath.System32)]
    private static extern bool CredDeleteW(string target, uint type, uint flags);

    [DllImport("advapi32.dll", ExactSpelling = true)]
    [DefaultDllImportSearchPaths(DllImportSearchPath.System32)]
    private static extern void CredFree(nint buffer);

    private static string Id(string scope) => Convert.ToHexStringLower(SHA256.HashData(Encoding.UTF8.GetBytes(scope)));
    private static SprintFault Failure() => new("無法存取 Windows 認證管理員。請確認帳戶原則與登入狀態。");

    public string? Read(string target, string binding)
    {
        if (!OperatingSystem.IsWindows()) return null;
        if (!CredReadW(target, Generic, 0, out var ptr))
        {
            if (Marshal.GetLastPInvokeError() == NotFound) return null;
            throw Failure();
        }
        try
        {
            var value = Marshal.PtrToStructure<Credential>(ptr);
            if (value.UserName != Id(binding) || value.Blob == 0 || value.BlobSize is 0 or > 2048 || value.BlobSize % 2 != 0)
                return null;
            return Marshal.PtrToStringUni(value.Blob, (int)value.BlobSize / 2);
        }
        finally { CredFree(ptr); }
    }

    public void Save(string target, string binding, string token)
    {
        if (!OperatingSystem.IsWindows()) throw Failure();
        var value = new Credential
        {
            Type = Generic, TargetName = target, Persist = LocalMachine, UserName = Id(binding),
            BlobSize = checked((uint)token.Length * 2), Blob = Marshal.StringToCoTaskMemUni(token)
        };
        try { if (!CredWriteW(ref value, 0)) throw Failure(); }
        finally { Marshal.ZeroFreeCoTaskMemUnicode(value.Blob); }
    }

    public void Remove(string target)
    {
        if (OperatingSystem.IsWindows() && !CredDeleteW(target, Generic, 0) && Marshal.GetLastPInvokeError() != NotFound)
            throw Failure();
    }
}
