using System.Globalization;
using System.Net.Http.Headers;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json.Nodes;
using WorkflowCollaboration.Applications;
using WorkflowCollaboration.Domains;

namespace WorkflowBoard.WebApi;

internal static class CollaborationIdentity
{
    private static readonly object AccessKey = typeof(CollaborationAccess);
    private static readonly HashSet<string> Capabilities = ["read","plan","execute","manage","decide","change_scope"];

    // This resolver is invoked after the API accepts the credential of this deployment's gateway.
    internal static CollaborationAccess Resolve(HttpContext context, IConfiguration config)
    {
        if (context.Items.TryGetValue(AccessKey, out var resolved)) return (CollaborationAccess)resolved!;
        var canWrite = (config["Board:Access"] ?? "Planner") == "Planner";
        CollaborationAccess access;
        if (!context.Request.Headers.TryGetValue("Authorization", out var header))
        {
            access = CollaborationAccess.Local("local-owner",canWrite);
        }
        else
        {
            if (header.Count != 1 || !AuthenticationHeaderValue.TryParse(header[0], out var authorization) ||
                !string.Equals(authorization.Scheme, "Bearer", StringComparison.OrdinalIgnoreCase) ||
                string.IsNullOrWhiteSpace(authorization.Parameter) || authorization.Parameter.Any(char.IsWhiteSpace))
                throw InvalidCredential();
            var submitted = SHA256.HashData(Encoding.UTF8.GetBytes(authorization.Parameter));
            var matches = config.GetSection("Board:Collaboration:Bindings").GetChildren().Where(binding =>
            {
                var hex = binding["TokenSha256"];
                return hex?.Length == 64 && hex.All(char.IsAsciiHexDigit) &&
                    CryptographicOperations.FixedTimeEquals(submitted, Convert.FromHexString(hex));
            }).Take(2).ToArray();
            if (matches.Length != 1) throw InvalidCredential();
            var binding = matches[0];
            var enabled = binding["Enabled"];
            if (enabled is not null && (!bool.TryParse(enabled,out var active) || !active)) throw InvalidCredential();
            if (binding["ExpiresAt"] is { } expires && (!DateTimeOffset.TryParse(expires,CultureInfo.InvariantCulture,
                DateTimeStyles.AssumeUniversal | DateTimeStyles.AdjustToUniversal, out var end) || end <= DateTimeOffset.UtcNow))
                throw InvalidCredential();
            var subject = binding["SubjectId"];
            var grant = binding["BindingId"];
            var kind = binding["Kind"];
            var rights = binding.GetSection("Capabilities").GetChildren().Select(c => c.Value ?? "").ToHashSet(StringComparer.Ordinal);
            if (!WorkflowLinks.Identifier(subject) || !WorkflowLinks.Identifier(grant) || kind is not ("agent" or "human") ||
                !rights.IsSubsetOf(Capabilities) || !rights.Contains("read"))
                throw new CollaborationFault("forbidden","forbidden");
            if (!canWrite) rights.IntersectWith(["read"]);
            access = new CollaborationAccess("local-owner",new JsonObject { ["subject_id"] = subject, ["kind"] = kind, ["binding_id"] = grant },rights);
        }
        context.Items[AccessKey] = access;
        return access;
    }

    private static CollaborationFault InvalidCredential() => new("signin_required","unauthenticated");
}
