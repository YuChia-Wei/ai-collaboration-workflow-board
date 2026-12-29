# Rust 版開發與驗收紀錄

[開發交接](../guides/rust-development.md) · [共用案例](../specs/tests/product-registry-conformance.test-spec.md) · [資料歸屬](../specs/domain-map.md)

## 開發起點與責任

2026-12-29 抓取 origin/main 後，以 `9ab0f499420a43cc6f1961621da4e142cbc00a84` 建立 `feat/rust-board`。Debian 13 x86_64、Rust/Cargo 1.101.0、Node 24.22.3、.NET SDK 10.0.405。無圖譜工具，按受版控方案、路由註冊、實作與呼叫點核對。原 32 個 csproj、React、CLI、YARP 與 MCP 客戶端獨立保留。CLI 與 stdio 走既有 Node 客戶端，Web 整合仍要建置 .NET Gateway，直接驗收只需 Node 與已編譯的 API。

| .NET 對照入口 | Rust 對應責任 | 驗收依據 |
| --- | --- | --- |
| ProductRegistryService、SqliteProductRegistry | product-planning 的 product_registry、planning-sqlite | PR-01～03 |
| ProductBacklogService、SprintCalendar | 獨立待辦、行事曆修訂 | SYS-02 |
| ProductCatalog、SourceReplica | 觀察與存檔各有自己的修改權 | SYS-03、07 |
| Collaboration、Delivery、WorkRecords | 分別保存工作、交付、人工與可攜紀錄 | SI-01～03、SYS-04～06 |
| BoardStorage、WebApi、DesktopWorkspace | board-composition 組裝，同程序呼叫 | SYS-08、DT-01～11 |

## 儲存與競爭

Cargo 將同一組 Domain、Application 分成模組，兩者都不參考 SQLite 或介面。獨立 adapter crate 讓 Cargo 限制反向參考。若全放在主機內，就得另寫規則阻擋 SQL 進入業務邏輯，也無法只編譯共用核心。Composition 指定遷移順序。sqlite-support 管理連線和版本，資料表由對應 adapter 定義。rusqlite 內建 SQLite，建置需 C 編譯器，終端機器不必另裝 SQLite CLI。

每次新連線核對 application_id 和 user_version，兩入口使用不同識別。第一次建立或升版在同一筆 immediate 交易中執行，拒絕其他應用、較新版本及已有資料表的未知庫。預設回滾日誌，synchronous FULL，忙碌最多等三秒。產品 ID 和操作 ID 組成回條鍵。先比對原始結構化請求，再看目前狀態。保存未修剪名稱能辨認只差空白的請求，也代表資料檔含原始輸入，請限本人存取。狀態及拒絕或接受回條在同一交易提交。清單另存綁定頁長、末筆 ID 的不透明游標，不改業務修訂。

## 第一批實測

從 src 跑 `cargo test --workspace`，七項通過。planning-tests 的 pr_01_02_03 由空庫建立歷史，兩個執行緒競爭，重開時先查原操作，再逐一重送。隔離副本只將 recovered.revision 改成 4，查回時得到 3 而失敗，原檔重跑通過。鎖定、回條寫入錯誤、升級中斷、錯誤資料庫、Unicode 邊界各有額外檢查。這些結果不涵蓋磁碟斷電或作業系統安裝。
