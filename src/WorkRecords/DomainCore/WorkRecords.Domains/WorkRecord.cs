using System.Text.Json.Nodes;
using ArchPrecept.Contracts.Domain;
using static WorkRecords.Domains.RecordJson;

namespace WorkRecords.Domains;

public sealed class WorkRecord : IAggregateRoot<string>
{
    private readonly JsonObject _body;
    public string Id => _body.Text("id");
    public int Version => _body.Int("revision");
    public JsonObject Snapshot() => _body.Copy();
    private WorkRecord(JsonObject body) => _body = body;

    public static WorkRecord Apply(bool human, JsonObject? previous, JsonObject command, string principal,
        string at, bool documentAuthored, IDictionary<string, byte[]> attachments)
    {
        var type = command.Text("type");
        var expected = command.Int("expected_revision");
        var workflowId = command.Text("workflow_id");
        command.Text("operation_id");
        command.Obj("payload");
        if (!human)
            Require(type is "create_workflow" or "update_workflow" or "add_step" or "update_step" or
                "document" or "log" or "handoff" or "evidence" or "approve", "unsupported_command", 403);
        if (type == "create_workflow")
            Require(previous is null, human ? "workflow_exists" : "already_exists", 409);
        else
            Require(previous is not null, "workflow_not_found", 404);
        Require(expected == (previous?.Int("revision") ?? 0), "revision_conflict", 409);
        if (human)
        {
            Require(command.Text("service_contract_version") == "framework-board/1", "invalid_profile");
            Require(System.Text.RegularExpressions.Regex.IsMatch(workflowId, @"\A[A-Za-z0-9][A-Za-z0-9._-]{0,159}\z")
                && workflowId is not ("constructor" or "prototype" or "__proto__"), "invalid_workflow_id");
            Require(command.Text("operation_id").Length <= 160, "invalid_operation_id");
        }
        else
        {
            command.Text("namespace");
            if (command.ContainsKey("client")) command.Text("client");
            if (command.ContainsKey("session")) command.Text("session");
        }
        try
        {
            var body = human ? HumanWorkflow.Apply(previous, command, principal, at) :
                LocalWorkflow.Apply(previous, command, principal, at, documentAuthored, attachments);
            return new WorkRecord(body);
        }
        catch (Exception e) when (e is InvalidOperationException or ArgumentException or FormatException or OverflowException or InvalidCastException)
        {
            throw new WorkRecordFault(422, "invalid_fields");
        }
    }
}
