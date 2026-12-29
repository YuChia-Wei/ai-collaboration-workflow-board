# Workflow Board 產品規格

從[本機系統規格](system.spec.md)確認八項跨入口行為。使用者可依[說明書](../../Docs/system.md)與[情境清單](../../Docs/scenarios.md)核對。程式驗證見[整合測試規格](tests/service-integration.test-spec.md)及[各領域驗收對照](tests/internal-mvp.md)。

| 範圍 | 行為與介面 |
| --- | --- |
| 領域分類與一致性 | [限界上下文、聚合、實體、值物件與讀取模型](domain-map.md#領域分類規則) · [各入口的用詞](domain-map.md#使用者看到的名稱) |
| Web 操作與回饋 | [HTTP 入口](board-web/adapters/http.spec.md) · [工作紀錄持久化](board-web/adapters/persistence.spec.md) · [首頁、搜尋、對話框、任務卡與中斷復原](board-web/adapters/browser.spec.md) · [瀏覽器驗收](tests/board-web/browser.test-spec.md) |
| 產品登錄與待辦規劃 | [本機操作與驗收](local-board.spec.md) · [Board HTTP 契約](../../src/BC-Contracts/Board/README.md) |
| 原生規劃與 Sprint | [項目、Bug、同層排序及排期](portfolio/backlog/native-backlog.spec.md) |
| 生命週期、交付與環境 | [階段配置與工作轉換](portfolio/backlog/lifecycle-and-delivery.spec.md) · [交付追蹤](portfolio/backlog/lifecycle-and-delivery.spec.md#從交付追蹤核對成果) · [未關單提醒](portfolio/backlog/lifecycle-and-delivery.spec.md#完整交付後提醒未關閉的需求) |
| 產品總覽及工作關聯 | [跨產品讀取與 PBI／workflow](portfolio/product-board.spec.md) · [Planning 契約](../../src/BC-Contracts/Planning/README.md) |
| 工作流（工作協作） | [19 個命令、8 個查詢與各自的契約範例及驗收](collaboration/README.md) · [聚合](collaboration/workflow/entity/workflow.spec.md) · [命令接受與各命令](collaboration/workflow/behaviors/command-acceptance.spec.md) · [專案範圍](collaboration/queries/project-registry-and-scope.spec.md) · [查詢與快照](collaboration/queries/workflow-context.spec.md) |
| 接手與審閱 | [HTTP、CLI 與 MCP](collaboration/adapters/clients-and-access.spec.md) · [工作審閱](collaboration/adapters/workflow-review.spec.md) |
| 人工工作紀錄 | [聚合](board-human/workflow/entity/workflow.spec.md) · [操作](board-human/workflow/behaviors/commands.spec.md) · [閱讀文件](board-web/adapters/document-reading.spec.md) |
| ExternalSources · 來源觀察 | [外部需求觀察、選取及歷史](portfolio/product-board.spec.md#外部觀察與工作關聯) |
| ExternalSources · 來源存檔 | [唯讀固定目錄](source-catalog/queries/catalog.spec.md) · [固定副本、驗證及讀回](source-catalog/replica.spec.md) |
| 本機可攜工作紀錄 | [表單與權限](local-records/adapters/clients-and-storage.spec.md) · [操作](local-records/workflow/behaviors/commands.spec.md) · [查詢](local-records/workflow/behaviors/queries.spec.md) · [匯出、預檢及匯入](local-records/portability/export-restore.spec.md) |
| 本機互動效能（提案） | [操作時間、回覆量與記憶體效率](performance.spec.md) · [量測與判定](tests/performance.test-spec.md) |
| 驗收設計 | [情境與驗證範圍](tests/README.md) |
| Rust Web API 與原生桌面（獨立對照版） | [兩組對照與開發順序](../guides/rust-development.md) · [共同驗收](tests/product-registry-conformance.test-spec.md) · [桌面開發規格](desktop/rust.spec.md) · [平台驗收](tests/desktop.test-spec.md) |

[領域地圖](domain-map.md)說明各領域的寫入權。[MVP 驗收對照](tests/internal-mvp.md)列出本機實作、測試入口與證據範圍。GitHub Issues、Projects 與遠端部署的供應端串接安排在 MVP 驗收之後。
