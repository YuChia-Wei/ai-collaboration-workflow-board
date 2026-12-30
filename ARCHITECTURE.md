# Workflow Board 架構

Board 採模組化單體。瀏覽器透過 YARP 取得獨立主機上的 React 靜態檔。React、CLI 與 MCP 經同一入口呼叫 Web API，預設使用 ASP.NET Core，也可指定 Rust 的 Axum 後端，API 組裝五個業務範圍。SQLite 保存本機狀態與操作回條，固定來源資料集由唯讀檔案介面提供。

| 業務範圍 | 責任 |
| --- | --- |
| ProductPlanning | ProductRegistry 登錄及改名，ProductBacklog 管理待辦與狀態轉換，SprintCalendar 管理期間。三者各自推進修訂。 |
| WorkflowCollaboration | 承接任務、決策、證據、交接與關聯卡片的選取快照。 |
| Delivery | 記錄交付對象、成果、確切產物、部署嘗試與獨立環境讀回。 |
| WorkRecords | 人工紀錄及可攜工作紀錄各自依權限與命令規格操作。 |
| [ExternalSources](.dev/design/decisions/external-sources.md) | 外部來源管理是獨立的支援子領域。SourceObservation 負責可替換的外部需求觀察，SourceArchive 負責唯讀固定目錄及不可變的工作副本。 |

每組 .NET 程式有 Domains、Applications 及自己的 SQLite 專案。[方案](src/Board.slnx) 與磁碟依業務範圍分組，共 32 個 .NET 專案。桌面主機、測試、量測占 3 個，另外 29 個含 10 個核心、5 個 SQLite、7 個主機與支援專案、6 個 xUnit 測試專案及 1 個[效能量測工具](src/Tests/Performance)。正式服務不參考量測工具。

[Rust Workspace](src/Cargo.toml) 在相同領域下分開放置核心與基礎設施。[Web API 與桌面視窗](.dev/design/board-architecture.md#rust)分別在程序內組裝同一套 Rust 核心，兩者各自使用獨立 SQLite 檔。Rust 的業務操作和儲存都無須 .NET。既有 YARP、前端靜態主機與工作紀錄用戶端保留原本的執行環境。

[BoardStorage](src/Board/Composition/WorkflowBoard.Composition/BoardStorage.cs) 組裝五個業務範圍的七個儲存介面。[SqliteSupport](src/BuildingBlocks/SqliteSupport) 只處理連線和交易共用機制。各組在自己的 `Infrastructure` 目錄管理表格、讀寫與回條。跨產品總覽 ProductOverview 只組合讀取結果。

建立或補連工作時，協作端在同一交易透過待辦及來源擁有者讀取卡片版本。全部選取有效後才一併保存工作、關聯、事件與成功回條。待辦完成、交付成立、部署嘗試和環境實際生效各有自己的證據。

[離線架構圖](.dev/design/board-architecture.html) · [依賴方向與拆分取捨](.dev/design/board-architecture.md) · [事實歸屬](.dev/specs/domain-map.md) · [架構驗收](.dev/specs/tests/architecture/dependencies.test-spec.md) · [本機建置與操作](src/README.md)
