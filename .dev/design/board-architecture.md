# Workflow Board MVP 架構

使用者從同一個 YARP 網址操作產品。React、CLI 與 MCP 透過 HTTP 存取 Board Web API，API 在單一 ASP.NET Core 程序中組裝領域。主機用 SQLite 保存可寫紀錄，也可掛載固定來源資料集供唯讀查閱。[離線 HTML 圖](board-architecture.html) · [.NET 方案](../../src/Board.slnx)

## 請求與資料路徑

```mermaid
flowchart LR
  User["瀏覽器 · React"] --> Gateway["YARP Gateway"]
  Cli["CLI"] --> Gateway
  Agent["MCP client"] --> Stdio["stdio MCP adapter"] --> Gateway
  Gateway -->|"網頁及靜態資源"| Web["React 靜態檔主機"]
  Gateway -->|"/api · 服務間憑證"| Api["Board Web API"]
  Api --> Rules["依產品和操作分派"]
  Rules --> Sqlite[("SQLite")]
  Api --> Catalog["固定來源目錄"] --> Files[("唯讀資料集及 manifest")]
```

YARP 驗證來源並附加服務間憑證。API 解析本機使用者或服務設定中的 bearer 綁定，核對操作能力與資料範圍。產品的唯讀模式阻止寫入。工作協作的 read、plan、execute、manage、decide、change_scope 分別控制操作。本機可攜紀錄另依產品與 namespace 核對 read、write、approve、export。OAuth 2.0 是後續 Gateway 整合。[Gateway](../../src/Gateway/WorkflowBoard.Gateway/Program.cs) · [API 組裝](../../src/Board/Presentation/WorkflowBoard.WebApi/Program.cs) · [本機紀錄綁定](../../src/WorkRecords/README.md)

## 領域、讀取投影與儲存

| 能力 | 程式入口 | 擁有的狀態或可讀內容 | 資料來源 |
| --- | --- | --- | --- |
| 產品登錄 | `ProductRegistry` | 保存產品 ID、名稱與登錄修訂。即使尚無工作，也能建立及選取產品。 | SQLite |
| 產品待辦 | `ProductBacklog` | 保存 Epic、Feature、Story、Task、Bug 的次序、Sprint、詳細工作階段與轉換歷史。各產品共用一個待辦修訂。 | SQLite |
| 工作協作 | `WorkflowCollaboration` | workflow 保存任務承接、相依、決策、文件版本、證據、交接及 PBI 選取快照。工作與規劃卡各有自己的狀態。 | SQLite |
| 交付與環境 | `Delivery` | 保存交付政策、草案、受領對象、範圍、確切產物、部署嘗試與環境讀回。交付修訂與待辦修訂各自推進。 | SQLite |
| 產品來源觀察 | `SourceCatalog` | 依產品替換外部 PBI 的觀察版本、涵蓋情形及觀察時間。選取觀察可建立工作關聯。 | SQLite |
| 固定來源目錄 | `SourceCatalog.Files` | 依主機選定的資料目錄，核對 active.json 指向的固定資料集與 manifest 雜湊，提供搜尋、工作詳情與指定文件原文。 | 唯讀檔案 |
| 產品來源副本 | `SourceReplica` | 在指定產品暫存分塊、驗證清單與內容並發布固定修訂。來源工作、任務及附件均依該修訂讀回。 | SQLite |
| 人工與本機可攜紀錄 | `WorkRecords` | 人工工作保存任務、歷次文件原文與交接。本機紀錄另有獨立審閱者、附件、可攜匯出、語意預檢與還原。 | SQLite |
| 跨產品總覽 | `ProductOverview` | 從產品目錄與各產品的工作讀取活動、阻礙、待決及讀取缺口。各產品的規劃查詢會組合登錄、待辦、來源、協作與交付。 | 讀取投影 |

[規格索引](../specs/README.md) · [前端產品導覽](../../src/Frontend/Web/src/ProductWorkspace.jsx) · [SQLite adapters](../../src/Board/Infrastructure/WorkflowBoard.Sqlite)

## 從卡片追查到已交付的產物

```mermaid
flowchart TD
  Registry["登錄選定產品"] --> Backlog["Scrum Board · 原生 PBI"]
  Registry --> Observed["來源觀察 · 外部 PBI"]
  Backlog -->|"選取卡片與來源版本"| Workflow["Workflow Board · 工作與連結歷史"]
  Observed -->|"選取卡片與觀察版本"| Workflow
  Backlog -->|"圈選本次包含或延期的成果"| Delivery["交付 · 草案、對象與證據"]
  Delivery --> Attempts["部署嘗試 · 環境與確切產物"]
  Delivery --> Readback["環境讀回 · 觀察時間與版本"]
  Workflow --> Overview["讀取投影 · 產品總覽"]
```

例如同一產品的待辦修訂是 8。把 Story 排入 Sprint 後待辦修訂成為 9。從 Story 建立 workflow 時，協作端重新核對所選版本並保存快照。後續修改 Story 標題，當時的選取仍可追查。交付範圍保存確切成果、對象與產物。要回答某環境實際生效的版本，須將該環境的部署嘗試與獨立讀回對上。[規劃契約](../../src/BC-Contracts/Planning/README.md) · [協作契約](../../src/BC-Contracts/Collaboration/README.md)

## 匯入、發布與還原

| 使用者手上的資料 | 入口及寫入邊界 |
| --- | --- |
| 帶版本與涵蓋情況的 PBI 清單 | 在產品來源觀察替換一次完整觀察。來源系統可在 Board 之外持續變更。 |
| 固定來源資料集 | 維護者配置 `Board:SourceCatalog`。目錄 adapter 依指定 manifest 讀取資料集；畫面呈現資料集識別、版本與可讀情況。 |
| 某產品的來源副本 | 先登記 manifest，再提交檔案區塊並啟用通過驗證的版本；讀者可點選指定修訂與雜湊。 |
| 本機工作紀錄的可攜套件 | 從來源 namespace 匯出並預檢。在目標產品用新 binding 還原至尚未建立的同名 namespace，讀回驗證後提交。 |

[來源副本契約](../../src/BC-Contracts/SourceReplica/README.md) · [可攜資料契約](../../src/BC-Contracts/WorkflowPortable/README.md) · [建置與驗收](../../src/README.md)
