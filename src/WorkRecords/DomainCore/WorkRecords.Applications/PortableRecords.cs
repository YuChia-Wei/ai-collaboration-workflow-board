using System.Text.Json.Nodes;
using WorkRecords.Domains;
using static WorkRecords.Domains.RecordJson;

namespace WorkRecords.Applications;

public static class PortableRecords
{
    private static readonly string[] Tables = ["workflows","events","operations","blobs","role_mapping"];
    private static readonly string[] Roles = ["read","write","approve","export"];

    public static JsonObject Package(string ns, JsonObject payload)
    {
        var events = payload.Arr("events");
        var cutoff = events.Count == 0 ? 0L : (long)events[^1]!["seq"]!;
        return new JsonObject
        {
            ["manifest"] = new JsonObject
            {
                ["format"] = "workflow-portable", ["version"] = 1, ["schema_version"] = 1, ["namespace"] = ns,
                ["cutoff_seq"] = cutoff, ["exported_at"] = DateTime.UtcNow.ToString("O"),
                ["payload_sha256"] = Hash(payload), ["counts"] = Counts(payload),
                ["secrets_included"] = false, ["identity_rebinding_required"] = true, ["external_effects_enabled"] = false
            },
            ["payload"] = payload
        };
    }

    private static JsonObject Counts(JsonObject payload)
    {
        var counts = new JsonObject();
        foreach (var table in Tables)
            counts[table] = table == "blobs" ? payload.Obj(table).Count : payload.Arr(table).Count;
        return counts;
    }

    public static JsonObject Receipt(string op, string workflow, string principal, string digest, long seq, int revision) =>
        new() { ["accepted"] = true, ["operation_id"] = op, ["workflow_id"] = workflow, ["revision"] = revision,
            ["event_seq"] = seq, ["payload_hash"] = digest, ["principal"] = principal };

    public static JsonObject Preflight(JsonObject package)
    {
        try { return Verify(package); }
        catch (WorkRecordFault e) when (e.Status != 422) { throw new WorkRecordFault(422, e.Message); }
        catch (Exception e) when (e is ArgumentException or InvalidCastException or InvalidOperationException or
            KeyNotFoundException or FormatException or OverflowException or System.Text.Json.JsonException or NullReferenceException)
        {
            throw new WorkRecordFault(422, "invalid_package_structure");
        }
    }

