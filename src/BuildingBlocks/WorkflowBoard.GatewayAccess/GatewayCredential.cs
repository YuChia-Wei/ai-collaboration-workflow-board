namespace WorkflowBoard.GatewayAccess;

public static class GatewayCredential
{
    public const string Header = "X-Board-Gateway-Key";

    public static string Read(string? key)
    {
        if (key is null || key.Length != 64 || !key.All(Uri.IsHexDigit))
            throw new InvalidOperationException("Board:GatewayKey requires a 32-byte hex key shared between the gateway and Board.");
        return key;
    }
}
