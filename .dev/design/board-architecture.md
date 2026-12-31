# Workflow Board MVP 架構

本圖描述 Web 與工具入口，以及 [Rust 兩個入口](#rust)。[.NET 桌面版的程序邊界與 SQLite](desktop-baseline.md)另有[離線圖](desktop-baseline.html#N01)。桌面視窗直接在程序內執行應用服務。

Board 採模組化單體。React、CLI 與 MCP 經同一個 YARP 入口存取 Board Web API，預設的 .NET API 在單一 ASP.NET Core 程序組裝五個業務範圍。主機用 SQLite 保存可寫紀錄，也可掛載固定來源資料集供唯讀查閱。[離線 HTML 圖](board-architecture.html) · [互動流程](board-journeys.md) · [事實歸屬](../specs/domain-map.md) · [.NET 方案](../../src/Board.slnx)

<a id="rust"></a>

## 兩個 Rust 入口共用哪一層

[Cargo Workspace](../../src/Cargo.toml) 內有 19 個產品 crate、6 個測試 crate 與 2 個量測 crate。下圖實線表示直接編譯參考，省略通用型別與第三方套件。虛線表示執行時的資料路徑。

```mermaid
flowchart LR
  G["現有 YARP"] -. "HTTP ＋服務間金鑰" .-> A["board-api · Axum"]
  H["直接 HTTP 客戶端"] -. "同一授權" .-> A
  U["原生視窗"] -. "程序內事件" .-> D["board-desktop · egui"]
  I["受管工作站設定"] -. "選用 · 限定工作與角色" .-> D
  A --> C["board-composition"]
  D --> C
  D --> R["sprint-sources"]
  CLI["wb-sprint"] --> R
  R -->|"僅 ExternalSources"| K
  R -. "選用 WinHTTP · PAT" .-> AZ["Azure DevOps Server"]
  R -. "模擬、設定及未明標記" .-> L["RustSprints"]
  C --> F["archive-files"]
  F -. "唯讀" .-> P["固定目錄"]
  F -->|"僅 ExternalSources"| K["五個 DomainCore<br/>Application 與 Domain"]
  C --> K
  C --> S["各組 SQLite adapter"]
  S -->|"僅同組"| K
  S --> B["sqlite-support"]
  C --> B
  B -. "API 程序" .-> W[("Rust Web 檔")]
  B -. "桌面程序" .-> T[("Rust Desktop 檔")]
  M["wb-workspace · 桌面工具"] --> C
  M -. "只有明確匯入才啟動" .-> SRC["受信任的 Framework 程序"]
  SRC -. "唯讀" .-> DB[("Framework SQLite")]
  M -. "完整驗證後公布" .-> RO[("來源副本目錄")]
  D -. "只讀副本" .-> RO
  M -. "另建合成練習區" .-> T
```

兩個程序分別組裝相同的業務程式碼，各自開啟自己的 SQLite 檔案。桌面以背景工作佇列直接呼叫應用服務，另存待確認操作，無須 Gateway 或 API。兩個 Rust 資料空間和兩個 .NET 資料空間都互相獨立。匯出與還原僅涉及[可攜紀錄](rust-board.md#dt-09-單一-namespace-交換)，不交換資料庫。

`wb-workspace` 是 `board-desktop` 套件中的本機命令，沿用桌面組裝。明確匯入時透過子程序呼叫 Framework 的唯讀操作，建立獨立的來源副本。另建的合成練習區採一般可寫桌面格式。兩者都不啟動 API 或佔用平常的桌面資料夾。見[驗證與失敗分支](board-journeys.md#framework-workspaces)。

受管理的工作站可另以[受託模式](../guides/desktop-participants.md)啟動。作業系統設定把憑證綁定到一份工作及角色，桌面核對指派，協作與紀錄核心再檢查個別命令。兩個啟動模式輪流取得同一工作區的排他鎖。

`board-operations` 保存共用操作與錯誤型別，`board-wire` 負責契約編碼。兩者皆不包含資料庫與 UI。五個核心不參考彼此或外圍專案。跨組寫入由組裝層呼叫各自的儲存實作，沿用呼叫者交易。[Cargo 檢查](../../src/Tooling/Architecture/rust.mjs)另核對無 GUI 的編譯路徑。見[桌面復原時序](board-journeys.md#rust-recovery)與[技術取捨](rust-board.md)。

## 先決定業務責任，再配置程序集

產品規劃回答要做什麼，工作協作記錄如何執行，交付追蹤實際交給誰及環境中的版本。工作紀錄另有作者、審閱與可攜規則。來源資料負責保留在其他系統觀察到的事實。ProductOverview 只做查詢，沒有自己的寫入狀態。

| 業務範圍 | 同組責任 | 需要保留的隔離 |
| --- | --- | --- |
| ProductPlanning | ProductRegistry、SprintCalendar、ProductBacklog | 登錄、行事曆與待辦各有修訂。建立 Sprint 只改行事曆，替卡片換期只改待辦。 |
| WorkflowCollaboration | 工作、任務、決策、PBI 關聯 | 依產品與工作識別隔離狀態，保留建立關聯時的版本。 |
| Delivery | 交付、部署嘗試、環境讀回 | 待辦完成不能證明已交付，部署嘗試不能證明實際生效。 |
| WorkRecords | 人工紀錄、本機可攜紀錄 | 命令欄位、讀寫權、審閱者與還原目標依紀錄種類區分。 |
| [ExternalSources](decisions/external-sources.md)（支援子領域） | SourceObservation、SourceArchive | 可替換的需求觀察與固定的工作歷史分屬兩個限界上下文，各有自己的身分、修訂和回條。 |

### 選擇五組的取捨

[決策說明](decisions/README.md)記錄最初命名、關聯的寫入權、將所有領域共用一對專案的提案，以及四組與五組的分歧。

| 核心配置 | 核心專案數 | 得失 |
| --- | ---: | --- |
| 四組，Delivery 併入 ProductPlanning | 8 | 規劃與交付可直接互相引用，需額外保護交付修訂、證據與環境讀回。 |
| **五組，Delivery 獨立** | **10** | 讓獨立交付事實有編譯邊界。登錄與待辦、觀察與副本各在同組內保留名稱空間和各自的規則。 |
| 七組，登錄、待辦、觀察與副本各自獨立 | 14 | 更多責任可由專案參考限制。同一 API、共用 SQLite 與整合測試仍須一起組裝。 |

## 專案與依賴方向

方案與磁碟依同一業務範圍分組。34 個 .NET 專案包含 10 個核心、5 個 SQLite adapter、10 個主機與支援專案、7 個 xUnit 測試專案及 2 個效能量測工具。桌面主機、桌面測試與桌面量測另見[桌面基準](desktop-baseline.md)。下圖箭頭表示正式專案的直接編譯參考。指向群組的箭頭適用於組內每個專案。

```mermaid
flowchart LR
  Gateway["WorkflowBoard.Gateway"] --> Access["WorkflowBoard.GatewayAccess"]
  Api["WorkflowBoard.WebApi"] --> Access
  Api --> Files["SourceArchive.Files · 唯讀"]
  Api --> Compose["WorkflowBoard.Composition"]
  Api --> Apps
  Compose --> Adapters
  Compose --> Support["SqliteSupport"]
  Adapters --> Support
  subgraph Adapters["5 個 SQLite 專案"]
    PS["ProductPlanning.Sqlite"]
    WS["WorkflowCollaboration.Sqlite"]
    DS["Delivery.Sqlite"]
    RS["WorkRecords.Sqlite"]
    SS["ExternalSources.Sqlite"]
  end
  subgraph Apps["5 個 Applications"]
    P["ProductPlanning.Applications"]
    W["WorkflowCollaboration.Applications"]
    D["Delivery.Applications"]
    R["WorkRecords.Applications"]
    S["ExternalSources.Applications"]
  end
  PS --> P --> PD["ProductPlanning.Domains"]
  WS --> W --> WD["WorkflowCollaboration.Domains"]
  DS --> D --> DD["Delivery.Domains"]
  RS --> R --> RD["WorkRecords.Domains"]
  SS --> S --> SD["ExternalSources.Domains"]
  Client["WorkRecords.Client"] --> RD
  Client --> R
  Desktop["WorkflowBoard.Desktop"] --> Apps
  Desktop --> Compose
  Desktop --> Http["SprintSources.Http"]
  Cli["WorkflowBoard.SprintCli"] --> Http
  Http --> S
```

每組 `.Sqlite` 只直接參考同組 `.Applications` 及 [SqliteSupport](../../src/BuildingBlocks/SqliteSupport)。後者提供連線和交易中的命令。各組自己管理資料表、回條和狀態。Web API 取得應用介面，跨範圍的讀取和登錄變更由 [Board/Composition](../../src/Board/Composition/WorkflowBoard.Composition) 接到擁有者的方法。五個 SQLite 專案之間沒有編譯參考。

| 實體路徑與方案資料夾 | 在這裡查什麼 |
| --- | --- |
| [ProductPlanning/Infrastructure](../../src/ProductPlanning/Infrastructure/ProductPlanning.Sqlite) | 產品登錄、待辦與行事曆。登錄建立產品資料表，待辦僅更新該表的待辦欄位。 |
| [WorkflowCollaboration/Infrastructure](../../src/WorkflowCollaboration/Infrastructure/WorkflowCollaboration.Sqlite) | 協作命令、版本核對與交易、事件及協作回條。 |
| [Delivery/Infrastructure](../../src/Delivery/Infrastructure/Delivery.Sqlite) | 交付範圍、嘗試與環境讀回。透過傳入的讀取方法核對待辦。 |
| [WorkRecords/Infrastructure](../../src/WorkRecords/Infrastructure/WorkRecords.Sqlite) | 工作紀錄、文件原文、附件與可攜還原。 |
| [ExternalSources/Infrastructure](../../src/ExternalSources/Infrastructure) | 來源觀察和副本分別放在同組 SQLite 專案的兩個模組。固定目錄另有唯讀檔案專案。 |

每組的核心位於 `src/<範圍>/DomainCore/<範圍>.Domains` 和同層的 `<範圍>.Applications`。ProductPlanning 下的 ProductRegistry、ProductBacklog，以及 ExternalSources 下的 SourceObservation、SourceArchive，各自有子目錄與獨立名稱空間。例如 [ProductRegistry 的領域程式](../../src/ProductPlanning/DomainCore/ProductPlanning.Domains/ProductRegistry) 和 [SourceArchive 的應用介面](../../src/ExternalSources/DomainCore/ExternalSources.Applications/SourceArchive)。

[SprintCalendar](../../src/ProductPlanning/DomainCore/ProductPlanning.Domains/ProductBacklog/SprintCalendar.cs) 與 [Backlog](../../src/ProductPlanning/DomainCore/ProductPlanning.Domains/ProductBacklog/Backlog.cs) 是同一產品規劃語境中的兩個聚合根，共用 ProductBacklog 目錄與 Web API。

主機與支援專案包含獨立的 [WorkRecords.Client](../../src/WorkRecords/Presentation/WorkRecords.Client) 與唯讀的 [ExternalSources/Infrastructure/SourceArchive.Files](../../src/ExternalSources/Infrastructure/SourceArchive.Files)。[測試](../../src/Tests) 依驗證範圍保留 ProductPlanning.Tests、WorkflowCollaboration.Tests、Delivery.Tests、WorkRecords.Tests、SourceObservation.Tests、SourceArchive.Tests、WorkflowBoard.Desktop.Tests。Board.Desktop.Performance 參考桌面程式。

[Board.Performance](../../src/Tests/Performance/Board.Performance) 僅供測試。它透過 Composition 取得登錄和協作的應用介面。記憶體量測時，由測試啟動器在兩個受測的 .NET 子程序載入計數器。正式服務不參考或發行此工具。詳細條件見[架構驗收](../specs/tests/architecture/dependencies.test-spec.md)。

## 外部 Sprint 的連線與權限

Windows 兩版桌面只設定集合、[專案](https://learn.microsoft.com/en-us/rest/api/azure/devops/core/projects/list?view=azure-devops-rest-7.0)、API 版本與權限。輸入 PAT 後列專案，測試時省略團隊路徑。切換目的地會作廢舊請求。套用後未儲存的 PAT 屬於同一工作區的執行程序，關閉 Sprint 視窗仍可重用。程序結束、換用其他連線或手動清除後，不再提供這份 PAT 給其他看板。需要跨程序使用時，才選擇 Windows 認證管理員。

在看板需要切換迭代來源時，才會用設定中的專案名稱解析 GUID，列出[團隊](https://learn.microsoft.com/en-us/rest/api/azure/devops/core/teams/get-teams?view=azure-devops-rest-7.1)。[團隊可包含多個 Area](https://learn.microsoft.com/en-us/azure/devops/organizations/settings/set-area-paths?view=azure-devops-2022)。桌面用[唯讀 WIQL](https://learn.microsoft.com/en-us/rest/api/azure/devops/wit/wiql/query-by-wiql?view=azure-devops-rest-7.1) 取得專案內指定迭代或跨迭代 Epic、Feature 的編號。每批至多 200 張，迭代查詢最多再追三層上層。所有請求都在指定集合內建構，不跟隨來源網址。Area、指派人和類型在本機套用相同篩選規則。上層參考可略過讀不到的項目，快速開 Task 核對時必須讀齊子項。

「AI 工作區」與「Sprint 看板」共用桌面視窗，瀏覽狀態分開。「本機產品」共用目前產品的待辦與行事曆，變更照常核對本機修訂和回條。Azure 模擬資料與實際連線都不會收到本機卡片。拖曳只在原視窗內判讀，預覽不接收滑鼠事件，不使用剪貼簿。單獨開啟 Sprint 不載入本機產品。

Azure DevOps 只有在開啟詳情後才另讀[討論](https://learn.microsoft.com/en-us/rest/api/azure/devops/wit/comments/get-comments?view=azure-devops-rest-7.1)。說明與留言以有長度限制的純文字顯示，分頁由原集合、專案、單號與游標組合。忽略回覆中提供的下一頁網址，不捎帶認證到其他位置。

桌面移動與快速開單共用本版設定資料夾的寫入鎖。狀態、迭代與父項變更使用[工作項目更新](https://learn.microsoft.com/en-us/rest/api/azure/devops/wit/work-items/update?view=azure-devops-rest-7.1)的修訂測試與驗證模式。只替換對應的父項關聯。[迭代排序](https://learn.microsoft.com/en-us/rest/api/azure/devops/work/workitemsorder/reorder-iteration-work-items?view=azure-devops-rest-7.1)另走相鄰工作項目 API，無法提供相同的修訂保護。應用程式重新讀取排序欄位後才決定前後項，缺少欄位時保留查閱功能並拒絕排序。不同裝置仍可能競爭。移動結果不明時需人工核對，不沿用建立 Task 的重送判斷。

Windows Rust 桌面和 [wb-sprint](../../src/Clients/WorkflowBoard.SprintCli.Rust) 共用 [sprint-sources](../../src/ExternalSources/Infrastructure/SprintSources.Rust)。範本展開與父項規則屬於 [SourceObservation](../../src/ExternalSources/DomainCore/ExternalSources.Rust/src/source_observation/sprints.rs)。外部讀寫走單次背景工作。獨立看板不開工作區，CLI 不載入 GUI、SQLite、Web 主機或 .NET。受託操作模式無外部看板入口。實際連線只在 Windows 支援 Azure DevOps Server。

兩個語言版本共用[預設範本](../../src/BC-Contracts/Sprints/templates.json)與 [CLI 行為驗收](../../src/Tests/ExternalSources/sprint-azure.mjs)。設定、認證識別、鎖、待核對記錄及模擬工作彼此分開。不要透過不同版本或設定資料夾同時對同一個父項送單。

.NET 桌面與獨立 CLI 共用 [SourceObservation 的 Sprint 用例](../../src/ExternalSources/DomainCore/ExternalSources.Applications/SourceObservation/Sprints)。兩個程序都能呼叫 [SprintSources.Http](../../src/ExternalSources/Infrastructure/SprintSources.Http)。選用獨立專案讓 CLI 只需引用此配接器，不載入 Avalonia、BoardStorage 或 SQLite，並以架構檢查限制引用。若將 HTTP 與憑證放進桌面組件，CLI 會連帶引入 UI，若放進 Applications 則核心需處理 Windows 認證。日後若改由多人服務共用，必須重審身分、鎖定範圍及失敗後的對帳。

預設模擬使用本機資料。實際連線由使用者啟用，兩版均以 HTTPS 直接連到 Azure DevOps Server，.NET 另可唯讀連到 GitHub.com。Windows 認證管理員可選用。開單意圖與待核對標記不進原生 SQLite 交易，亦不產生本機工作流或變更來源觀察修訂。詳見[外部開單流程](board-journeys.md#sprint-tasks)。

## ExternalSources 的邊界與相容性

下圖表示執行時的操作與資料歸屬。兩個上下文各自解讀來源，彼此沒有寫入或同步步驟。工作關聯由協作端決定。

```mermaid
flowchart TB
  subgraph O["SourceObservation · 來源觀察"]
    R["替換一批外部需求"] --> I["IProductCatalog"]
    I --> C["SqliteProductCatalog · 檢查 CatalogSnapshot 修訂"]
    C --> ODB[("product_catalog 與 catalog_operations")]
  end
  W["WorkflowCollaboration · 建立或補連"] -->|"傳入交易"| Link["ICollaborationProducts"] -->|"讀取所選版本"| C
  subgraph A["SourceArchive · 來源存檔"]
    F["FixedSourceCatalog · 唯讀"] --> DS["選定的固定資料集與原文"]
    P["ReplicaService"] --> S["ISourceReplica"]
    S --> Q["SqliteSourceReplica · 完整才發布"]
    Q --> ADB[("source_replica_* · 版本、檔案、指標與回條")]
  end
```

- **觀察與引用**。Web API 經 `IProductCatalog` 查詢或替換觀察，產品 MCP 的 `planning_read` 只讀取觀察。提供者給定觀察時間與涵蓋程度。替換時先以產品和操作識別查回條，再核對目錄修訂，由 `CatalogSnapshot` 檢查身分與內容。成功時整份替換及回條一起保存。協作端在自己的連結交易中經 `ICollaborationProducts` 呼叫 `SqliteProductCatalog.ReadPbis`，核對所選項目的版本，無權改寫觀察。
- **固定資料集與專案副本**。`SourceArchive.Files` 只讀主機選定的資料集，沒有對其他 Board 專案的編譯參考。專案副本另經 `ReplicaService` 和 `ISourceReplica`。暫存不推進 head，缺件或競爭落敗保留舊版。發布和回條同時生效，回覆遺失以原操作查證。任務辨識失敗不撤銷原文完整性。兩條讀取路徑不能互相替代。
- **隔離成本**。兩個上下文共用 ExternalSources 的兩個核心專案和一個 SQLite 專案。若三層都獨立編譯，需再維護三個專案與設定。目前以[架構檢查](../specs/tests/architecture/dependencies.test-spec.md)限定子目錄、名稱空間、介面和可見的 SQL 寫入，再以同一產品的交錯操作驗證。文字檢查無法涵蓋動態 SQL 或所有間接依賴。若引入不同發布節奏、須強制的存取隔離，或反覆出現無法攔截的跨界寫入，再拆程序集。
- **升降版**。一併重建主機、SQLite 與兩層核心組件，不能混用舊名稱的 .NET 組件。若有方案外直接引用者，須改用新組件和名稱空間後重編。保留 `Board:SourceCatalog`、`/catalog`、`/api/local/source-catalog`、`/api/local/source-replica`、`BC-Contracts/SourceReplica`、MCP 名稱與既有 JSON。表名、欄位、回條及來源版本未改，無須轉檔。回退同樣以整組舊版為單位，不撤銷已發布的資料。

## 請求與資料路徑

```mermaid
flowchart LR
  User["瀏覽器 · React"] --> Gateway["YARP Gateway"]
  Cli["CLI"] --> Gateway
  Agent["MCP client"] --> Stdio["stdio MCP adapter"] --> Gateway
  Agent -->|"Streamable HTTP · /mcp"| Gateway
  Gateway -->|"網頁及靜態資源"| Web["React 靜態檔主機"]
  Gateway -->|"/api 與 /mcp · 服務間憑證"| Api["Board Web API"]
  Api --> Rules["依產品和操作分派"]
  Rules --> Sqlite[("SQLite")]
  Api --> Catalog["固定來源目錄"] --> Files[("唯讀資料集及 manifest")]
```

YARP 驗證來源並附加服務間憑證。API 解析本機使用者或服務設定中的 bearer 綁定，核對操作能力與資料範圍。產品的唯讀模式阻止寫入。工作協作的 read、plan、execute、manage、decide、change_scope 分別控制操作。本機可攜紀錄另依產品與 namespace 核對 read、write、approve、export。OAuth 2.0 是後續 Gateway 整合。[Gateway](../../src/Gateway/WorkflowBoard.Gateway/Program.cs) · [API 組裝](../../src/Board/Presentation/WorkflowBoard.WebApi/Program.cs) · [本機紀錄綁定](../../src/WorkRecords/README.md)

[Board MCP](../../src/BC-Contracts/Board/mcp.md) 由 Web API 在 `/mcp` 處理，每次請求各自解析身分。探索、查詢和命令都可使用 POST，因此 API 在列出和執行工具時都核對能力。群組參數只縮小工具範圍。Node stdio 和 CLI 透過 `/mcp?group=product` 使用原生工具，透過 `/api/` 使用協作與來源契約。工作紀錄另走專用的 .NET stdio client。匿名 Planner 仍可操作，只適用可信任的本機環境。

## 領域、讀取投影與儲存

| 能力 | 程式入口 | 擁有的狀態或可讀內容 | 資料來源 |
| --- | --- | --- | --- |
| 產品登錄 | `ProductRegistry` | 保存產品 ID、名稱與登錄修訂。即使尚無工作，也能建立及選取產品。 | SQLite |
| Sprint 行事曆 | `SprintCalendar` | 保存產品預設週期與不重疊的具名期間，每產品有自己的行事曆修訂。 | SQLite |
| 產品待辦 | `ProductBacklog` | 保存 Epic、Feature、Story、Task、Bug 的次序、各卡選擇的 Sprint 識別、詳細工作階段與轉換歷史。每產品有自己的待辦修訂。 | SQLite |
| 工作協作 | `WorkflowCollaboration` | workflow 保存任務承接、相依、決策、文件版本、證據、交接及 PBI 選取快照。工作與規劃卡各有自己的狀態。 | SQLite |
| 交付與環境 | `Delivery` | 保存交付政策、草案、受領對象、範圍、確切產物、部署嘗試與環境讀回。交付修訂與待辦修訂各自推進。 | SQLite |
| 產品來源觀察 | `SourceObservation` | 依產品替換外部 PBI 的觀察版本、涵蓋情形及觀察時間。選取觀察可建立工作關聯。 | SQLite |
| 固定來源目錄 | `SourceArchive.Files` | 依主機選定的資料目錄，核對 active.json 指向的固定資料集與 manifest 雜湊，提供搜尋、工作詳情與指定文件原文。 | 唯讀檔案 |
| 產品來源副本 | `SourceArchive` | 在指定產品暫存分塊、驗證清單與內容並發布固定修訂。來源工作、任務及附件均依該修訂讀回。 | SQLite |
| 人工與本機可攜紀錄 | `WorkRecords` | 人工工作保存任務、歷次文件原文與交接。本機紀錄另有獨立審閱者、附件、可攜匯出、語意預檢與還原。 | SQLite |
| 跨產品總覽 | `ProductOverview` | 從產品目錄與各產品的工作讀取活動、阻礙、待決及讀取缺口。各產品的規劃查詢會組合登錄、待辦、來源、協作與交付。 | 讀取投影 |

[規格索引](../specs/README.md) · [前端產品導覽](../../src/Frontend/Web/src/ProductWorkspace.jsx) · [儲存組裝](../../src/Board/Composition/WorkflowBoard.Composition/BoardStorage.cs)

## 從卡片追查到已交付的產物

```mermaid
flowchart TD
  Registry["登錄選定產品"] --> Backlog["Scrum Board · 原生 PBI"]
  Registry --> Calendar["SprintCalendar · 週期與具名期間"]
  Calendar -->|"供待辦核對所選 Sprint 識別"| Backlog
  Registry --> Observed["來源觀察 · 外部 PBI"]
  Backlog -->|"選取卡片與來源版本"| Workflow["Workflow Board · 工作與連結歷史"]
  Observed -->|"選取卡片與觀察版本"| Workflow
  Backlog -->|"圈選本次包含或延期的成果"| Delivery["交付 · 草案、對象與證據"]
  Delivery --> Attempts["部署嘗試 · 環境與確切產物"]
  Delivery --> Readback["環境讀回 · 觀察時間與版本"]
  Workflow --> Overview["讀取投影 · 產品總覽"]
  Observed --> Overview
```

例如同一產品的待辦修訂是 8，行事曆修訂是 2。把 Story 排入既有 Sprint 後，待辦修訂成為 9，行事曆仍為 2。從 Story 建立 workflow 時，協作端重新核對所選版本並保存快照。後續修改 Story 標題，當時的選取仍可追查。交付範圍保存確切成果、對象與產物。要回答某環境實際生效的版本，須將該環境的部署嘗試與獨立讀回對上。[規劃契約](../../src/BC-Contracts/Planning/README.md) · [協作契約](../../src/BC-Contracts/Collaboration/README.md)

### 共享交易與寫入權

下圖是執行時路徑。[組裝程式](../../src/Board/Composition/WorkflowBoard.Composition/CollaborationProducts.cs)負責把跨組呼叫接到原交易，提交與回復由發起操作的儲存者負責。

```mermaid
flowchart LR
  WC["協作 · 開始交易"] --> CP["ICollaborationProducts"]
  CP -->|"建立或改名"| Registry["ProductRegistry · 寫入登錄"]
  CP -->|"讀原生卡"| Backlog["ProductBacklog · 讀取指定產品"]
  CP -->|"讀外部觀察"| Observed["SourceObservation · 讀取指定產品"]
  Delivery["交付 · 開始交易"] --> Reader["ReadDeliveryItems"] --> Backlog
  WC -->|"成功或業務拒絕"| Persist["依結果保存協作回條與允許的變更"]
  Persist -->|"回條寫入失敗"| Rollback["回復整筆交易，原操作可重試"]
  Persist -->|"寫入完整"| Commit["一起提交"]
```

- **待辦與行事曆**。一次[排程查詢](../../src/BC-Contracts/Board/product-backlog.md)讀回兩份資料。指定 Sprint 時核對同產品的行事曆。寫入只推進目標聚合的修訂，與回條一起提交。兩類操作共用產品內的操作識別，重試能查回原結果。既有產品分離資料時，從原待辦讀取預設和期間，存入 `sprint_calendars`。兩份修訂皆從原修訂起算，保留卡片的指派、來源版本與已保存的回條。
- **產品登錄只有一個寫入者**。產品頁與協作命令均由 ProductRegistry 判斷建立或改名，交由同一登錄介面寫入。協作入口在原交易內轉換命令與回條。若名稱已寫入但協作回條未寫入，回復名稱及登錄修訂，原操作可重試。[協作入口](../../src/WorkflowCollaboration/Infrastructure/WorkflowCollaboration.Sqlite/SqliteCollaboration.Projects.cs) · [登錄寫入](../../src/ProductPlanning/Infrastructure/ProductPlanning.Sqlite/ProductRegistry/SqliteProductRegistry.cs)
- **建立或補連 PBI**。同一個 SQLite 交易內，協作介面透過 ProductBacklog 或 SourceObservation 的讀取方法取得已選項目。比對所有項目的產品、識別與版本後，才保存工作修訂、快照、事件和成功回條。任一選取過期時保留拒絕回條，原工作與關聯不變。查核原操作可復原遺失的回應。[選取核對](../../src/WorkflowCollaboration/Infrastructure/WorkflowCollaboration.Sqlite/SqliteCollaboration.Planning.cs)
- **讀取總覽**。ProductOverview 只組合來源觀察與工作摘要。單一產品查詢失敗時呈現缺口，保留其他產品的可讀結果。[總覽查詢](../../src/Board/Presentation/WorkflowBoard.WebApi/ProductOverviewEndpoints.cs)

## 匯入、發布與還原

| 使用者手上的資料 | 入口及寫入邊界 |
| --- | --- |
| 帶版本與涵蓋情況的 PBI 清單 | 在產品來源觀察替換一次完整觀察。來源系統可在 Board 之外持續變更。 |
| 固定來源資料集 | 維護者配置 `Board:SourceCatalog`。目錄 adapter 依指定 manifest 讀取資料集；畫面呈現資料集識別、版本與可讀情況。 |
| 某產品的來源副本 | 先登記 manifest，再提交檔案區塊並啟用通過驗證的版本；讀者可點選指定修訂與雜湊。 |
| 本機工作紀錄的可攜套件 | 從來源 namespace 匯出並預檢。在目標產品用新 binding 還原至尚未建立的同名 namespace，讀回驗證後提交。 |

[來源副本契約](../../src/BC-Contracts/SourceReplica/README.md) · [可攜資料契約](../../src/BC-Contracts/WorkflowPortable/README.md) · [建置與驗收](../../src/README.md)
