# Board 開發與設計紀錄規範

[開發文件](../README.md) · [Git 提交規範](git.md) · [測試設計案例](../design/engineering-practice.md)

## 從要改變的行為開始

- 先找對應的 [產品規則](../specs/README.md) 和既有 Issue。指出誰能改變哪項事實、用什麼識別與修訂、衝突後哪些內容必須不變。涉及多個入口時，列出它們共用的規則與各自的權限。
- 從畫面操作回看領域邊界。遇到同一件事得分次儲存、無關編輯互相衝突，或換個入口就改變用語與規則時，先重現使用者的操作。比較各限界上下文（Bounded Context）對同一名詞的意義，再檢查聚合根負責哪些規則、哪些事實必須同時成功、哪些只需引用識別。若問題來自領域邊界，連同後端、契約、畫面和驗收案例一起修正。參見[建立 Sprint 與替卡片換期](../design/product-evolution/native-scrum-backlog.md#sprint-節奏與工作歸屬)。
- 規格和程式不一致時，先核對產品決定、行為案例與實際入口。修正有證據支持的矛盾。若仍有兩種合理解讀，保留分歧及會改變判斷的例子。
- 新增或合併專案前，依[五組核心的取捨與重審條件](../design/decisions/README.md#為什麼從七組收束到五組)說明要限制的參考、交易與寫入者，比較留在同一程序集時的替代檢查。名詞、畫面或資料表數量無法決定專案數。每項能力僅維護一份現行契約。

## .NET 開發與審查

依[產品規格](../specs/README.md)和[技術決策](../design/decisions/README.md#技術選擇如何支撐產品)判斷要保留的行為。專案位置、編譯選項與套件版本分別查 [Board.slnx](../../src/Board.slnx)、[Directory.Build.props](../../src/Directory.Build.props) 和 [Directory.Packages.props](../../src/Directory.Packages.props)。

[AICF 的 .NET 知識包](../../.ai/core/knowledge/dotnet/README.md)供按需查閱。例如 Board 將測試放在 `src/Tests/`，沿用現有目錄及程式風格。[目錄範本](../../.ai/core/knowledge/dotnet/architecture/ddd-cqrs/project-structure.md)和 [C# 風格選項](../../.ai/core/knowledge/dotnet/core/csharp-conventions.md#retained-style-profile)需另有採用依據。

| 工作 | Board 的做法與驗證 | AICF 指引的適用範圍 |
| --- | --- | --- |
| 跨領域寫入 | 依[領域地圖](../specs/domain-map.md#跨範圍行為)找出寫入者。例如連結多張卡片時，在同一筆 SQLite 交易核對選取版本。任一卡片過期，工作、事件與關聯都不能部分寫入。 | Board 未採用[跨上下文只能用 MQ 的限制](../../.ai/core/knowledge/dotnet/architecture/ddd-cqrs/overview.md#retained-cross-context-restrictions)。單一 API 組裝五組核心，仍依[架構驗收](../specs/tests/architecture/dependencies.test-spec.md)限制專案參考與同組存取。 |
| 修改儲存介面 | [IProductRegistry](../../src/ProductPlanning/DomainCore/ProductPlanning.Applications/ProductRegistry/IProductRegistry.cs) 提供 `Change` 和 `FindReceipt`。改名後兩個入口應讀到同一修訂，並[各自查回原操作結果](../design/engineering-practice.md#兩個入口可以改同一個名稱)。 | [`FindByIdAsync` 和 `SaveAsync`](../../.ai/core/knowledge/dotnet/integration/persistence/repository-standards.md#aggregate-repository)是 AICF 特定的聚合儲存契約。Board 以 ArchPrecept 的 `repository` 角色辨識各介面，按專案用完整型別及組件逐一設定 `Role`，保留各自的 `Expected`。 |
| 傳入業務時間 | 由應用端傳入時間值。對受檢的聚合方法，傳入 `DateTimeOffset` 可編譯，改傳 `TimeProvider` 應由 `APDDD1031` 擋下。 | [ArchPrecept 指引](../../.ai/core/knowledge/dotnet/references/policy-rationale.md#archprecept-030-domain-integration)列出的預設是 `info`，[Board 設為 `error`](../../src/archprecept.repository.xml)。依[編譯與機械檢查](../specs/tests/architecture/dependencies.test-spec.md#編譯與機械檢查)核對角色及方法紀錄，僅有 `applicable` 無法證明已執行。 |
| 設計測試 | 既有 .NET 測試用 xUnit。依[實作案例](../design/engineering-practice.md)選擇測試層級。懷疑某個邊界漏測時，可另做[局部變異測試](../../src/README.md#選用的變異測試)。 | [測試指引](../../.ai/core/knowledge/dotnet/testing/test-standards.md)中的 BDDfy 和模擬函式庫預設各有採用條件。描述前提、動作和結果無須另裝套件。 |

### 專案與交易

同一業務範圍的 `DomainCore` 與 `Infrastructure` 在磁碟與方案使用相同路徑。測試專案放在 `Tests/<業務範圍>/`。新增或移動 `Tests/` 下的 Node 腳本時，依實際子目錄同步更新方案中的檔案位置。

每組 `.Sqlite` 只直接參考自己的 `.Applications` 與 `SqliteSupport`。依[儲存層決策](../design/decisions/README.md#五組儲存專案如何共用交易)，跨組操作由消費者說明需要的資料，`Board/Composition` 接上擁有者提供的讀寫方法，沿用呼叫端傳入的交易。不得把產品資料表移到連線輔助程式或組裝層。

[組裝專案](../../src/Board/Composition/WorkflowBoard.Composition/WorkflowBoard.Composition.csproj)以 `PrivateAssets="compile"` 隔離儲存實作。Web API 取得應用介面，可依 `DbException` 回報儲存錯誤。依[架構驗收](../specs/tests/architecture/dependencies.test-spec.md#編譯與機械檢查)核對還原結果，五組 adapter、SqliteSupport 和 SQLite 驅動的 DLL 必須能隨主機執行，且不得成為 Web API 的編譯參考。

### 用方法描述測試情境

單元測試使用 Given–When–Then。C# 用 `Given…`、`When…`、`Then…` 方法，Node 測試用對應的小寫開頭函式。不要用 3A、把三段改寫成註解，或把整個情境塞進一個輔助方法。測試名稱說明行為，主體要能讀出角色、前提、動作和可觀察的結果。

- Given 準備能改變判斷的狀態和資料。參數化案例可以由具名的 Given 資料方法提供反例。保留「同一產品」「修訂 1」或「兩個不同來源」這些關鍵差異。
- When 呼叫被測行為，保留結果或拒絕原因。需要歷史的情境可接續多組 When 與 Then，在下一步可能覆蓋證據前先檢查。
- Then 核對外部可觀察的結果，期望值來自契約或獨立範例。例外、SQL、JSON、時鐘和並行同步等細節留在相關方法或共用測試資料中。拒絕時也要檢查不該變的事實。

見[來源觀察單元測試](../../src/Tests/ExternalSources/SourceObservation.Tests/ObservationTests.cs)與[交付提醒](../../src/Tests/Delivery/Web/closure-reminders.test.mjs)。要證明交易、重開、競爭或舊格式相容時使用真實 SQLite 整合測試。要驗證使用者提交與恢復流程，從 [Tests/Acceptance](../../src/Tests/Acceptance) 的實際入口執行。分層說明每個結果可支持的判斷。

### 功能驗證後再量效能

先確定業務結果與失敗效果，依[本機驗證指南](../../src/README.md#驗證)完成整合驗證。需要評估效能時，再用相同資料規模與執行環境量測[關鍵操作](../specs/tests/performance.test-spec.md)，逐項核對正確性、延遲和回覆量。若有錯誤或逾時，保留失敗結果。比較版本時一併說明批次、競爭、暖身和儲存媒體。分開列出[待確認的目標](../specs/performance.spec.md)、實測結果與正式採用的要求。

#### 記憶體與裝箱

- 先跑功能測試，保留跨頁改名、序號、競爭、重送和失敗回復等行為。比較同一份 Release 量測程式在修改前後的結果。分開看服務端配置量（B/op）、GC 各代次數、暫停時間、回收後存活量和程序工作集。HTTP 本文、受控配置量與常駐記憶體分別回答不同問題。
- 檢查值型別經過 `object`、非泛型介面、LINQ 列舉、SQL 參數或純量結果時的 boxing／unboxing。以 IL 的 `box`、`unbox`、`unbox.any` 找位置，再以已暖身的實際呼叫與正反對照判斷成本。記下資料量、JIT 設定和執行緒範圍。不能用指令數推算配置量，也不能用單一執行緒的數值代表整次非同步 HTTP 操作。
- 例如 [產品名稱](../../src/ProductPlanning/DomainCore/ProductPlanning.Domains/ProductRegistry/Product.cs) 直接列舉 Unicode 純量值，保留 160 字元邊界。[事件序號](../../src/WorkRecords/Infrastructure/WorkRecords.Sqlite/SqliteWorkRecords.cs) 以具型別的讀取方法取得 64 位元整數。驅動需要物件參數時，若重用已裝箱的值，須說明合法範圍、常駐成本與使用量。不得無界保存修訂、使用者輸入或整頁回覆。
- 依[效能測試規格](../specs/tests/performance.test-spec.md)核對每個情境和針對性量測。遇到退步先找出具體配置來源，再決定是否值得增加複雜度。不能為減少配置而穿越領域直接存取資料、共用可變實體、放寬修訂檢查或拆開原有交易。短期回收後的差值無法單獨證明有無洩漏。

## Rust 開發與審查

在 Board 同時維護 .NET 與 Rust 時，先確認改動涉及哪一種風險。以下是本專案的檢查方式。[開發經驗](../design/rust-lessons.md)保留失敗案例及適用限制，[建置指南](../../src/README.md#rust-對照版)維護指令。業務預期仍以各領域契約為準。

| 改動 | 審查時要能回答的問題 | 對應檢查 |
| --- | --- | --- |
| Crate、feature 或平台相依 | 只建 API 會不會拉入 GUI？無 GUI 的桌面工作區還能執行嗎？跨領域寫入有沒有繞過 Composition？ | 核對 [workspace](../../src/Cargo.toml) 和[架構檢查](../../src/Tooling/Architecture/rust.mjs)，按入口分開看實際相依及建置結果。新增產品 crate 時同步核對受檢範圍。 |
| 共用業務或傳輸契約 | 兩個版本是否讀同一份輸入與預期？能否辨認測錯後端、重啟換庫或漏掉一個拒絕？ | 從 [PR](../specs/tests/product-registry-conformance.test-spec.md) 或 [SI](../specs/tests/service-integration.test-spec.md) 選相關情境。新情境沿用 `Tests/Conformance` 的分工。明確指定受測程式，分庫建歷史，同一次復原沿用原庫。依賴內部表名的故障注入留在各實作的測試轉接層。 |
| 寫入、回條、復原或遷移 | 哪些結果可以重送或清除意圖？查詢失敗、原決定矛盾時，什麼必須保留？ | 核對當前權限及操作所屬範圍。用真實 SQLite 驗證[中斷](../../src/Tests/Board/WorkflowBoard.Desktop.Tests.Rust/tests/interruption.rs)、[確認失敗](../../src/Tests/Board/WorkflowBoard.Desktop.Tests.Rust/tests/receipts.rs)或[升級回滾](../../src/Tests/Board/WorkflowBoard.Desktop.Tests.Rust/tests/upgrade.rs)。將確定的業務拒絕與儲存失敗分開斷言。 |
| 多視窗、背景工作或平台繫結 | 切換產品、撤權、關窗後，誰仍能收到回覆或改動資料？重用視窗識別後，舊操作還有效嗎？ | 核對[桌面情境](../specs/tests/desktop.test-spec.md)。有 `unsafe` 時交代執行緒、生命週期與回呼前提。分列程序內事件、原生視窗、系統輸入法、輔助技術與安裝包的證據，標明 OS 和未驗部分。 |

## Web 介面設計與審查

先選一段使用者要完成的工作。用 [`ui-ux-designer`](../../.agents/skills/ui-ux-designer/SKILL.md) 的 `design` 規劃流程，或用 `review` 唯讀檢視現有畫面。兩者都要交代從哪裡進入、如何辨認操作對象、什麼能證明成功，以及稍後如何找回結果。

| 決定 | Board 的依據與驗證方式 |
| --- | --- |
| 畫面用詞與操作位置 | 依[領域地圖](../specs/domain-map.md)和[Web 設計](../design/product-evolution/web-ui.md)辨認產品、需求、工作流與工作紀錄。對照桌面和窄版，檢查長名稱、縮放及螢幕鍵盤下能否辨認目標並完成主要操作。拖曳另有鍵盤或選單路徑。 |
| 關閉或返回 | 依[對話框規格](../specs/board-web/adapters/browser.spec.md#對話框與未儲存的內容)區分未修改、已修改和待核對。檢查初始焦點、Tab 範圍、Esc、關閉按鈕、遮罩和跨界拖曳，記下返回位置與保留的輸入。待核對期間不能用關閉動作繞過鎖定。 |
| 送出結果不明 | 依[各入口的復原規則](../specs/board-web/adapters/browser.spec.md#回覆中斷時)核對操作識別、修訂、回條及重讀結果。分清已拒絕、等待確認和已接受但畫面尚未更新。不得把某個入口的重載保證套到所有表單。 |

審查時記下觸發條件、看見的結果、對使用者的影響及如何重驗。由 [`test-designer`](../../.agents/skills/test-designer/SKILL.md) 將要驗證的行為對回[瀏覽器驗收情境](../specs/tests/board-web/browser.test-spec.md)，實作者在既有測試入口補上案例。截圖只能支持看得見的狀態，鍵盤與復原要有操作證據。若有模擬回覆，標明替換了哪一步，以及哪些結果由服務重新讀回。

列出尚未驗證的裝置與情境。另給使用者一個不提示控制項的試用任務，例如「替這個產品改名，連線中斷後，請找出它最後使用的名稱」。觀察能否找回同一產品並說明判斷依據。使用者驗收另行記錄。

## 依工作選工具

| 要確認的事 | Board 做法 | 缺少工具或結果不完整時 |
| --- | --- | --- |
| 從呼叫端找到定義與寫入路徑 | 優先用 codebase-memory-mcp 查符號及路徑。先確認索引屬於目前 repo，缺漏或過期時先更新。 | 用受版控檔案與實際呼叫點交叉核對。設定、字串和文件可以直接搜尋。空查詢本身無法排除引用。 |
| .NET 跨專案更名、搬移、合併與公開介面異動 | 先確認 Rider MCP 載入此 checkout 的 `src/Board.slnx`，可用時優先做語意引用、專案依賴與重構前後診斷。 | IDE 指向另一個工作目錄、無頭 CI 或缺少所需操作時，核對圖譜、方案檔、實際參考、編譯和受影響案例。記下未能驗證的部分。 |
| 產品是否真的能操作 | 依[本機指南](../../src/README.md)建置，從[驗收對照](../specs/tests/internal-mvp.md)選出真實入口及反例。 | 分開報告實跑、只讀取程式或規格、未執行的範圍。不得將靜態診斷換算成使用者操作通過。 |

多人或多代理同時變更時，先約定誰整合共用的方案、套件版本、組裝入口、契約和驗收指令。各自保留影響範圍和驗證結果。整合者確認被引用的檔案在該筆提交內已存在，並對合併結果執行建置與整合驗收。

## 什麼值得留在 .dev

| 變更 | 和實作一起檢視的資料 |
| --- | --- |
| 誰能寫入、哪些變更必須一起成功 | [領域地圖](../specs/domain-map.md)、產品規格、拒絕後的可觀察狀態 |
| 主機、依賴方向、資料儲存或信任邊界 | [架構圖原稿](../design/board-architecture.md)與[離線版本](../design/board-architecture.html)，標明編譯參考和執行期路徑的差異 |
| 使用者操作、重試、跨入口讀寫或接手時序 | [互動流程原稿](../design/board-journeys.md)與[離線版本](../design/board-journeys.html)，至少看得出成功與有意義的失敗分支 |
| 會影響未來選擇的領域或技術決定 | 在 `.dev/design/` 以具體場景說明選項、爭議、取捨、改變判斷的證據、目前採用方式與重審條件。保留仍有價值的替代方案與原決策適用範圍。 |

延續既有文件，讓新讀者能從索引到達。圖有變更時核對兩版的參與者、方向、條件和範圍，實際渲染 Mermaid，離線開 HTML 檢查窄螢幕與導覽。若替換方案，在決策說明交代舊前提何時失效，現行圖只顯示現況。不得保存憑證、私人對話逐字稿或不必要的機器路徑。

局部文案、無行為改變的修正可直接在原處處理。短例貼近規則，多條件交互作用用表格，跨主機或需控制先後順序時再獨立寫流程。同一份案例可以同時支持領域討論、規格及測試設計。

## 驗收與提交

先寫出能排除錯誤實作的預期，再選測試層級。期望值要有獨立來源。重送要檢查原回條和實際筆數，拒絕要檢查未改變的資料，畫面要從表單開始。整合變更依[本機驗證指南](../../src/README.md#驗證)執行。驗收紀錄交代目標版本、入口、命令、觀察、未覆蓋範圍。部署、外部供應端和使用者核可各自需要實際證據。

提交單位和測試先行的證據依 [Git 規範](git.md)處理。
