# Workflow Board 本機系統規格

本規格定義同一份產品資料從規劃、執行、交接到交付時，各入口必須給出的共同答案。現行驗收對象為單機、單一私人資料空間的 .NET 版。操作步驟見[系統說明書](../../Docs/system.md)，實際例子見[七個使用情境](../../Docs/scenarios.md)。

規劃者管理產品與工作，執行者依授權承接任務，審閱者核對決策、文件及證據，維護者設定存取範圍、保存資料與復原。這些是使用情境中的責任。實際權限由部署模式、可信身分、所選入口的能力和資料範圍共同決定。

## SYS-01　選定產品與權限

1. 產品可以是空的，也允許同名。名稱只供顯示。建立、改名與跨入口查詢必須認得同一個產品 ID。兩個入口以相同登錄修訂競爭改名，只能有一個新名稱生效，另一方得到衝突。
2. 每次查詢、寫入、回條重取與重送都須依目前權限檢查目標。只讀部署不得因切換入口、提供寫入憑證或重送而取得新寫入權。操作內容中的自述身分不授權。
3. 每次切換產品或身分，先隔離前一範圍的選取、文件、草稿和待確認操作。A、B 同名或工作識別相同，也不能以 B 的回條確認 A 的寫入。
4. 首頁與搜尋只組合可讀內容，明列讀取失敗的產品，將未知、部分與已知零筆分開。讀摘要不推進任何業務修訂或取得任務承接權。

依據為[登錄與排程](local-board.spec.md)、[產品範圍](collaboration/queries/project-registry-and-scope.spec.md)、[總覽](portfolio/product-board.spec.md)與[存取](collaboration/adapters/clients-and-access.spec.md)。

## SYS-02　保存規劃與排程

原生 Epic、Feature、User Story、Task 依序形成階層，獨立 Bug 可連到同產品的 Story。同層排序保留其他項目的相對順序。各類型按其流程轉換，保留當時的階段、理由和處置。改設定不能抹去歷史。

一個產品有一份待辦與一份獨立行事曆。新增具名 Sprint 只推進行事曆修訂。期間不得重疊。排入或移出某張卡時核對該產品現有期間，推進待辦修訂及該卡版本，不替父子項一起改排。跨產品、非法轉換或修訂過期均不得部分更新。

詳見[需求與 Sprint](portfolio/backlog/native-backlog.spec.md)與[生命週期](portfolio/backlog/lifecycle-and-delivery.spec.md)。

## SYS-03　一次連結多種來源

工作流可以先獨立建立，也可一次連結多張卡。建立或補連時，在同一次提交中向原生待辦與來源觀察核對所有選取。任一項缺少、重複或過期，整批不生效。成功時工作流保存來源身分、當時標題、精確版本與關聯歷史，後續來源更新不回寫舊選取。解除使用已存版本，只推進工作流修訂。

