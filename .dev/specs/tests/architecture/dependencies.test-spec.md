# 架構驗收

依[領域地圖](../../domain-map.md)判定資料歸屬。依[程式與領域圖](../../../design/board-architecture.md)核對實體專案。以下為驗收條件。執行證據須另記錄實際版本、命令、失敗與未執行的範圍。

## 編譯與機械檢查

| 情境 | 可驗證條件 |
| --- | --- |
| 核對方案 | 比對 `src/Board.slnx` 與實際 `.csproj` 集合。ProductPlanning、WorkflowCollaboration、Delivery、WorkRecords、ExternalSources 各有一組 Domains 與 Applications。方案資料夾須對應實體專案目錄的上層。`Tests/` 下的 Node 腳本須以方案檔案顯示在磁碟上相同的子目錄，不能列為 .NET 專案。10 個核心、5 個 SQLite、10 個主機與支援、7 個 xUnit 專案和 2 個效能工具合計 34 個。套件版本由 `src/Directory.Packages.props` 統一管理。 |
| 外部 Sprint 入口 | 依[領域地圖](../../domain-map.md)，桌面與 `WorkflowBoard.SprintCli` 可直接參考 `SprintSources.Http`。後者僅直接參考 `ExternalSources.Applications`。CLI 或連線元件直接參考 Desktop、Composition、Web API、ExternalSources.Sqlite，或 Web API 參考 SprintSources.Http，均須遭[相依檢查](../../../../src/Tooling/Architecture/rules.test.mjs)拒絕。此檢查不驗證公司的遠端授權。 |
| 量測隔離 | [Board.Performance](../../../../src/Tests/Performance/Board.Performance) 只可直接參考組裝層、ProductPlanning.Applications、WorkflowCollaboration.Applications。直接引用任一 SQLite 專案、正式專案反向引用量測工具均須失敗。正式啟動及發行不需要量測工具。 |
| 建置各業務範圍 | 每個 Domains 可獨立編譯，不參考其他 Board 專案。每個 Applications 的專案參考僅指向同組 Domains。五組在自身的 `Infrastructure` 各有一個 `.Sqlite`，專案參考僅含同組 Applications 及 SqliteSupport。反向參考主機或儲存層須使檢查失敗。 |
| 跨組組裝 | `WorkflowBoard.Composition` 必須接上五個 SQLite 專案及 SqliteSupport，少任一個或跨層參考皆須失敗。Web API 透過組裝取得應用介面。檢查還原的編譯與執行資產。五個 SQLite 專案、SqliteSupport 與 Microsoft.Data.Sqlite 只能供主機執行，漏帶 DLL 或成為 API 的編譯參考都須失敗。SqliteSupport 無其他專案參考。兩個支援層皆不得執行業務 SQL。 |
| 寫入所有權 | 核對專案、模組與實作檔名。登錄建立 `products` 與寫入識別欄位，待辦只可更新其中的 `backlog`，舊庫移轉可在交易內建立行事曆表。行事曆、交付、協作、工作紀錄各自寫入自己的資料與操作結果。把正確檔名複製進別組仍須失敗。 |
| 同組責任 | ProductRegistry 和 ProductBacklog、SourceObservation 和 SourceArchive 各自保有名稱空間及子目錄。共用組件根目錄不得放置儲存介面標記。同組存取和跨組參考都須檢查。 |
| 外部來源邊界 | 核心及 SQLite 層各以限定型別與別名反例驗證相互參考會遭拒。`SourceArchive.Files` 不得參考其他 Board 專案或匯入 SourceObservation。明文 SQL 中的 `product_catalog`、`catalog_operations` 只由 SqliteProductCatalog 寫入，`source_replica_*` 只由 SqliteSourceReplica 寫入。跨界寫入必須失敗，合法讀取須通過。[反例](../../../../src/Tooling/Architecture/rules.test.mjs)不涵蓋動態 SQL。 |
| 載入 ArchPrecept | 比對還原與集中管理的版本，依專案、分層及 `Expected` 檢查當次編譯的 SARIF。Product、Backlog、SprintCalendar、CatalogSnapshot 等預期聚合須被辨識。缺報告、設定錯誤、未評估或漏掉預期角色時檢查失敗。分列載入但未辨識角色的專案。 |
| 對應儲存介面 | [ProductPlanning](../../../../src/ProductPlanning/DomainCore/ProductPlanning.Applications/archprecept.project.xml) 直接指定 IProductRegistry 和 IProductBacklog，[ExternalSources](../../../../src/ExternalSources/DomainCore/ExternalSources.Applications/archprecept.project.xml) 直接指定 IProductCatalog 和 ISourceReplica。每個介面各有一筆完整型別與組件的 `repository` 映射及一筆 `Expected`，兩個專案各辨識兩個儲存介面。 |
| 核對 APDDD1031 | 對每個預期聚合和實體，以同一型別、角色及規則比對未抑制的 `APDDD0002`。`applicable` 須有方法層級的 `evaluated`，`not-applicable` 另計為無適用方法。只有適用宣告、停用、遺漏或證據矛盾均須失敗。其他規則未提供執行證據時保留未知。 |
| 驗證規則生效 | 在隔離的測試專案使用相同分析器及儲存庫設定。對同一聚合，傳入 DateTimeOffset 應成功建置，改傳 TimeProvider 應只由 APDDD1031 阻擋。兩次都須查到該方法已檢查。這項對照只證明該規則及受測角色。 |

