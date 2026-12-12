FROM mcr.microsoft.com/dotnet/sdk:10.0 AS build
WORKDIR /src
COPY Directory.Build.props Directory.Packages.props NuGet.Config archprecept.repository.xml ./
COPY BuildingBlocks/WorkflowBoard.GatewayAccess/ BuildingBlocks/WorkflowBoard.GatewayAccess/
COPY ProductRegistry/ ProductRegistry/
COPY ProductBacklog/ ProductBacklog/
COPY Delivery/ Delivery/
COPY WorkRecords/ WorkRecords/
COPY WorkflowCollaboration/ WorkflowCollaboration/
COPY SourceCatalog/ SourceCatalog/
COPY SourceReplica/ SourceReplica/
COPY BC-Contracts/ BC-Contracts/
COPY Board/ Board/
RUN dotnet publish Board/Presentation/WorkflowBoard.WebApi/WorkflowBoard.WebApi.csproj -c Release -o /out

FROM mcr.microsoft.com/dotnet/aspnet:10.0
WORKDIR /app
COPY --from=build /out/ ./
RUN mkdir -p /app/App_Data && chown app:app /app/App_Data
USER $APP_UID
ENTRYPOINT ["dotnet", "WorkflowBoard.WebApi.dll"]
