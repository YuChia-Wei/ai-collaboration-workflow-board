namespace SourceArchive.Domains;

public sealed class ReplicaFault(string code, int status) : Exception(code)
{
    public string Code { get; } = code;
    public int Status { get; } = status;
}