## 執行入口及資料歸屬

| 情境 | 操作與預期結果 |
| --- | --- |
| 前後端分離 | 從 YARP 載入 React 並送出 API 請求。與獨立前端主機比對靜態內容，直接向前端主機請求 API 無法取得產品資料。 |
| 外部開單資料隔離 | 依[操作時序](../../../design/board-journeys.md#sprint-tasks)，在空白工作區使用離線來源，從桌面為 #102 Bug 預覽兩個 BE 工作項目。預覽後子項仍為零，確認後應以相同資料夾從 CLI 讀到兩個不同編號，各有 BE 標籤。重開預覽應略過兩張，本機產品清單維持空白。模擬與[實機連線](../../../../src/Clients/WorkflowBoard.SprintCli/README.md)分別驗收。 |
| 保護服務入口 | Gateway 轉送 API 前移除用戶端提供的內部憑證，改用服務端的憑證。直接連至 API 的未驗證請求遭拒。 |
| 驗證資料 | 同一產品的兩筆變更競爭相同登錄修訂時，至多一筆成功。重送同一請求保留原結果，重啟仍可讀回。 |
| 登錄單一寫入者 | 由產品入口建立空產品，再由協作入口使用當前修訂改名。兩個入口讀到同一 ID、新名稱與同一登錄修訂。使用舊修訂重試新的改名操作應遭拒，名稱、待辦與行事曆修訂維持不變。 |
| 跨組回復 | 在[實際協作交易](../../../../src/Tests/WorkflowCollaboration/WorkflowCollaboration.Tests/SqliteCollaborationTests.Projects.cs)略過改名回條寫入。應得到 `storage_unavailable`，登錄原名與修訂 1 不變，操作結果未知。恢復寫入後同操作只生效一次，重送回條相同，登錄為新名及修訂 2。 |
| 對外回報資料庫失敗 | 讓協作回條寫入中止。以 HTTP 和 MCP 建立同一產品時，兩邊都回報 `storage_unavailable`，HTTP 為 503，MCP 為工具錯誤。產品清單仍為空。恢復後同操作可建立並重送，兩張回條相同。見[實際入口](../../../../src/Tests/Acceptance/Board/mcp-http.mjs)。 |
| 待辦與行事曆的寫入權 | 依[行事曆與待辦各自推進](../internal-mvp.md#登錄待辦與交付)檢查跨聚合並行與同聚合衝突。另以[隔離的舊格式資料](../../../../src/Tests/ProductPlanning/ProductPlanning.Tests/ProductBacklog/SprintCalendarMigrationTests.cs)驗證拆分後兩份修訂從原值起算，預設、期間、卡片指派、來源版本與回條可重讀。再次開啟時保留兩邊各自的後續變更。若拆分中途失敗，保留原資料供重試。 |
| 多卡連結原子性 | 同時選取同一產品的原生卡與外部觀察。送出前改變其中一張的版本，建立或補連整筆遭拒。讀回原工作及關聯，不得只增加其中一張。以新操作及有效版本送出，成功回條與選取快照一起可讀。 |
| 觀察及存檔各自寫入 | 依 [FT-S07](../source-catalog/catalog.test-spec.md#ft-s07) 在同一產品交錯替換觀察、發布副本、重送及讀回。目錄更新不能推進副本修訂或抹去原文，發布不得覆寫目錄或共用回條。 |
| 交付事實獨立 | 將一張 Story 移至完成，交付修訂及交付證據不變。記錄部署嘗試後，缺少獨立環境讀回時仍不得顯示已確認生效。 |
| 總覽唯讀 | 查詢 ProductOverview 前後核對工作、登錄、待辦及交付修訂不變。某產品讀取失敗時仍能查看其他產品，失敗者顯示資料缺口。 |

[ArchPrecept 對照測試](../../../../src/Tooling/Architecture/probe.mjs) · [本機驗收入口](../internal-mvp.md) · [本機建置](../../../../src/README.md)
