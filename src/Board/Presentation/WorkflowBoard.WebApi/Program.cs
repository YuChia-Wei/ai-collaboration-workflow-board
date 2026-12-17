using System.Net;
using System.Security.Cryptography;
using System.Security.Claims;
using System.Text;
using WorkflowBoard.GatewayAccess;
using ProductBacklog.Applications;
using ProductBacklog.Domains;
using Delivery.Applications;
using SourceObservation.Applications;
using SourceObservation.Domains;
using WorkRecords.Applications;
using WorkflowCollaboration.Applications;
using ProductRegistry.Applications;
using ProductRegistry.Domains;
using WorkflowBoard.Sqlite;
using WorkflowBoard.WebApi;

var builder = WebApplication.CreateBuilder(args);
builder.Services.ConfigureHttpJsonOptions(options => options.SerializerOptions.Converters.Add(new SprintIdJsonConverter()));
var containerNetwork = builder.Configuration.GetValue<bool>("Board:ContainerNetwork");
builder.Configuration["AllowedHosts"] = containerNetwork ? "board" : "localhost;127.0.0.1;[::1]";
var gatewayKey = Encoding.ASCII.GetBytes(GatewayCredential.Read(builder.Configuration["Board:GatewayKey"]));
var database = builder.Configuration["Board:Database"] ??
    Path.Combine(builder.Environment.ContentRootPath, "App_Data", "workflow-board.sqlite");
var canPlan = (builder.Configuration["Board:Access"] ?? "Planner") switch
{
    "Planner" => true,
    "ReadOnly" => false,
    _ => throw new InvalidOperationException("Board:Access must be Planner or ReadOnly.")
};
var store = new BoardDatabase(database);
SqliteProductRegistry.Initialize(store);
SqliteProductBacklog.Initialize(store);
SqliteProductCatalog.Initialize(store);
SqliteDelivery.Initialize(store);
SqliteCollaboration.Initialize(store);
SqliteWorkRecords.Initialize(store);
SqliteSourceReplica.Initialize(store);
builder.Services.AddSingleton(store);
builder.Services.AddSingleton<IProductRegistry, SqliteProductRegistry>();
builder.Services.AddSingleton<IProductBacklog, SqliteProductBacklog>();
builder.Services.AddSingleton<ProductRegistryService>();
builder.Services.AddSingleton<ProductBacklogService>();
builder.Services.AddSingleton<IProductCatalog, SqliteProductCatalog>();
builder.Services.AddSingleton(new SourceArchive.Files.FixedSourceCatalog(builder.Configuration["Board:SourceCatalog"]));
builder.Services.AddSingleton<IDelivery, SqliteDelivery>();
builder.Services.AddSingleton<ICollaborationStore, SqliteCollaboration>();
builder.Services.AddSingleton<IWorkRecords, SqliteWorkRecords>();
builder.Services.AddSingleton<SourceArchive.Applications.ISourceReplica, SqliteSourceReplica>();
builder.Services.AddSingleton<SourceArchive.Applications.ReplicaService>();
builder.Services.AddBoardMcp();
var app = builder.Build();

