using System.Net;
using WorkflowBoard.GatewayAccess;
using Yarp.ReverseProxy.Configuration;
using Yarp.ReverseProxy.Transforms;

var builder = WebApplication.CreateBuilder(args);
var containerNetwork = builder.Configuration.GetValue<bool>("Board:ContainerNetwork");
builder.Configuration["AllowedHosts"] = "localhost;127.0.0.1;[::1]";
var key = GatewayCredential.Read(builder.Configuration["Board:GatewayKey"]);
var routes = new[]
{
    new RouteConfig { RouteId = "board-mcp", ClusterId = "board", Match = new RouteMatch { Path = "/mcp" } },
    new RouteConfig { RouteId = "board-api", ClusterId = "board", Match = new RouteMatch { Path = "/api/{**path}" } },
    new RouteConfig { RouteId = "web", ClusterId = "web", Match = new RouteMatch { Path = "/{**path}" } }
};
var clusters = new[]
{
    Destination("board", builder.Configuration["Board:BackendAddress"], containerNetwork),
    Destination("web", builder.Configuration["Board:FrontendAddress"], containerNetwork)
};
builder.Services.AddReverseProxy()
    .LoadFromMemory(routes, clusters)
    .AddTransforms(transforms => transforms.AddRequestTransform(context =>
    {
        var headers = context.ProxyRequest.Headers;
        headers.Remove(GatewayCredential.Header);
        if (transforms.Route.ClusterId == "board")
            headers.Add(GatewayCredential.Header, key);
        headers.Remove("Cookie");
        if (transforms.Route.ClusterId != "board")
            headers.Remove("Authorization");
        return ValueTask.CompletedTask;
    }));
var app = builder.Build();
app.Use(async (context, next) =>
{
    // In Compose the host loopback restriction is enforced by the published port.
    if (!containerNetwork && (context.Connection.RemoteIpAddress is not { } remote || !IPAddress.IsLoopback(remote)))
    {
        context.Response.StatusCode = StatusCodes.Status403Forbidden;
        return;
    }
    if ((context.Request.Path.StartsWithSegments("/api") || context.Request.Path.StartsWithSegments("/mcp"))
        && context.Request.Headers.TryGetValue("Origin", out var origin)
        && (!Uri.TryCreate(origin.ToString(), UriKind.Absolute, out var source)
            || !string.Equals(source.GetLeftPart(UriPartial.Authority), $"{context.Request.Scheme}://{context.Request.Host}",
                StringComparison.OrdinalIgnoreCase)))
    {
        context.Response.StatusCode = StatusCodes.Status403Forbidden;
        return;
    }
    await next(context);
});
app.MapReverseProxy();
app.Run();

static ClusterConfig Destination(string service, string? address, bool containerNetwork)
{
    var host = containerNetwork ? service : "127.0.0.1";
    if (!Uri.TryCreate(address, UriKind.Absolute, out var origin) || origin.Scheme != Uri.UriSchemeHttp
        || origin.Host != host || origin.AbsolutePath != "/" || origin.UserInfo.Length != 0
        || origin.Query.Length != 0 || origin.Fragment.Length != 0)
        throw new InvalidOperationException($"The {service} destination must be an HTTP origin on {host}.");

    return new ClusterConfig
    {
        ClusterId = service,
        Destinations = new Dictionary<string, DestinationConfig> { [service] = new() { Address = origin.AbsoluteUri } }
    };
}
