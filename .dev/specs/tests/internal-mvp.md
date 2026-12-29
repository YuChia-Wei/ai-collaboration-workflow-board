# 本機 MVP 驗收對照

[2026-12-28 整合驗收紀錄](../../guides/local-integration-2026-12-28.md)列出該次版本、實際通過的案例、量測結果與未驗範圍。

整合變更依[本機驗證指南](../../../src/README.md#驗證)，從 `src/` 依序執行 `npm run build` 和 `npm test`。若只跑 `dotnet test --solution Board.slnx` 和 `npm run test:acceptance`，會漏掉架構檢查與另外指定的 Node 測試。

功能驗證完成後，依[效能測試](performance.test-spec.md)另量工作首頁、搜尋、交付、人工紀錄、雙來源關聯、重送及改名競爭。一般測試涵蓋統計判定。實際延遲、回覆大小、記憶體配置、裝箱與拆箱對照須執行[本機效能量測](../../../src/README.md#本機效能量測)。

本頁列出可重跑的情境、判定依據及測試入口。表內 ID 指向[正式測試規格](README.md)或業務規則，僅對應該列明列的變體。執行結果以該次版本和測試輸出為準。瀏覽器腳本以 `node Tests/Acceptance/目錄/檔名.mjs` 執行，匯入的輔助函式由表內所列主腳本帶入。

單獨驗證 .NET 案例時，從 `src/` 指定測試專案和方法，並核對實際執行數。若篩選整份方案，.NET 10 SDK 會在其他專案沒有符合案例時回傳退出碼 8。以下指令只執行協作證據的日期驗證案例。

```powershell
dotnet test --project Tests/WorkflowCollaboration/WorkflowCollaboration.Tests/WorkflowCollaboration.Tests.csproj --filter-method "*ProgressEvidenceRejectsAnImpossibleDate*"
```

[Web 驗收情境](board-web/browser.test-spec.md)列出畫面操作、預期結果及[仍須另驗的變體](board-web/browser.test-spec.md#測試入口與尚待核對的變體)。例如 320 像素寬的來源副本空清單已有腳本，載有資料的窄版仍需另驗。

## 後端替換範圍

[整批入口](../../../src/Tests/Acceptance/run.mjs)預設執行直接 HTTP 加上原有 14 支驗收。傳入 [`--api`](../../../src/README.md#跨實作驗收)時，直接 HTTP 與原有 12 支共用指定執行檔，包含各腳本中的重啟。每支仍使用自己的測試資料與權限。下表按 `src/Tests/` 下的入口分類，未將輔助檔另算一次。

| 範圍 | 腳本 | 判讀 |
| --- | --- | --- |
| 直接後端（1） | `Conformance/ProductRegistry/run.mjs` | 只需後端與 Node，未經 YARP 或 UI。 |
| 登錄、規劃與交付（6） | `Acceptance/` 下的 `ProductRegistry/registry.mjs`、`ProductBacklog/` 內的 `backlog.mjs`、`browser.mjs`、`status-board.mjs`、`calendar-browser.mjs` 及 `Delivery/browser.mjs` | 保留 YARP 和現有前端。依案例切換規劃與唯讀身分，或模擬回應遺失。 |
| 入口、工作流與來源（6） | `Acceptance/` 下的 `Board/smoke.mjs`、`Board/clients.mjs`、`Board/core.mjs`、`Board/service-integration.mjs`、`WorkflowCollaboration/browser.mjs`、`SourceArchive/browser.mjs` | 依案例驗證 Gateway、現有客戶端、授權綁定、固定來源或 MCP。單項通過只支持該入口。 |
| 只適用現有 .NET 儲存（2） | [Board/mcp-http.mjs](../../../src/Tests/Acceptance/Board/mcp-http.mjs)、[WorkRecords/gateway.mjs](../../../src/Tests/Acceptance/WorkRecords/gateway.mjs) | 直接對 SQLite 內部表建立觸發器，後者也啟動 .NET 客戶端。整批替換時列明排除，單獨指定替換時拒絕。其餘 13 支通過不能代替這兩支的故障及復原證據。 |

## 登錄、待辦與交付

[PR-01～03](product-registry-conformance.test-spec.md) 以同一份操作歷史檢查桌面與 Web API。桌面工作區由方案測試執行，直接 HTTP 與經 YARP 的驗收由 `test:acceptance` 執行。單獨替換後端見[跨實作驗收](../../../src/README.md#跨實作驗收)。

[產品登錄瀏覽器案例](../../../src/Tests/Acceptance/ProductRegistry/registry.mjs)依 [FT-U05](board-web/browser.test-spec.md#ft-u05) 檢查同名產品切換、窄版導覽、從新產品直接建立無關聯草稿及從最近開啟返回。依 [FT-U06](board-web/browser.test-spec.md#ft-u06) 檢查搜尋關閉後的焦點、選字跨出視窗、點遮罩保留編輯及回條未確認時的改名鎖定。[跨產品情境](../../../src/Tests/Acceptance/Board/core.mjs)核對部分讀取、待決篩選及搜尋直達連結。[待辦操作](../../../src/Tests/Acceptance/ProductBacklog/browser.mjs)涵蓋規劃入口、父子卡、排期及前進返回。協作與交付的真實提交、未確認回覆及復原仍分別驗證。

| 規格及情境 | 判定依據 | 測試入口 |
| --- | --- | --- |
| [產品登錄](../local-board.spec.md)與[協作專案](../collaboration/queries/project-registry-and-scope.spec.md)共用產品 | `project.create` 後從登錄端改名，舊版 `project.rename` 被拒。兩端都讀到第 2 版。以第 2 版改名成功後仍能查回原登錄回條與協作拒絕。 | [SqliteCollaborationTests](../../../src/Tests/WorkflowCollaboration/WorkflowCollaboration.Tests/SqliteCollaborationTests.Projects.cs) 的 `ProjectAndRegistryUseOneProductRevisionAndKeepTheirOwnReceipts` |
| 同一登錄修訂競爭、重啟與重送 | 獨立 SQLite 連線競爭改名，恰一個勝出。另核對重開資料庫後仍能找回原回條。 | [ProductRegistrySqliteTests](../../../src/Tests/ProductPlanning/ProductPlanning.Tests/ProductRegistry/ProductRegistrySqliteTests.cs) 的 `Should_allow_exactly_one_winner_when_renaming_concurrently_on_real_sqlite`、`Should_preserve_idempotency_across_subsequent_mutations_and_reopen_in_sqlite`，另見 [HTTP 與瀏覽器](../../../src/Tests/Acceptance/ProductRegistry/registry.mjs) |
| [原生階層與 Sprint](../portfolio/backlog/native-backlog.spec.md) | 核對允許的父子型別、跨年與閏年的含首尾日期。前一期在既有開始日前一天結束可接受，共用一天則拒絕且修訂不變。另驗具名期間的空字串、160／161 字、日期上限及不重疊時的重複識別。從 Feature 上行至 Epic 再下行至 Story，重新整理仍開啟同一張 Story。 | [BacklogHierarchyTests](../../../src/Tests/ProductPlanning/ProductPlanning.Tests/ProductBacklog/BacklogHierarchyTests.cs) 的 `Should_enforce_typed_hierarchy_matrix_against_spec_oracle_in_real_sqlite`、[BacklogSprintBoundaryTests](../../../src/Tests/ProductPlanning/ProductPlanning.Tests/ProductBacklog/BacklogSprintBoundaryTests.cs) 的 `Should_calculate_inclusive_sprint_end_date_matching_calendar_oracle_across_year_and_leap_boundaries`、[瀏覽器導覽](../../../src/Tests/Acceptance/ProductBacklog/browser.mjs) |
| 第一張需求 | 空白待辦可選 Epic、User Story 或 Bug。從 Story 開始時一次建齊缺少的上層，開啟新卡。另驗沿用 Epic、只替 Story 排期、父項錯誤與無效排期不會留下部分資料。 | [StoryCreationTests](../../../src/Tests/ProductPlanning/ProductPlanning.Tests/ProductBacklog/StoryCreationTests.cs)、[空白待辦及排程](../../../src/Tests/Acceptance/ProductBacklog/calendar-browser.mjs) |
| 待辦階層與直屬子項 | 展開與收合 Epic，從父列新增 Feature，回到 Epic 直接看到兩張子卡。確認跨層拖放不寫入、同層可移前或移至末端。從狀態看板沿父子關係切換類型，關閉一張 Feature 後，Epic 顯示已關閉 1 / 2。另驗同名 Feature 重排後仍可依建立時間選回同一張卡。窄螢幕及唯讀狀態仍可導覽。 | [階層操作](../../../src/Tests/Acceptance/ProductBacklog/hierarchy.mjs)、[待辦瀏覽器](../../../src/Tests/Acceptance/ProductBacklog/browser.mjs) |
| [FT-U08](board-web/browser.test-spec.md#ft-u08) 狀態看板 | 依自訂流程分欄，合法拖曳直接轉換，非法拖放、唯讀及取消不寫入。另驗鍵盤與窄螢幕的移動選項、Bug 特殊處置與交付欄登錄。 | [狀態卡片](../../../src/Tests/Acceptance/ProductBacklog/status-board.mjs) |
| [一次建立 Sprint](../portfolio/backlog/native-backlog.spec.md#產品的-sprint-規劃) | 核對日期與星期雙向連動、週數與起訖日預覽、保留名稱、重疊提示及下一期建議。調整週期後直接建立，只影響本期。勾選「將週數與起始星期設為產品預設」後，一次送出同時新增期間與更新預設，既有日期不變。成功只增加一次行事曆修訂、取得一張回條，重送不重複套用。重疊或行事曆修訂衝突時，本次操作不得新增期間或改寫預設。 | [Sprint 邊界](../../../src/Tests/ProductPlanning/ProductPlanning.Tests/ProductBacklog/BacklogSprintBoundaryTests.cs)、[待辦瀏覽器](../../../src/Tests/Acceptance/ProductBacklog/browser.mjs) |
| [FT-U07](board-web/browser.test-spec.md#ft-u07) 批次建立與週期調整 | 由設定進入排程，預覽跨年的三期後一次建立。只改中間一期，確認不重疊、不動後期與預設。改選本期及之後，核對重排消除空檔並更新預設。確認需求仍在原期、回覆遺失後重試只推進一次行事曆修訂。另驗第一期單獨前移、52 與 53 期邊界、尾期失敗與並行操作。 | [SprintCalendarTests](../../../src/Tests/ProductPlanning/ProductPlanning.Tests/ProductBacklog/SprintCalendarTests.cs)、[SprintSeriesTests](../../../src/Tests/ProductPlanning/ProductPlanning.Tests/ProductBacklog/SprintSeriesTests.cs)、[空白待辦及排程](../../../src/Tests/Acceptance/ProductBacklog/calendar-browser.mjs) |
| [行事曆與待辦各自推進](../portfolio/backlog/native-backlog.spec.md#產品的-sprint-規劃) | 兩個連線從同一產品快照分別修改卡片說明、建立 Sprint。兩者皆成功，兩份修訂各加一。改成以同一行事曆修訂建立兩個互不重疊的期間，只能一筆成功。排入、換期及移出後比對兩期內容與行事曆修訂不變。跨聚合重用同一操作 ID 不得覆寫原回條。 | [SprintCalendarIsolationTests](../../../src/Tests/ProductPlanning/ProductPlanning.Tests/ProductBacklog/SprintCalendarIsolationTests.cs)、[HTTP](../../../src/Tests/Acceptance/ProductBacklog/backlog.mjs)、[待辦瀏覽器](../../../src/Tests/Acceptance/ProductBacklog/browser.mjs) |
| [階段與交付](../portfolio/backlog/lifecycle-and-delivery.spec.md) | 重開 Bug 保留先前分流紀錄。交付確認保留當時受領人、版本與證據。環境讀回要能區別已確認產物與未確認的新嘗試。 | [BacklogReopenAndLifecycleTests](../../../src/Tests/ProductPlanning/ProductPlanning.Tests/ProductBacklog/BacklogReopenAndLifecycleTests.cs) 的 `Should_preserve_bug_duplicate_history_and_linked_items_when_reopening_and_reclosing_bug`、[DeliveryEvidenceTests](../../../src/Tests/Delivery/Delivery.Tests/DeliveryEvidenceTests.cs) 的 `Confirmed_scope_preserves_selected_title_version_policy_evidence_and_recipient`、`Environment_readback_is_scoped_and_reports_an_unconfirmed_newer_attempt` |
| [FT-U11](board-web/browser.test-spec.md#ft-u11) [交付範圍與跨環境追溯](../portfolio/backlog/lifecycle-and-delivery.spec.md) | 從需求進入，交付一項、延期另一項。先存交付再建立 QA，查核新版，正式環境失敗後重試仍待核對。回復保留原部署來源及查核結果。另一個對象的同版本部分交付不會共用這筆部署。另核對窄版、唯讀、跨產品拒絕與既有獨立紀錄重送。 | [交付操作](../../../src/Tests/Acceptance/Delivery/browser.mjs)、[範圍限制](../../../src/Tests/Delivery/Delivery.Tests/DeliveryEvidenceTests.cs)、[儲存與重送](../../../src/Tests/Delivery/Delivery.Tests/DeliveryPersistenceTests.cs) |
| [FT-U12](board-web/browser.test-spec.md#ft-u12) [完整交付後的未關單提醒](../portfolio/backlog/lifecycle-and-delivery.spec.md#完整交付後提醒未關閉的需求) | 交付與核對版本先後皆可。同筆交付與部署須直接列為整項，排除其他交付、部分成果及較新的未核對嘗試。驗證連結直達、唯讀、關閉後移除與重開再現，同時確認提醒沒有寫入。 | [提醒條件](../../../src/Tests/Delivery/Web/closure-reminders.test.mjs)、[實際操作](../../../src/Tests/Acceptance/Delivery/browser.mjs) |
| [交付契約](../../../src/BC-Contracts/Planning/README.md)的兩個讀取入口 | 草案提交後中斷回覆，重載並恢復後只建立一筆交付。核對 `evidence_kind`、`primary_environment_id` 及 `/planning` 內的 delivery 與 `/delivery` 完整回應相等。 | [Delivery/browser.mjs](../../../src/Tests/Acceptance/Delivery/browser.mjs) |

## 協作、關聯與客戶端

| 規格及情境 | 判定依據 | 測試入口 |
| --- | --- | --- |
| [原生與外部 PBI](../portfolio/product-board.spec.md)快速建立工作 | 首次提交成功後截斷回應。原生卡關閉、切換及新增操作受限，恢復時比對兩次請求的網址與原文，查詢只有一個新工作。外部項目另驗兩個儲存庫相同編號的選取與移除後歷史。 | [WorkflowCollaboration/browser.mjs](../../../src/Tests/Acceptance/WorkflowCollaboration/browser.mjs) 呼叫 [verifyPlanningLinks](../../../src/Tests/Acceptance/WorkflowCollaboration/planning-browser.mjs) |
| [工作詳情](../collaboration/adapters/workflow-review.spec.md)、[CQ-03](../collaboration/queries/workflow-context.spec.md) | 讀取規劃後、讀上下文前由另一請求解除關聯，重讀後應為第 2 版且無可解除的舊卡。連續兩次版本競爭時須停止自動重讀，隱藏寫入與審閱操作。手動重讀取得第 4 版後才可操作。 | 同上 `verifyPlanningLinks` |
| [建立產品時回條無法寫入](architecture/dependencies.test-spec.md#執行入口及資料歸屬) | 真實資料庫拒絕回條時，HTTP 回傳 503、MCP 回報工具錯誤。確認產品不存在，恢復後同一請求成功並可重送。 | [HTTP 與 MCP](../../../src/Tests/Acceptance/Board/mcp-http.mjs) |
| [協作改名與登錄交易](architecture/dependencies.test-spec.md#執行入口及資料歸屬) | 略過協作回條，從登錄端仍讀到原名與修訂，重送成功後只改一次。 | [SqliteCollaborationTests](../../../src/Tests/WorkflowCollaboration/WorkflowCollaboration.Tests/SqliteCollaborationTests.Projects.cs) 的 `MissingProjectReceiptRollsBackTheProductRenameAndCanBeRetriedIdempotently` |
| [FT-Q04](collaboration/queries.test-spec.md#ft-q04) 分頁與隔離 | 在第 20 版將 25 個任務分成 20 筆和 5 筆，末頁無游標。跨 owner、store、工作或集合使用游標都遭拒。進到第 21 版後舊游標過期。另用第二筆交接加上回應欄位後超限，預期 `limit_exceeded`，不能回傳停滯的空頁。 | [SqliteCollaborationTests](../../../src/Tests/WorkflowCollaboration/WorkflowCollaboration.Tests/SqliteCollaborationTests.Queries.cs) 的 `ContextPageRejectsAnotherWorkflowOrSectionAndExpiresOnTheNextChange`、`ContextPageRejectsASingleHandoffThatCannotFitWithItsEnvelope` |
| [CD-09](../collaboration/workflow/entity/workflow.spec.md)、[UC-16](../collaboration/workflow/behaviors/open-decision.spec.md)、[UC-17](../collaboration/workflow/behaviors/resolve-decision.spec.md) 的容量邊界 | 依序提出 32 個阻擋同一任務的問題。查詢 limit 為 1 時仍讀到全部 32 個阻擋 ID。第 33 個被拒且重送結果相同，工作修訂維持 34。解決一個再以新操作提出，總數 33、待決阻擋 32。 | [SqliteCollaborationTests](../../../src/Tests/WorkflowCollaboration/WorkflowCollaboration.Tests/SqliteCollaborationTests.Decisions.cs) 的 `PendingDecisionLimitPreservesAReadableTaskAndResolutionFreesCapacity` |
| [UC-02](../collaboration/workflow/behaviors/revise-plan.spec.md)、[CD-09](../collaboration/workflow/entity/workflow.spec.md) 的雙向引用 | 已有 32 個阻擋，另有一個只阻擋結案的問題。新任務定義加入同一個阻擋只計一次，另引用第 33 個問題則拒絕整份計畫。豁免一個原問題後，可再修訂計畫引用新問題。 | [SqliteCollaborationTests](../../../src/Tests/WorkflowCollaboration/WorkflowCollaboration.Tests/SqliteCollaborationTests.Decisions.cs) 的 `RevisionCountsEachPendingBlockerOnceAndWaiverFreesItsSlot` |
| [FT-I03](collaboration/workflow/invariants.test-spec.md#ft-i03) 承接失敗 | 認領 T1 時在提交前阻止回條寫入。預期 `storage_unavailable`、快照不變、原操作結果 unknown。解除故障後重送原文，才取得第一代承接。 | [SqliteCollaborationTests](../../../src/Tests/WorkflowCollaboration/WorkflowCollaboration.Tests/SqliteCollaborationTests.cs) 的 `FailedClaimBeforeCommitPreservesSnapshotAndCanRetryTheSameOperation` |
| [BA-05](../collaboration/adapters/command-repository.spec.md) 提交失敗與競爭 | 使用修訂計畫命令，讓 SQLite 分別略過文件、工作狀態、事件、回條之一。預期 `storage_unavailable`、原修訂及事件保留、沒有新文件、操作結果 unknown。解除故障後重試同一請求才進到第 2 版。 | [SqliteCollaborationTests](../../../src/Tests/WorkflowCollaboration/WorkflowCollaboration.Tests/SqliteCollaborationTests.cs) 的 `SkippedWriteRollsBackPlanAndLeavesOperationRetryable`，另有 `CompetingWritesAtOneRevisionPersistOneUpdateAndOneRejection` 驗證競爭 |
| [協作命令授權](../collaboration/workflow/behaviors/command-acceptance.spec.md)與[釋出承接](../collaboration/workflow/behaviors/release-task.spec.md) | 分別以規劃、管理、執行、決策的最小授權核對命令。唯讀的原承接者不得釋出或阻擋工作，管理者可以代為處理。指定決策者仍需決策權。 | [WorkflowScenarios](../../../src/Tests/WorkflowCollaboration/WorkflowCollaboration.Tests/WorkflowScenarios.cs) 的 `PlanningManagementAndExecutionRequireSeparateGrants`、`ManagerMayEndAnothersAssignmentButAReadOnlyHolderCannot`、`OnlyTheRequiredDeciderCanRemoveAPendingBlock` |
| [FT-C02](collaboration/workflow/commands.test-spec.md#ft-c02) 分次建立計畫 | 待處理、已取消任務起初均無計畫依據。首版計畫只給前者新定義，兩張卡的舊版均保留。新增任務的交付要求若另引舊任務或計畫，拒絕且不改動既有工作。 | [WorkflowScenarios](../../../src/Tests/WorkflowCollaboration/WorkflowCollaboration.Tests/WorkflowScenarios.cs) 的 `FirstPlanBindsOnlyPendingDraftTasksAndKeepsCancelledWorkUnchanged`、`TaskOnlyAdditionMustUseCurrentPlanAndCannotChangeThePlanOrOtherTasks` |
| [FT-Q11](collaboration/queries.test-spec.md#ft-q11) 多筆外部引用 | 兩份工作流可引用相同的 PBI416 與 PBI417。已知與未知欄位按輸入保留，只有未解析的 PBI417 列為缺漏。 | [領域案例](../../../src/Tests/WorkflowCollaboration/WorkflowCollaboration.Tests/WorkflowScenarios.cs)與 [core.mjs](../../../src/Tests/Acceptance/Board/core.mjs) 的 `thenEachHandoffIdentifiesOnlyTheUnresolvedReference` |
| [FT-P03](collaboration/protocol.test-spec.md#ft-p03) 輸入與讀回 | 先驗有效樣本，再逐欄改值或省略。草稿計畫、定義與摘要的依據、進度可明列 null。承接及成果必須指向確切計畫。 | [JSON Schema 2020-12 案例](../../../src/Tests/WorkflowCollaboration/Contracts/required-fields.test.mjs)，涵蓋宣告形狀，服務實際拒絕另由入口案例驗證。 |
| 工作與任務操作 | 從頁首開始整份工作後，開啟一張可承接的任務卡，認領、回報進度及提交成果都應作用於該卡。關閉任務詳情後焦點回到原卡片。從「交接紀錄」新增交接與檢查點，從「決策與依據」處理待決問題與文件。 | [協作瀏覽器](../../../src/Tests/Acceptance/WorkflowCollaboration/browser.mjs) |
| [FT-U10](board-web/browser.test-spec.md#ft-u10) 任務卡新增與拖曳 | 按「待開始」欄的 ＋ 建立任務。工作啟動後，將可承接的卡拖到「進行中」直接認領。從「進行中」拖回「待開始」須填交接，拖到「受阻」須填原因與交接，拖到「已完成」須逐項填成果。從「受阻」拖回「待開始」須填解除方式。需填資料的操作只有儲存成功才移動，未送出或遭拒時仍在原欄。 | [協作瀏覽器](../../../src/Tests/Acceptance/WorkflowCollaboration/browser.mjs)帶入[拖曳情境](../../../src/Tests/Acceptance/WorkflowCollaboration/task-moves-browser.mjs) |
| 工作流與工作紀錄 | 從工作流及任務詳情可回同產品清單。驗證直接連結、上一頁、未儲存草稿及未確認操作。從[人工紀錄](board-human/workflow/commands.test-spec.md#ft-h11)開啟同產品工作流會另開分頁，紀錄表單仍保留文字。 | [工作流瀏覽器](../../../src/Tests/Acceptance/WorkflowCollaboration/browser.mjs)、[紀錄瀏覽器](../../../src/Tests/Acceptance/WorkRecords/gateway.mjs) |
| [FT-U09](board-web/browser.test-spec.md#ft-u09) 工作流草稿與任務 | 從需求建立工作流後可依名稱開啟，預設訊息不顯示識別碼，展開可查驗。先建立任務再寫計畫，確認草稿中任務可讀，首版計畫補齊任務依據。已有計畫後再加任務不新增計畫版本。 | [協作瀏覽器](../../../src/Tests/Acceptance/WorkflowCollaboration/browser.mjs)、[跨客戶端接手](../../../src/Tests/Acceptance/Board/core.mjs) |
| 計畫、任務與文件讀回 | 單存計畫後重開可讀原文。新增任務留空 ID 時仍建立任務，缺少必要內容時禁止送出。進出 JSON 保留捲動位置和表單內容。獨立追加的文件重整後仍可從「決策與依據」讀回，規劃摘要只帶最新文件參照和用途。 | [協作瀏覽器](../../../src/Tests/Acceptance/WorkflowCollaboration/browser.mjs)、[SQLite 摘要](../../../src/Tests/WorkflowCollaboration/WorkflowCollaboration.Tests/SqliteCollaborationTests.Queries.cs) 的 `PlanningOverviewExposesOnlyTheLatestDocumentReferenceAndPurpose` |
| [FT-C09、FT-C14、FT-C18](collaboration/workflow/commands.test-spec.md#ft-c09) 與審閱 | 同一工作依序計畫、承接、交接、完成，核對文件雜湊及成果。瀏覽器另驗審閱草稿包含精確修訂、仍為 unsent，下載不推進工作修訂。 | [WorkflowScenarios](../../../src/Tests/WorkflowCollaboration/WorkflowCollaboration.Tests/WorkflowScenarios.cs) 的 `PlanClaimAndCompletionRecordSpecificEvidenceWithoutAdvancingOtherFacts` 及 [協作瀏覽器](../../../src/Tests/Acceptance/WorkflowCollaboration/browser.mjs) |
| [FT-P01、FT-P02](collaboration/protocol.test-spec.md#ft-p01) 的原始訊息 | .NET 對照固定契約向量。另啟 MCP stdio 子程序，在建立專案的原始請求中送出跳脫後重複鍵、`0e0`、`-0`，並將 [14 個非法向量](../../../src/BC-Contracts/Collaboration/vectors.json)逐一寫入 `expected_revision`。17 筆皆須回 JSON-RPC `-32700`，產品仍查無資料，後續工具探索成功。 | [CollaborationWireTests](../../../src/Tests/WorkflowCollaboration/WorkflowCollaboration.Tests/CollaborationWireTests.cs) 的 `CanonicalEncodingAndDigestMatchIndependentWireVectors`、`MalformedMessagesCannotBeDigestedAsAcceptedInput`，以及 [Board.Browser/clients.mjs](../../../src/Tests/Acceptance/Board/clients.mjs) 的 `spawnSync` 原始輸入 |
| [FT-P07](collaboration/protocol.test-spec.md#ft-p07) 與跨程序接手 | 核對撤銷、過期、同一綁定換憑證及不同身分重送。另從首頁開啟原生卡所連工作，CLI 重送、獨立 MCP 讀回同一工作與修訂。Windows 另驗測試用 Credential Manager profile。 | [協作身分](../../../src/Tests/Acceptance/WorkflowCollaboration/browser.mjs)、[CLI 收據驗證及 MCP 工具權限](../../../src/Tests/Acceptance/Board/clients.mjs)、[跨領域接手](../../../src/Tests/Acceptance/Board/core.mjs)、[YARP 入口及唯讀模式](../../../src/Tests/Acceptance/Board/smoke.mjs) |
| [MCP 入口](../../../src/BC-Contracts/Board/mcp.md)與跨工具回條 | 從 YARP 完成初始化、探索、群組及呼叫。實際操作 26 個原生產品工具，核對待辦與行事曆各自的修訂、PBI 過期拒絕、交付與環境觀察。CLI 及 stdio 與 HTTP 重送共用回條，錯誤目標不得確認成功。 | [Board.Browser/mcp-http.mjs](../../../src/Tests/Acceptance/Board/mcp-http.mjs) 使用原始 HTTP、SDK、stdio 子程序與 CLI |
| [FT-Q05](collaboration/queries.test-spec.md#ft-q05) 跨承接者讀回與唯讀部署 | 直接連 API、不同來源及無效 bearer 會被拒絕。B 不能代報 A 的進度。B 接手後依摘要和快照讀回 A 第二次回報的摘要、E1、時間及作者。唯讀重啟時兩種身分均不能寫入。恢復寫入後 B 提交成果，判定屬 B，進度仍屬 A。 | [mcp-http.mjs](../../../src/Tests/Acceptance/Board/mcp-http.mjs) 的 `givenAliceReportsTwiceAndReleases`、`whenBobTakesOver`、`thenCompletionAndProgressKeepTheirAuthors` |

## 工作紀錄與還原

[WorkRecords/gateway.mjs](../../../src/Tests/Acceptance/WorkRecords/gateway.mjs) 啟動本機服務及獨立客戶端，也會執行 [record-forms.mjs](../../../src/Tests/Acceptance/WorkRecords/record-forms.mjs) 的表單情境。下列 .NET 方法分成[人工與審閱](../../../src/Tests/WorkRecords/WorkRecords.Tests/WorkRecordScenarios.cs)、[交易與持久化](../../../src/Tests/WorkRecords/WorkRecords.Tests/WorkRecordScenarios.Persistence.cs)以及[匯出還原](../../../src/Tests/WorkRecords/WorkRecords.Tests/WorkRecordScenarios.Archive.cs)。

| 規格及情境 | 判定依據 | 測試入口 |
| --- | --- | --- |
| [FT-H08、FT-H09](board-human/workflow/commands.test-spec.md#ft-h08)、[FT-U03、FT-U04](board-web/browser.test-spec.md#ft-u03) | 人工命令確認後遺失回應，重載查回原操作。兩份工作皆為第 1 版，切換時延遲第二份並回 503，舊表單消失，重新讀取後只有第二份內容。另驗寫入中斷及文件原文。 | `gateway.mjs`、`verifySelection`、`FT_H08_ZeroAffectedWorkflowRowsCannotPublishDocumentOrReceipt`、`FT_H09_ImmutableFinalAndOptionalTombstoneSurviveRestart` |
| [LR-01 至 LR-04、LR-08](../local-records/workflow/behaviors/commands.spec.md) 與[可攜表單及身分切換](local-records/workflow.test-spec.md#ft-l17) | 經瀏覽器建立、更新、增修步驟和保存證據，再從服務讀回來源、版本、順序、結果及證據識別。切至未授權範圍或清除憑證後，原紀錄與表單消失。匯出及還原後的原始文字仍保留整數 `9007199254740993`，payload 雜湊相同。 | `verifyRecordForms` |
| [FT-L01、FT-L02、FT-L14、FT-L15](local-records/workflow.test-spec.md) | CLI 與 MCP 交接 50 個步驟，讀回缺件、失敗證據及下一步，依原修訂追加事件。另驗外部連結精確比對、CLI 回應遺失與重試、並行寫入時工作及最後事件同版。 | `gateway.mjs` |
| [FT-X02 至 FT-X04](local-records/portability.test-spec.md#ft-x02) | 篡改雜湊、快照、回條、事件、角色或附件。預檢及還原須拒絕，目標沒有部分資料，原套件仍可匯入該目標。 | `FT_X02_X03_X04_TamperingIsRejectedBeforePublishingAnyTarget`、`FT_X04_BooleanIsNotARevisionEvenWhenItsNumericEquivalentWouldMatch` |
| [FT-X05](local-records/portability.test-spec.md#ft-x05) | 來源仍上線時還原到另一個實體庫，核對兩端 payload。關閉來源並移除原庫後，舊憑證得到 401，新憑證續寫第 56 版，舊事件不變。另在儲存層驗缺少綁定、附件位元組與原回條。 | `gateway.mjs` 的 `cutover.sqlite`、`FT_X05_RestoredArchiveKeepsBytesAndReceiptsAndCanContinueIndependently` |
| [FT-X06、FT-X07](local-records/portability.test-spec.md#ft-x06) | 交易中斷前後均不能見到部分還原。兩個 HTTP 請求競爭重試時狀態碼為 200、409，匯出等於原套件並可續寫。 | `gateway.mjs` 的 `second.sqlite` |

## 來源觀察與不可變副本

| 規格及情境 | 判定依據 | 測試入口 |
| --- | --- | --- |
| [SourceObservation](../portfolio/product-board.spec.md#外部觀察與工作關聯) | 同號卡依不同儲存庫分開。重開資料庫仍可分辨未知與完整零筆，拒絕舊修訂不改變已接受的觀察。 | [ObservationTests](../../../src/Tests/ExternalSources/SourceObservation.Tests/ObservationTests.cs) |
| [FT-S07](source-catalog/catalog.test-spec.md#ft-s07) 跨上下文隔離 | 交錯寫入相同產品，分別讀回目錄和副本的修訂、回條及原文。 | [ReplicaRoundTripTests](../../../src/Tests/ExternalSources/SourceArchive.Tests/ReplicaRoundTripTests.cs) 的 `Observation_and_archive_keep_independent_revisions_and_receipts_for_the_same_product` |
| [FT-S01 至 FT-S03](source-catalog/catalog.test-spec.md#ft-s01) | 固定資料集含 201 個工作、1,752 個文件及 20 個狀態未記錄的工作。核對分頁摘要、ISSUE-354 去重、原始時間、歷史狀態及文件位元組。 | [FixedCatalogTests](../../../src/Tests/ExternalSources/SourceArchive.Tests/FixedCatalogTests.cs) 的 `List_Query_Facets_Pagination_Excludes_Documents_And_Matches_Unrecorded` 與 `Detail_And_Document_Preserve_Exact_Bytes_Metadata_Deduplication_And_Hash_Isolation` |
| [來源目錄](../source-catalog/queries/catalog.spec.md)的下一步 | 交接、進行中任務、文件、其他任務按優先序選取，列表與詳情一致。未解析任務保留來源資料，不列入可用任務。 | [FixedCatalogTests](../../../src/Tests/ExternalSources/SourceArchive.Tests/FixedCatalogTests.cs) 的 `Source_actions_follow_handoff_active_task_document_and_task_precedence_in_list_and_detail` |
| [來源副本](../source-catalog/replica.spec.md)的任務辨識與分頁 | 普通 JSON 日誌和 YAML 報告的根陣列不新增卡片。明確宣告、任務檔仍能辨識。超大單卡配合診斷資訊時核對回應上限、原識別與下一頁。 | [SourceBoardTests](../../../src/Tests/ExternalSources/SourceArchive.Tests/SourceBoardTests.cs) 的 `Root_arrays_require_a_task_file_but_explicit_declarations_work_elsewhere`、`Diagnostic_heavy_board_preserves_identity_and_makes_progress_when_a_single_card_exceeds_the_page` |
| [FT-S05、FT-S06](source-catalog/catalog.test-spec.md#ft-s05) 來源副本 | 320 × 780 空清單不出現整頁橫向捲動。另於 1280 × 800 匯入副本，中斷啟用回覆後查回原版本，驗證部分投影與下載位元組。 | [來源副本瀏覽器](../../../src/Tests/Acceptance/SourceArchive/browser.mjs) |
| 發布、固定版本與回條復原 | 從給定原始位元組建立 manifest，核對發布後的任務分頁、獨立競爭、原回條與下載內容。 | [ReplicaRoundTripTests](../../../src/Tests/ExternalSources/SourceArchive.Tests/ReplicaRoundTripTests.cs) 的 `Published_oversize_map_key_does_not_leave_a_permanent_empty_page`、`Only_one_competing_activation_advances_head_and_staged_versions_do_not_replace_published_data`、[用戶端](../../../src/Tests/ExternalSources/Web/source-replica-client.test.mjs) |

## 跨模組與寫入邊界

| 操作 | 獨立判定與入口 |
| --- | --- |
| [SI-01 至 SI-03](service-integration.test-spec.md) 同名產品的回條與關聯 | [service-integration.mjs](../../../src/Tests/Acceptance/Board/service-integration.mjs) 以過期選取驗證整批拒絕。成功建立後放棄接收回條本文，更新來源、重啟服務並從 CLI 經 MCP 重送。解除舊版關聯後，另查同名產品、人工紀錄和交付。 |
| 完成 Story、讀取交付與環境 | [core.mjs](../../../src/Tests/Acceptance/Board/core.mjs) 的 `verifyDeliveryIndependence` 核對待辦狀態與交付、環境證據分開。 |
| 查詢總覽時部分產品無法讀取 | [core.mjs](../../../src/Tests/Acceptance/Board/core.mjs) 以 `beforeOverview` 比較查詢前後的規劃快照，並核對產品的錯誤提示。 |
| 同時建立或補連原生與觀察卡片 | [planning-browser.mjs](../../../src/Tests/Acceptance/WorkflowCollaboration/planning-browser.mjs) 的 `verifyPlanningLinks` 驗證同批卡片必須一起成功或一起拒絕。 |
| 來源副本的命令、查詢及唯讀權 | [ReplicaRoundTripTests](../../../src/Tests/ExternalSources/SourceArchive.Tests/ReplicaRoundTripTests.cs) 的 `Wrong_route_and_read_only_access_cannot_start_a_replica` 核對錯誤方向與唯讀身分遭拒，並以相同命令確認合法寫入仍可執行。 |

## 證據範圍

- FT-Q05 的重啟案例讀取當前快照。歷史版次若已過期，服務應明確拒絕。此案例未要求永久保留所有快照。
- FT-Q04 的 owner、store 隔離由單人本機服務拒絕其他範圍的讀取。MCP 驗收包含實際 stdio 子程序與經本機 YARP 的 Streamable HTTP。外部 OAuth、多租戶登入及線上 Agent 平台連線另行驗證。
- 可攜還原驗證單一 namespace 的工作紀錄。全產品資料的匯出還原、外部 GitHub Issues 與 Projects 寫入、OAuth2、實際部署與環境供應端均未由上述情境驗證。
