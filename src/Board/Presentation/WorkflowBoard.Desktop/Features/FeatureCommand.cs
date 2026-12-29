using System.Text.Json;
using System.Text.Json.Nodes;
using Delivery.Domains;
using SourceObservation.Domains;
using WorkflowCollaboration.Domains;
using WorkRecords.Applications;
using WorkRecords.Domains;

namespace WorkflowBoard.Desktop;

// Persist the exact submitted values, including the expected revision and any selected source versions.
// A replay must not rebuild a command from a newer screen, a new timestamp, or a different product.
internal sealed record FeatureCommand(string Kind, string Description, JsonObject Body)
{
    public Task<RecoveryResult> SubmitAsync(DesktopWorkspace workspace, Guid productId) =>
        workspace.ExecuteExtraAsync(productId, Guid.NewGuid(), Kind, Description, Body);

    public static FeatureCommand Delivery(int revision, DeliveryChange command)
    {
        var (kind, description) = command switch
        {
            SetEnvironment => ("environment", "儲存環境"),
            SetPolicy => ("policy", "儲存交付政策"),
            SetApplicability => ("applicability", "更新部署適用性"),
            DraftHandoff => ("draft", "建立交付草案"),
            RecordHandoff => ("record", "確認交付"),
            RecordAttempt => ("attempt", "登錄部署嘗試"),
            ObserveEnvironment => ("observe", "登錄環境讀回"),
            _ => throw new ArgumentOutOfRangeException(nameof(command))
        };
        return new("delivery." + kind, description, new JsonObject
        {
            ["revision"] = revision, ["data"] = JsonSerializer.SerializeToNode(command, command.GetType())
        });
    }

    public static FeatureCommand Observation(CatalogSnapshot catalog, ObservedPbi entry)
    {
        var rows = catalog.Pbis.Where(p => p.RepositoryId != entry.RepositoryId || p.IssueId != entry.IssueId).Append(entry);
        var snapshot = new CatalogObservation("partial", entry.ObservedAt, rows.ToArray());
        return new("catalog.replace", "儲存外部觀察", new JsonObject
        {
            ["revision"] = catalog.Revision, ["data"] = JsonSerializer.SerializeToNode(snapshot)
        });
    }

    public static FeatureCommand Record(string id, long revision, string command, JsonObject data, string description) =>
        new("records." + command, description, new JsonObject
        {
            ["target"] = id, ["revision"] = revision, ["data"] = data.DeepClone()
        });
}

public sealed partial class DesktopWorkspace
{
    private partial RecoveryResult HandleExtra(PendingChange change, string kind, JsonObject payload, bool submit)
    {
        var product = change.ProductId;
        var operation = change.OperationId;
        const string owner = PendingJournal.Actor;
        // Only the owning service knows the command digest. A receipt lookup gates the
        // idempotent replay: an unknown operation must never run during a read-only check.
        try
        {
            if (kind == "catalog.replace")
            {
                if (!submit && Storage.Catalog.Find(product, operation) is null)
                    return new(change, null, null, null);
                var result = Storage.Catalog.Replace(product, operation, (int)payload["revision"]!,
                    payload["data"]!.Deserialize<CatalogObservation>()!, owner);
                if (result.ProductId != product || result.OperationId != operation)
                    throw new InvalidDataException("operation_target_mismatch");
                return new(change, result.Accepted, result.Revision, result.Error);
            }

            if (kind.StartsWith("delivery.", StringComparison.Ordinal))
            {
                if (!submit && Storage.Delivery.FindReceipt(product, operation) is null)
                    return new(change, null, null, null);
                var result = Storage.Delivery.Execute(new(product, operation, (int)payload["revision"]!, owner,
                    ReadDeliveryCommand(kind, payload["data"]!)));
                if (result.ProductId != product || result.OperationId != operation)
                    throw new InvalidDataException("operation_target_mismatch");
                return new(change, result.Accepted, result.Revision, result.Error);
            }

            if (kind.StartsWith("records.", StringComparison.Ordinal))
            {
                var scope = new RecordScope(product, true, "personal", owner);
                var id = (string)payload["target"]!;
                if (!submit && Storage.Records.Receipt(scope, operation.ToString()) is null)
                    return new(change, null, null, null);
                var result = Storage.Records.Execute(scope, new JsonObject
                {
                    ["service_contract_version"] = "framework-board/1",
                    ["operation_id"] = operation.ToString(),
                    ["workflow_id"] = id,
                    ["expected_revision"] = payload["revision"]!.DeepClone(),
                    ["type"] = kind["records.".Length..],
                    ["payload"] = payload["data"]!.DeepClone()
                }, owner, ["read", "write"]);
                if ((string?)result["principal"] != owner || (string?)result["workflow_id"] != id ||
                    (string?)result["operation_id"] != operation.ToString())
                    throw new InvalidDataException("operation_target_mismatch");
                return new(change, (bool?)result["accepted"], result["revision"]?.Deserialize<long>(), null);
            }

            if (kind.StartsWith("workflow.", StringComparison.Ordinal))
                return WorkflowOperations.Execute(Storage.Collaboration, change, kind, payload, submit);

            throw new InvalidDataException("unsupported_operation");
        }
        catch (WorkRecordFault error) when (submit && error.Status is >= 400 and < 500)
        {
            return new(change, false, null, error.Message);
        }
        catch (CollaborationFault error) when (submit && error.Category is "invalid" or "conflict" or "not_found" or "limit_exceeded")
        {
            return new(change, false, null, error.Code);
        }
        catch (Exception error) when (submit && error is DeliveryConflict or CatalogConflict)
        {
            return new(change, false, null, error.Message);
        }
    }

    private static DeliveryChange ReadDeliveryCommand(string kind, JsonNode data) => kind switch
    {
        "delivery.environment" => data.Deserialize<SetEnvironment>()!,
        "delivery.policy" => data.Deserialize<SetPolicy>()!,
        "delivery.applicability" => data.Deserialize<SetApplicability>()!,
        "delivery.draft" => data.Deserialize<DraftHandoff>()!,
        "delivery.record" => data.Deserialize<RecordHandoff>()!,
        "delivery.attempt" => data.Deserialize<RecordAttempt>()!,
        "delivery.observe" => data.Deserialize<ObserveEnvironment>()!,
        _ => throw new InvalidDataException("unsupported_delivery_command")
    };
}