app.Use(async (context, next) =>
{
    if ((!containerNetwork && (context.Connection.RemoteIpAddress is not { } remote || !IPAddress.IsLoopback(remote)))
        || !context.Request.Headers.TryGetValue(GatewayCredential.Header, out var supplied)
        || supplied.Count != 1 || supplied[0] is not { Length: 64 } key
        || !CryptographicOperations.FixedTimeEquals(gatewayKey, Encoding.ASCII.GetBytes(key)))
    {
        context.Response.StatusCode = StatusCodes.Status403Forbidden;
        return;
    }
    context.Request.Headers.Remove(GatewayCredential.Header);
    // Record profiles have their own product- and namespace-bound credentials.
    var recordProfile = context.Request.RouteValues.ContainsKey("profile");
    CollaborationAccess access;
    try
    {
        access = recordProfile ? CollaborationAccess.Local("local-owner", canPlan)
            : CollaborationIdentity.Resolve(context, app.Configuration);
    }
    catch (WorkflowCollaboration.Domains.CollaborationFault fault)
    {
        context.Response.StatusCode = fault.Category == "unauthenticated" ? 401 : 403;
        await context.Response.WriteAsJsonAsync(new {error=fault.Code, category=fault.Category, details=fault.Details});
        return;
    }
    context.User = new ClaimsPrincipal(new ClaimsIdentity([new Claim(ClaimTypes.Name, (string)access.Actor["subject_id"]!)], "Board"));
    // MCP uses POST for discovery, reads and writes. Authorize the selected tool with this request's binding.
    if (context.GetEndpoint()?.Metadata.GetMetadata<BoardMcp.Endpoint>() is not null)
    {
        await BoardMcp.Dispatch(context, next);
        return;
    }
    var readQuery = HttpMethods.IsPost(context.Request.Method) &&
        (context.Request.Path == "/api/local/collaboration/queries" || context.Request.Path == "/api/local/source-replica/queries"
            || recordProfile && context.Request.Path.Value!.EndsWith("/preflight",StringComparison.OrdinalIgnoreCase));
    var readOnlyRequest = HttpMethods.IsGet(context.Request.Method) || HttpMethods.IsHead(context.Request.Method) || readQuery;
    var collaborationCommand = context.Request.Path == "/api/local/collaboration/commands";
    if (!access.Capabilities.Contains("read") || (!readOnlyRequest &&
        (!canPlan || (!collaborationCommand && !access.Capabilities.Contains("plan")))))
    {
        context.Response.StatusCode = StatusCodes.Status403Forbidden;
        await context.Response.WriteAsJsonAsync(new { error = "plan_required", category = "forbidden", details = new { } });
        return;
    }
    try
    {
        await next(context);
    }
    catch (Exception e) when (e is ArgumentException or ProductIdentityConflict or BacklogConflict or CatalogConflict or KeyNotFoundException)
    {
        context.Response.StatusCode = e switch
        {
            ProductIdentityConflict or BacklogConflict or CatalogConflict => 409,
            KeyNotFoundException => 404,
            _ => 400
        };
        await context.Response.WriteAsJsonAsync(new { error = e.Message });
    }
});
app.MapGet("/api/local/access", (HttpContext context) => {
    var access = CollaborationIdentity.Resolve(context, app.Configuration);
    return new {
        canPlan = access.Capabilities.Contains("plan"),
        actor = context.User.Identity!.Name,
        owner = access.Owner,
        actorRef = access.Actor
    };
});
var products = app.MapGroup("/api/local/products");
products.MapProductRegistry();
products.MapProductBacklog();
products.MapDelivery();
products.MapProductCatalog();
products.MapProductOverview();
products.MapWorkRecords();
app.MapCollaboration();
app.MapFixedSourceCatalog();
app.MapSourceReplica(canPlan);
app.MapMcp("/mcp").WithMetadata(new BoardMcp.Endpoint());
products.MapGet("/{id:guid}/planning", (Guid id, HttpContext context, ProductRegistryService registry, IProductCatalog catalog,
    ProductBacklogService backlog, ICollaborationStore collaboration, IDelivery delivery) =>
    Results.Ok(new
    {
        product = registry.Get(id),
        catalog = System.Text.Json.JsonSerializer.SerializeToNode(catalog.Read(id), SqliteProductCatalog.Wire),
        backlog = backlog.GetBacklog(id),
        workflows = collaboration.Overview(id)["items"],
        delivery = System.Text.Json.JsonSerializer.SerializeToNode(delivery.Get(id), DeliveryEndpoints.Wire),
        can_plan = CollaborationIdentity.Resolve(context,app.Configuration).Capabilities.Contains("plan")
    }));
app.Run();