[來源觀察與工作關聯](portfolio/product-board.spec.md#外部觀察與工作關聯)說明版本的意義。[SI-01 至 SI-03](tests/service-integration.test-spec.md)以兩個同名產品、同識別人工紀錄及三版公告驗證此邊界。

## SYS-04　執行、審閱與交接

- 協作工作由完整工作引用定位。規劃卡的 Task 與可認領的執行任務各自存在。任務可以先以無計畫依據的草稿保存。首版計畫為待處理任務建立新定義，保留原定義及已取消任務。啟動前須有可執行的任務。
- 承接綁定任務、定義版次、承接代次、計畫及可信操作者。接手者讀到前人的最新進度與證據，不能冒用舊承接。提交成果須逐項對應完成條件。完成任務、結束工作流與人類審閱各自判斷。
- 查摘要後以同一快照點讀任務、決策與指定版次文件。過期或缺漏要明示，禁止拿新內容填舊快照。交接保留已完成、剩餘工作、下一步與限制。讀取期間關聯改變時依[審閱規則](collaboration/adapters/workflow-review.spec.md)重取或停下。

[聚合](collaboration/workflow/entity/workflow.spec.md) · [命令與拒絕](collaboration/workflow/behaviors/command-acceptance.spec.md) · [查詢與快照](collaboration/queries/workflow-context.spec.md) · [任務讀取](collaboration/queries/read-task.spec.md)

## SYS-05　區分交付、部署與生效

依產品記錄交付政策、對象、範圍、納入或延期原因、產物及證明。草案與確認交付分開。部署嘗試指明環境、產物、結果及重試或回復關係。核對環境時依該環境獨立的版本觀察判斷。沒有讀回就保留未確認，其他環境的成功不能代替它。未關單提醒依[完整交付及適用條件](portfolio/backlog/lifecycle-and-delivery.spec.md#完整交付後提醒未關閉的需求)判定，查閱提醒不修改卡片。系統只登錄事實，沒有執行部署或向外部平台關單的副作用。

## SYS-06　保存紀錄與轉交資料

人工紀錄依範圍保存步驟、決策、版本文件、原文與證據。可攜紀錄另以產品及 namespace 隔離事件、回條、附件、角色與審閱資格。只容許合格的獨立審閱者核准。任何工作紀錄寫入不得變更同名協作工作。

轉交以一個 namespace 的固定截止點為界。預檢核對版本、歷史、識別、內容與完整性。還原只接受空目標及新的身分綁定，成功前須能讀回相同的歷史，失敗不得留下部分資料或覆寫現有目標。移除測試來源後，目標可由原修訂接續。匯出後的新事件須另行處理。

[人工紀錄](board-human/workflow/behaviors/commands.spec.md) · [可攜紀錄命令](local-records/workflow/behaviors/commands.spec.md) · [匯出及還原](local-records/portability/export-restore.spec.md)

## SYS-07　追溯外部來源

來源觀察可整批替換，保留涵蓋程度及觀察時間。來源存檔獨立提供唯讀固定目錄，以及經過清單、分塊與原始位元組核對的工作副本。未核對完成不得取代已發布版本。來源標示完成，只能說明當時的外部狀態。缺檔、驗證失敗及部分可解讀須可辨識，不能產生原生卡片、執行或審閱結果。

[兩個上下文](domain-map.md#externalsources-的兩個限界上下文) · [固定目錄](source-catalog/queries/catalog.spec.md) · [工作副本](source-catalog/replica.spec.md)

## SYS-08　確認操作結果與復原

| 觀察 | 系統與用戶端的責任 |
| --- | --- |
| 送出前 | 固定目標、預期修訂、此次意圖的操作識別及完整內容。業務寫入交由[所屬領域](domain-map.md)判斷。 |
| 接受 | 在操作的交易中一致保存必要狀態、關聯、事件與回條。核對目標及結果後重讀。回條只說明當時的操作。 |
| 明確拒絕 | 保留原業務狀態。已保存的拒絕按原請求重送仍得到相同結果。無效格式、未授權或服務故障不能據此推論已保存回條。 |
| 修訂或來源衝突 | 顯示目標與衝突，先重讀。決定採用不同內容或最新版本時產生新的操作識別。 |
| 逾時、回條缺失或無法核對 | 維持結果未知，先查原範圍。必要時在仍有權限下以原內容重送，不得換識別猜測重試。重送一次或多次都不得增加第二筆結果。 |
| 儲存中斷或重新啟動 | 不能只看見部分成功。重開同一份資料後，可依可讀範圍查回已提交的結果。各入口保留待確認請求的能力見[復原差異](../../Docs/system.md#回覆中斷時)。 |

操作識別的唯一範圍和回條形狀依對應契約。相同識別換內容不可當成重送成功。不得將所有領域的修訂合併成單一流水號。

## 現行介面與執行邊界

| 使用方式 | .NET 本機版的對應方式 |
| --- | --- |
| 瀏覽器與服務 | [同源 HTTP](board-web/adapters/http.spec.md) 經 YARP 分流前端、`/api` 及 `/mcp`。服務確認內部憑證與使用者範圍。前端不得直接開資料庫。 |
| 產品、待辦、排程、交付、觀察與工作關聯 | [Board HTTP](../../src/BC-Contracts/Board/README.md)、[Planning](../../src/BC-Contracts/Planning/README.md) 和 [MCP 產品工具](../../src/BC-Contracts/Board/mcp.md) 各自定義輸入。 |
| 協作 | [協作第 2 版](../../src/BC-Contracts/Collaboration/README.md)，使用 `local`、`personal`、產品 GUID、紀錄種類和工作識別。CLI、stdio 與 MCP HTTP 按探索到的能力操作。 |
| 來源 | [固定資料集](source-catalog/queries/catalog.spec.md) 由主機指定。[來源副本第 1 版](../../src/BC-Contracts/SourceReplica/README.md) 有獨立寫入、查詢與發布權。 |
| 工作紀錄 | 產品下的 `records/human` 及 [`records/local`](local-records/adapters/clients-and-storage.spec.md) 分開。[可攜封裝](../../src/BC-Contracts/WorkflowPortable/README.md) 只含選定的紀錄範圍。 |
| 組裝與持久化 | [五組核心與各自的 SQLite adapter](../design/board-architecture.md) 依操作共享必要交易。共同查詢由組裝端協調，領域不得直接寫入其他領域的狀態。 |

## 非功能條件與驗收界線

- 資料完整性依 SYS-01 至 SYS-08 的拒絕、重送、跨產品、重啟與來源停用結果判定。身分和用戶端輸入的邊界依[協作協定](tests/collaboration/protocol.test-spec.md)與[架構限制](tests/architecture/dependencies.test-spec.md)檢查。
- 互動須有可辨識的讀取、失敗、待確認和唯讀狀態，鍵盤與焦點依[瀏覽器規格](board-web/adapters/browser.spec.md)。可用性尚待手動核對的變體見[瀏覽器驗收表](tests/board-web/browser.test-spec.md#測試入口與尚待核對的變體)。
- 功能通過後再量 [PF-01 至 PF-07](performance.spec.md)。時間、大小、配置量、GC、工作集、回收後存活量及裝箱與拆箱檢查依[效能測試](tests/performance.test-spec.md)分開解讀。數值為本機提案。
- 本輪以[本機驗收對照](tests/internal-mvp.md)的已執行入口判定。舊 TypeScript／D1 資料接管、全產品跨版本搬移、遠端登入及部署均在[資料相容範圍](../../Docs/system.md#資料相容範圍)之外。其他語言的實作須另行證明相同行為。
