using System.Text.Json;
using Delivery.Applications;
using Delivery.Domains;

namespace WorkflowBoard.WebApi;

internal static partial class ProductTools
{
    private sealed record Milestones(Guid ProjectId, string? Recipient = null, string? Environment = null);
    private sealed record ItemStatus(Guid ProjectId, Guid ItemId, string? Recipient = null, string? Environment = null);
    private sealed record Evidence<T>(Guid ProjectId, Guid OperationId, int ExpectedRevision, T Payload) where T : DeliveryChange;

    private static IEnumerable<Entry> DeliveryTools()
    {
        var wire = DeliveryEndpoints.Wire;
        static IDelivery Service(HttpContext ctx) => ctx.RequestServices.GetRequiredService<IDelivery>();
        yield return Define("delivery_read", "Read delivery revision, environments, policy, handoffs, attempts and observations.",
            true, Schema<Product>(wire), (ctx, json) =>
                JsonSerializer.SerializeToNode(Service(ctx).Get(Parse<Product>(json, wire).ProjectId), wire));
        yield return Define("delivery_milestones", "Compare delivered and deployed items for a recipient and environment.",
            true, Schema<Milestones>(wire), (ctx, json) =>
            {
                var query = Parse<Milestones>(json, wire);
                return JsonSerializer.SerializeToNode(DeliveryProjection.Milestones(Service(ctx).Get(query.ProjectId),
                    query.Recipient, query.Environment), wire);
            });
        yield return Define("delivery_item", "Trace handoffs, attempts and observed versions for one item.",
            true, Schema<ItemStatus>(wire), (ctx, json) =>
            {
                var query = Parse<ItemStatus>(json, wire);
                return JsonSerializer.SerializeToNode(Service(ctx).GetItem(query.ProjectId, query.ItemId,
                    query.Recipient, query.Environment), wire);
            });
        yield return Define("delivery_operation_get", "Look up a delivery receipt before retrying an uncertain write.",
            true, Schema<Operation>(wire), (ctx, json) =>
            {
                var op = Parse<Operation>(json, wire);
                return JsonSerializer.SerializeToNode(Service(ctx).FindReceipt(op.ProjectId, op.OperationId), wire);
            });
        yield return Write<SetEnvironment>("environment", "Register, update or retire an environment.");
        yield return Write<SetPolicy>("policy", "Select the primary environment and expected recipient and evidence.");
        yield return Write<SetApplicability>("applicability", "Declare whether an item is deployable.");
        yield return Write<DraftHandoff>("draft", "Draft a handoff with item scope, recipient and artifact.");
        yield return Write<RecordHandoff>("record", "Confirm a drafted handoff with evidence and UTC time.");
        yield return Write<RecordAttempt>("attempt", "Record evidence of a deployment attempt. Never runs a deployment.");
        yield return Write<ObserveEnvironment>("observe", "Record an independently observed environment version with evidence.");

        Entry Write<T>(string name, string description) where T : DeliveryChange =>
            Define("delivery_" + name, description + " Use the revision from board_delivery_read.",
                false, Schema<Evidence<T>>(wire), (ctx, json) =>
                {
                    var request = Parse<Evidence<T>>(json, wire);
                    if (request.Payload is null) throw new JsonException();
                    var receipt = Service(ctx).Execute(new DeliveryOperation(request.ProjectId, request.OperationId,
                        request.ExpectedRevision, ctx.User.Identity!.Name!, request.Payload));
                    return JsonSerializer.SerializeToNode(receipt, wire);
                });
    }
}
