# 架構驗收

依[領域地圖](../../domain-map.md)判定資料歸屬。依[程式與領域圖](../../../design/board-architecture.md)核對實體專案。以下為驗收條件。執行證據須另記錄實際版本、命令、失敗與未執行的範圍。

## 編譯與機械檢查

| 情境 | 可驗證條件 |
| --- | --- |
| 核對方案 | 比對 `src/Board.slnx` 與實際 `.csproj` 集合。ProductPlanning、WorkflowCollaboration、Delivery、WorkRecords、ExternalSources 各有一組 Domains 與 Applications。10 個核心、6 個主機與支援、6 個測試專案合計 22 個。套件版本由 `src/Directory.Packages.props` 統一管理。 |
| 建置各業務範圍 | 每個 Domains 可獨立編譯，不參考其他 Board 專案。每個 Applications 的專案參考僅指向同組 Domains。SQLite adapter 實作應用介面，Web API 組裝用例及 adapter。反向參考主機或儲存層須使檢查失敗。 |
| 同組責任 | ProductRegistry 和 ProductBacklog、SourceObservation 和 SourceArchive 各自保有名稱空間及子目錄。共用組件根目錄不得放置儲存介面標記。同組存取和跨組參考都須檢查。 |
| 外部來源邊界 | 兩個核心層各以限定型別與別名反例驗證相互參考會遭拒。`SourceArchive.Files` 不得參考其他 Board 專案或匯入 SourceObservation。明文 SQL 中的 `product_catalog`、`catalog_operations` 只由 SqliteProductCatalog 寫入，`source_replica_*` 只由 SqliteSourceReplica 寫入。跨界寫入必須失敗，合法讀取須通過。[反例](../../../../src/Tooling/Architecture/rules.test.mjs)不涵蓋動態 SQL。 |
| 載入 ArchPrecept | 比對還原與集中管理的版本，依專案、分層及 `Expected` 檢查當次編譯的 SARIF。Product、Backlog、SprintCalendar、CatalogSnapshot 等預期聚合須被辨識。缺報告、設定錯誤、未評估或漏掉預期角色時檢查失敗。分列載入但未辨識角色的專案。 |
| 對應儲存介面 | [ProductPlanning](../../../../src/ProductPlanning/DomainCore/ProductPlanning.Applications/archprecept.project.xml) 直接指定 IProductRegistry 和 IProductBacklog，[ExternalSources](../../../../src/ExternalSources/DomainCore/ExternalSources.Applications/archprecept.project.xml) 直接指定 IProductCatalog 和 ISourceReplica。每個介面各有一筆完整型別與組件的 `repository` 映射及一筆 `Expected`，兩個專案各辨識兩個儲存介面。 |
| 核對 APDDD1031 | 對每個預期聚合和實體，以同一型別、角色及規則比對未抑制的 `APDDD0002`。`applicable` 須有方法層級的 `evaluated`，`not-applicable` 另計為無適用方法。只有適用宣告、停用、遺漏或證據矛盾均須失敗。其他規則未提供執行證據時保留未知。 |
| 驗證規則生效 | 在隔離的測試專案使用相同分析器及儲存庫設定。對同一聚合，傳入 DateTimeOffset 應成功建置，改傳 TimeProvider 應只由 APDDD1031 阻擋。兩次都須查到該方法已檢查。這項對照只證明該規則及受測角色。 |

## 執行入口及資料歸屬

| 情境 | 操作與預期結果 |
| --- | --- |
| 前後端分離 | 從 YARP 載入 React 並送出 API 請求。與獨立前端主機比對靜態內容，直接向前端主機請求 API 無法取得產品資料。 |
| 保護服務入口 | Gateway 轉送 API 前移除用戶端提供的內部憑證，改用服務端的憑證。直接連至 API 的未驗證請求遭拒。 |
| 驗證資料 | 同一產品的兩筆變更競爭相同登錄修訂時，至多一筆成功。重送同一請求保留原結果，重啟仍可讀回。 |
| 登錄單一寫入者 | 由產品入口建立空產品，再由協作入口使用當前修訂改名。兩個入口讀到同一 ID、新名稱與同一登錄修訂。使用舊修訂重試新的改名操作應遭拒，名稱、待辦與行事曆修訂維持不變。 |
| 待辦與行事曆的寫入權 | 依[行事曆與待辦各自推進](../internal-mvp.md#登錄待辦與交付)檢查跨聚合並行與同聚合衝突。另以[隔離的舊格式資料](../../../../src/Tests/BoardPlanning.Tests/ProductBacklog/SprintCalendarMigrationTests.cs)驗證拆分後兩份修訂從原值起算，預設、期間、卡片指派、來源版本與回條可重讀。再次開啟時保留兩邊各自的後續變更。若拆分中途失敗，保留原資料供重試。 |
| 多卡連結原子性 | 同時選取同一產品的原生卡與外部觀察。送出前改變其中一張的版本，建立或補連整筆遭拒。讀回原工作及關聯，不得只增加其中一張。以新操作及有效版本送出，成功回條與選取快照一起可讀。 |
| 觀察及存檔各自寫入 | 依 [FT-S07](../source-catalog/catalog.test-spec.md#ft-s07) 在同一產品交錯替換觀察、發布副本、重送及讀回。目錄更新不能推進副本修訂或抹去原文，發布不得覆寫目錄或共用回條。 |
| 交付事實獨立 | 將一張 Story 移至完成，交付修訂及交付證據不變。記錄部署嘗試後，缺少獨立環境讀回時仍不得顯示已確認生效。 |
| 總覽唯讀 | 查詢 ProductOverview 前後核對工作、登錄、待辦及交付修訂不變。某產品讀取失敗時仍能查看其他產品，失敗者顯示資料缺口。 |

[ArchPrecept 對照測試](../../../../src/Tooling/Architecture/probe.mjs) · [本機驗收入口](../internal-mvp.md) · [本機建置](../../../../src/README.md)
