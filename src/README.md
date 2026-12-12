# 本機開發與執行

在儲存庫的 `src/` 執行以下命令。需要 .NET 10 SDK 或可建置 net10.0 的較新 SDK、ASP.NET Core 10 runtime、Node.js 22.13 以上，以及 npm。

```powershell
npm ci
npm --prefix Frontend/Web ci
npm run build
npm test
npm start
```

開啟 <http://127.0.0.1:5180>。本機啟動器管理三個程序，Ctrl+C 可一起停止。YARP 將 `/api/` 轉送到 Board API，頁面與靜態資源轉送到獨立的 React 前端。每次啟動會產生服務間金鑰。

## 專案與契約

| 路徑 | 內容 |
| --- | --- |
| [Board.slnx](Board.slnx) | Gateway、Web API、各領域、工作紀錄客戶端及 .NET 測試專案 |
| [Frontend/Web](Frontend/Web) | React 產品總覽、Scrum Board、Workflow Board、交付、工作紀錄與來源閱讀 |
| [ProductRegistry](ProductPlanning/DomainCore/ProductPlanning.Domains/ProductRegistry) | 產品身分、目錄、建立與改名 |
| [ProductBacklog](ProductPlanning/DomainCore/ProductPlanning.Domains/ProductBacklog) | 待辦階層與排序、Bug、Sprint、狀態轉換與歷史 |
| [WorkflowCollaboration](WorkflowCollaboration) | 協作計畫、執行任務、版本文件、審閱、交接與 PBI 關聯 |
| [Delivery](Delivery) | 政策、交付對象與產物、嘗試與環境觀察 |
| [WorkRecords](WorkRecords/README.md) | 人工紀錄、本機可攜工作、匯出與完整性檢查 |
| [SourceCatalog](Sources/DomainCore/Sources.Domains/SourceCatalog) · [SourceReplica](Sources/DomainCore/Sources.Domains/SourceReplica) | 帶版本的 PBI 觀察、固定來源目錄、原始位元組與任務卡投影 |
| [Clients](Clients) | CLI、Windows 憑證 profile 及協作與來源副本的 stdio MCP |
| [Board/Infrastructure](Board/Infrastructure) | SQLite 持久化、修訂、操作回條與交易 |
| [Board/Presentation](Board/Presentation) | Board Web API 的 HTTP 入口與組裝 |
| [Gateway](Gateway) · [BuildingBlocks](BuildingBlocks) | YARP 入口、服務轉送及內部憑證 |
| [Board HTTP 契約](BC-Contracts/Board/README.md) | 路由、命令、查詢與拒絕結果 |
| [架構圖](../.dev/design/board-architecture.md) · [離線 HTML](../.dev/design/board-architecture.html) | 執行路徑與程式依賴 |

## 存取與資料

每個部署提供一個本機單人資料空間。預設 `Board__Access=Planner` 可讀寫；設為 `ReadOnly` 後重啟即可唯讀瀏覽。API 依伺服器設定執行權限檢查。瀏覽器以 `GET /api/local/access` 讀取可用操作。使用者切換產品時，每個產品各自維護登錄修訂、待辦修訂與操作回條。

本機 SQLite 預設位置為 `Board/Presentation/WorkflowBoard.WebApi/App_Data/workflow-board.sqlite`。`Board__Database` 可指定資料檔絕對路徑。容器設定與持久化空間見[Compose 使用方式](../container-compose/README.md)。

在本機啟動 Board 後，另開終端機，在 `src/` 列出產品。將輸出的產品 ID 與畫面上的 workflow ID 帶入下一個命令。

```powershell
node Clients/WorkflowBoard.Cli/main.mjs projects --json
node Clients/WorkflowBoard.Cli/main.mjs context --project <product-id> --workflow <workflow-id> --all --json
```

MCP 主機可用 `node` 執行 `Clients/WorkflowBoard.Mcp/main.mjs`，工作目錄設為 `src/`，以 `BOARD_PROJECT_ID` 選產品、`BOARD_ENDPOINT` 指定 YARP 網址。CLI 及 MCP 接受程序環境的 `WORKFLOW_BOARD_TOKEN`。伺服器依 token 綁定的操作者與能力決定可用命令。[協作契約與身分設定](BC-Contracts/Collaboration/README.md) · [工作紀錄 CLI 與 MCP](WorkRecords/README.md)

固定來源目錄可用 `Board__SourceCatalog` 指定目錄。根目錄的 `active.json` 提供 40 碼的 dataset 識別及 `sha256:` 開頭的 manifest_hash，對應 `datasets/<dataset>/catalog.json` 的原始檔案位元組。原檔放在 `datasets/<dataset>/blobs/<sha256-hex>`。未提供資料集時，畫面顯示來源不可用。產品中的「來源觀察」可另外載入一份已有的 PBI 觀察。[固定來源讀取規格](../.dev/specs/source-catalog/queries/catalog.spec.md)

## 驗證

`npm run build` 建置前端和整個方案。`npm run check:architecture` 檢查專案參考、寫入權及分析器結果。還原完成後，可用 `node Tooling/Architecture/probe.mjs <既有暫存目錄>` 編譯正反例檢查 APDDD1031。`npm test` 也會執行此檢查與 Git 訊息規則的反例。每次 C# 編譯載入 `ArchPrecept.Analyzers.Core`，版本與測試套件由 [Directory.Packages.props](Directory.Packages.props) 統一管理。[NuGet.Config](NuGet.Config) 將這個方案的還原來源限定為 nuget.org。各專案在 `obj/` 輸出 SARIF。編譯警告視為錯誤。領域角色與各編譯單元的可評估範圍可從 SARIF 的 `APDDD0002` 查看。[ArchPrecept](https://www.nuget.org/packages/ArchPrecept.Analyzers.Core/0.2.0)

`dotnet test Board.slnx` 執行六個 .NET 測試專案。`npm test` 另執行實際 YARP、HTTP、瀏覽器、CLI 與 MCP 的驗收。測試使用自己的資料庫並關閉本機服務。Windows 預設使用 Edge，其他平台使用 Chrome。可設定 `BOARD_BROWSER_PATH` 指定 Chromium 系瀏覽器、`BOARD_BROWSER_SCRATCH` 指定測試資料目錄。[情境與執行入口對照](../.dev/specs/tests/internal-mvp.md)