    private static JsonObject Verify(JsonObject package)
    {
        package.Fields("manifest","payload");
        var m = package.Obj("manifest");
        var p = package.Obj("payload");
        m.Fields("format","version","schema_version","namespace","cutoff_seq","exported_at","counts","payload_sha256",
            "secrets_included","identity_rebinding_required","external_effects_enabled");
        p.Fields(Tables);
        Require(m.Text("format") == "workflow-portable" && m.Int("version") == 1 && m.Int("schema_version") == 1, "unsupported_schema");
        Require((bool?)m["identity_rebinding_required"] == true && (bool?)m["external_effects_enabled"] == false &&
            (bool?)m["secrets_included"] == false, "unsafe_manifest");
        Require(Hash(p) == m.Text("payload_sha256"), "package_hash_mismatch");
        Require(JsonNode.DeepEquals(Counts(p), m["counts"]), "count_mismatch");
        var ns = m.Text("namespace");
        var grants = new Dictionary<string, string[]>();
        foreach (var role in p.Arr("role_mapping").Select(r => r!.AsObject()))
        {
            role.Fields("principal","roles");
            var roles = role.Strings("roles", true);
            Require(roles.All(r => Roles.Contains(r)) && grants.TryAdd(role.Text("principal"), roles), "invalid_role_mapping");
        }

        var operations = p.Arr("operations").Select(o => o!.AsObject()).ToDictionary(o => o.Text("id"));
        var history = new Dictionary<string, JsonObject>();
        var authors = new HashSet<(string Workflow, string Principal)>();
        var blobs = new Dictionary<string, byte[]>();
        long last = 0;
        foreach (var item in p.Arr("events"))
        {
            var e = item!.AsObject();
            var c = e.Obj("command");
            var wid = e.Text("workflow_id");
            var oid = e.Text("operation_id");
            var principal = e.Text("principal");
            var seq = (long)e["seq"]!;
            var type = c.Text("type");
            Require(seq > last, "event_order");
            last = seq;
            Require(ns == e.Text("namespace") && ns == c.Text("namespace") && wid == c.Text("workflow_id") && oid == c.Text("operation_id"),
                "invalid_command_relationship");
            Require(e.Text("client") == (c.OptionalText("client") ?? "unknown") && e.Text("session") == (c.OptionalText("session") ?? "unknown"),
                "invalid_event_client_metadata");
            history.TryGetValue(wid, out var previous);
            var before = previous?.Int("revision") ?? 0;
            Require(e.Int("before_revision") == before && e.Int("after_revision") == before + 1 && c.Int("expected_revision") == before, "event_revision_gap");
            Require(grants.TryGetValue(principal, out var roles) && roles.Contains(type == "approve" ? "approve" : "write"), "missing_historical_role");
            var hash = Hash(c);
            Require(operations.Remove(oid, out var operation), "invalid_operation_relationship");
            Require(operation!.Text("namespace") == ns && operation.Text("payload_hash") == hash && operation.Text("principal") == principal,
                "invalid_operation_relationship");
            var expected = Receipt(oid, wid, principal, hash, seq, before+1);
            Require(JsonNode.DeepEquals(expected, JsonNode.Parse(operation.Text("result"))), "invalid_operation_result");
            history[wid] = WorkRecord.Apply(false, previous, c, principal, e.Text("at"), authors.Contains((wid,principal)), blobs).Snapshot();
            if (type == "document") authors.Add((wid,principal));
        }
        Require(operations.Count == 0 && last == (long?)m["cutoff_seq"], "operation_event_count_mismatch");
        foreach (var workflow in p.Arr("workflows").Select(w => w!.AsObject()))
        {
            Require(history.Remove(workflow.Text("id"), out var replay), "history_snapshot_mismatch");
            Require(workflow.Text("namespace") == ns && workflow.Int("revision")==replay.Int("revision"),"invalid_workflow_revision");
            Require(JsonNode.DeepEquals(Semantics(workflow),Semantics(replay)), "history_snapshot_mismatch");
        }
        Require(history.Count == 0, "history_snapshot_mismatch");
        foreach (var (hash, value) in p.Obj("blobs"))
        {
            var bytes = Convert.FromBase64String((string)value!);
            Require(Hash(bytes) == hash && Convert.ToBase64String(bytes) == (string)value!, "blob_hash_mismatch");
            Require(blobs.Remove(hash, out var expected) && bytes.AsSpan().SequenceEqual(expected), "history_blob_mismatch");
        }
        Require(blobs.Count == 0, "history_blob_mismatch");
        return new JsonObject { ["valid"] = true, ["counts"] = m["counts"]!.DeepClone(), ["payload_sha256"] = m.Text("payload_sha256"),
            ["identity_rebinding_required"] = true, ["external_effects_enabled"] = false };
    }

    private static JsonObject Semantics(JsonObject source)
    {
        var w = source.Copy();
        foreach (var table in new[] {"logs","handoffs","approvals"})
            if (w[table] is JsonArray entries)
                foreach (var x in entries) x!.AsObject().Remove("at");
        foreach (var node in w.Obj("documents").Select(x => x.Value!.AsObject()))
        {
            node.Remove("deleted_at");
            foreach (var revision in node.Arr("revisions")) revision!.AsObject().Remove("created_at");
        }
        foreach (var entry in w.Obj("evidence")) entry.Value!.AsObject().Remove("observed_at");
        return w;
    }
}
