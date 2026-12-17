using System.Text.Json.Nodes;
using SourceObservation.Applications;
using WorkflowCollaboration.Applications;

namespace WorkflowBoard.WebApi;

internal static class ProductOverviewEndpoints
{
    internal static void MapProductOverview(this RouteGroupBuilder products)
    {
        products.MapGet("/{id:guid}/overview", (Guid id, HttpContext context, ICollaborationStore collaboration,
            IProductCatalog catalog, IConfiguration configuration) =>
        {
            var observed = catalog.Read(id);
            var workflows = collaboration.Overview(id)["items"]!.AsArray();
            var active = workflows.OfType<JsonObject>()
                .Where(w => (string?)w["status"] == "active")
                .Select(w => new
                {
                    workflow_ref = w["workflow_ref"], title = w["title"], source = w["source"],
                    status = w["status"], updated_at = w["updated_at"], pbi_count = w["pbis"]!.AsArray().Count,
                    blocked_tasks = w["blocked_tasks"], pending_decisions = w["pending_decisions"]
                }).ToArray();
            return Results.Ok(new {
                product_id = id, workflow_count = workflows.Count, active_workflows = active,
                catalog = new { observed.Revision, observed.Coverage, observed_at = observed.ObservedAt },
                can_plan = CollaborationIdentity.Resolve(context, configuration).Capabilities.Contains("plan")
            });
        });
    }
}
