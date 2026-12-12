using System.Text.Json.Nodes;
using Microsoft.Data.Sqlite;
using WorkRecords.Applications;
using WorkRecords.Domains;
using static WorkRecords.Domains.RecordJson;

namespace WorkflowBoard.Sqlite;

public sealed partial class SqliteWorkRecords
{
    public JsonObject Export(RecordScope scope) => Use(scope,false,t => PortableRecords.Package(scope.Namespace,Payload(t,scope)));

    private static JsonObject Payload(SqliteTransaction tx, RecordScope scope)
    {
        var blobs = new JsonObject();
        using (var cmd = Command(tx,scope,"SELECT hash,content FROM record_blobs WHERE @scope ORDER BY hash"))
        using (var reader = cmd.ExecuteReader())
            while (reader.Read()) blobs[reader.GetString(0)] = Convert.ToBase64String(reader.GetFieldValue<byte[]>(1));
        var grants = new SortedDictionary<string,JsonArray>(StringComparer.Ordinal);
        using (var cmd = Command(tx,scope,"SELECT principal,role FROM record_roles WHERE @scope ORDER BY principal,role"))
        using (var reader = cmd.ExecuteReader())
        {
            while (reader.Read())
            {
                var actor = reader.GetString(0);
                if (!grants.TryGetValue(actor,out var roles)) grants[actor] = roles = new JsonArray();
                roles.Add(reader.GetString(1));
            }
        }
        var results = new JsonArray();
        foreach (var (principal,roles) in grants) results.Add(new JsonObject { ["principal"]=principal, ["roles"]=roles });
        return new JsonObject {
            ["workflows"]=Rows(tx,scope,"SELECT body FROM record_workflows WHERE @scope ORDER BY id"),
            ["events"]=Rows(tx,scope,"SELECT body FROM record_events WHERE @scope ORDER BY seq"),
            ["operations"]=Rows(tx,scope,"""
                SELECT json_object('id',id,'namespace',namespace,'principal',principal,'payload_hash',digest,'result',receipt)
                FROM record_operations WHERE @scope ORDER BY id
                """),
            ["blobs"]=blobs, ["role_mapping"]=results
        };
    }

    public JsonObject Restore(RecordScope scope, JsonObject package,bool explicitWriteBinding)
    {
        Require(!scope.Human && explicitWriteBinding,"explicit_rebinding_required",403);
        var verified = PortableRecords.Preflight(package);
        Require(package.Obj("manifest").Text("namespace") == scope.Namespace,"namespace_mismatch");
        var payload = package.Obj("payload");
        return Use(scope,true,tx =>
        {
            Require(Value(tx,scope,"SELECT 1 FROM record_stores WHERE @scope") is null,"restore_requires_new_store",409);
            Write(tx,scope,"INSERT INTO record_stores VALUES($p,$k,$n)");
            foreach (var w in payload.Arr("workflows").Select(x => x!.AsObject()))
            {
                Require(Value(tx,scope,"SELECT 1 FROM record_workflows WHERE product=$p AND profile=$k AND id=$id",("id",w.Text("id"))) is null,
                    "workflow_exists",409);
                Write(tx,scope,"INSERT INTO record_workflows VALUES($p,$k,$n,$id,$body)",("id",w.Text("id")),("body",w.ToJsonString()));
            }
            foreach (var e in payload.Arr("events").Select(x=> x!.AsObject())) InsertEvent(tx,scope,e);
            foreach (var o in payload.Arr("operations").Select(x=> x!.AsObject()))
                InsertReceipt(tx,scope,o.Text("id"),o.Text("principal"),o.Text("payload_hash"),o.Text("result"));
            foreach (var grant in payload.Arr("role_mapping").Select(x => x!.AsObject()))
                foreach (var role in grant.Strings("roles")) InsertRole(tx,scope,grant.Text("principal"),role);
            foreach (var (hash,bytes) in payload.Obj("blobs")) InsertBlob(tx,scope,hash,Convert.FromBase64String((string)bytes!));
            var copy = Payload(tx,scope);
            PortableRecords.Preflight(PortableRecords.Package(scope.Namespace,copy));
            // Lists without ordering semantics may arrive in a different order in a valid package.
            foreach (var (table,key) in new[]{("workflows","id"),("operations","id"),("role_mapping","principal")})
            {
                var expected = payload.Arr(table).ToDictionary(n=>(string)n![key]!);
                foreach (var row in copy.Arr(table))
                {
                    var ownKey = (string)row![key]!;
                    Require(expected.Remove(ownKey,out var original),"restore_verification_failed");
                    if (table == "role_mapping")
                    {
                        Require(row.AsObject().Strings("roles").ToHashSet().SetEquals(original!.AsObject().Strings("roles")),
                            "restore_verification_failed");
                    }
                    else Require(JsonNode.DeepEquals(original,row),"restore_verification_failed");
                }
                Require(expected.Count == 0,"restore_verification_failed");
            }
            Require(JsonNode.DeepEquals(copy["events"],payload["events"]) && JsonNode.DeepEquals(copy["blobs"],payload["blobs"]),
                "restore_verification_failed");
            return verified;
        });
    }
}
