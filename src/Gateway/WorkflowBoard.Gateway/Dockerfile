FROM mcr.microsoft.com/dotnet/sdk:10.0 AS build
WORKDIR /src
COPY Directory.Build.props Directory.Packages.props NuGet.Config archprecept.repository.xml ./
COPY BuildingBlocks/WorkflowBoard.GatewayAccess/ BuildingBlocks/WorkflowBoard.GatewayAccess/
COPY Gateway/WorkflowBoard.Gateway/ Gateway/WorkflowBoard.Gateway/
RUN dotnet publish Gateway/WorkflowBoard.Gateway/WorkflowBoard.Gateway.csproj -c Release -o /out

FROM mcr.microsoft.com/dotnet/aspnet:10.0
WORKDIR /app
COPY --from=build /out/ ./
USER $APP_UID
ENTRYPOINT ["dotnet", "WorkflowBoard.Gateway.dll"]
