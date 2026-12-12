# 本機 MVP 驗收對照

從 `src/` 執行 `npm run build`、`dotnet test Board.slnx`、`npm run test:acceptance`。`npm test` 可一次執行後兩項。首輪安裝、瀏覽器選擇及 YARP 入口見[本機指南](../../../src/README.md)。

本頁列出可重跑的情境、判定依據及測試入口。表內 ID 指向[正式測試規格](README.md)或業務規則，僅對應該列明列的變體。執行結果以該次版本和測試輸出為準。單獨驗證 .NET 案例可用 `dotnet test Board.slnx --filter "FullyQualifiedName~方法名稱"`。瀏覽器腳本以 `node Tests/目錄/檔名.mjs` 執行，匯入的輔助函式由表內所列主腳本帶入。

## 登錄、待辦與交付

| 規格及情境 | 判定依據 | 測試入口 |
| --- | --- | --- |
| [產品登錄](../local-board.spec.md)與[協作專案](../collaboration/queries/project-registry-and-scope.spec.md)共用產品 | `project.create` 後從登錄端改名，舊版 `project.rename` 被拒。兩端都讀到第 2 版。以第 2 版改名成功後仍能查回原登錄回條與協作拒絕。 | [SqliteCollaborationTests](../../../src/Tests/WorkflowCollaboration.Tests/SqliteCollaborationTests.cs) 的 `ProjectAndRegistryUseOneProductRevisionAndKeepTheirOwnReceipts` |
| 同一登錄修訂競爭、重啟與重送 | 獨立 SQLite 連線競爭改名，恰一個勝出。另核對重開資料庫後仍能找回原回條。 | [ProductRegistrySqliteTests](../../../src/Tests/BoardPlanning.Tests/ProductRegistry/ProductRegistrySqliteTests.cs) 的 `Should_allow_exactly_one_winner_when_renaming_concurrently_on_real_sqlite`、`Should_preserve_idempotency_across_subsequent_mutations_and_reopen_in_sqlite`，另見 [HTTP 與瀏覽器](../../../src/Tests/ProductRegistry/registry.mjs) |
| [原生階層與 Sprint](../portfolio/backlog/native-backlog.spec.md) | 核對允許的父子型別、跨年與閏年的含首尾日期。前一期在既有開始日前一天結束可接受，共用一天則拒絕且修訂不變。另驗具名期間的空字串、160／161 字、日期上限及不重疊時的重複識別。從 Feature 上行至 Epic 再下行至 Story，重新整理仍開啟同一張 Story。 | [BacklogHierarchyTests](../../../src/Tests/BoardPlanning.Tests/ProductBacklog/BacklogHierarchyTests.cs) 的 `Should_enforce_typed_hierarchy_matrix_against_spec_oracle_in_real_sqlite`、[BacklogSprintBoundaryTests](../../../src/Tests/BoardPlanning.Tests/ProductBacklog/BacklogSprintBoundaryTests.cs) 的 `Should_calculate_inclusive_sprint_end_date_matching_calendar_oracle_across_year_and_leap_boundaries`、[瀏覽器導覽](../../../src/Tests/ProductBacklog/browser.mjs) |
| [階段與交付](../portfolio/backlog/lifecycle-and-delivery.spec.md) | 重開 Bug 保留先前分流紀錄。交付確認保留當時受領人、版本與證據。環境讀回要能區別已確認產物與未確認的新嘗試。 | [BacklogReopenAndLifecycleTests](../../../src/Tests/BoardPlanning.Tests/ProductBacklog/BacklogReopenAndLifecycleTests.cs) 的 `Should_preserve_bug_duplicate_history_and_linked_items_when_reopening_and_reclosing_bug`、[DeliveryEvidenceTests](../../../src/Tests/Delivery.Tests/DeliveryEvidenceTests.cs) 的 `Confirmed_scope_preserves_selected_title_version_policy_evidence_and_recipient`、`Environment_readback_is_scoped_and_reports_an_unconfirmed_newer_attempt` |
| [交付契約](../../../src/BC-Contracts/Planning/README.md)的兩個讀取入口 | 草案提交後中斷回覆，重載並恢復後只建立一筆交付。核對 `evidence_kind`、`primary_environment_id` 及 `/planning` 內的 delivery 與 `/delivery` 完整回應相等。 | [Delivery.Tests/browser.mjs](../../../src/Tests/Delivery.Tests/browser.mjs) |

## 協作、關聯與客戶端

| 規格及情境 | 判定依據 | 測試入口 |
| --- | --- | --- |
| [原生與外部 PBI](../portfolio/product-board.spec.md)快速建立工作 | 首次提交成功後截斷回應。原生卡關閉、切換及新增操作受限，恢復時比對兩次請求的網址與原文，查詢只有一個新工作。外部項目另驗兩個儲存庫相同編號的選取與移除後歷史。 | [WorkflowCollaboration.Tests/browser.mjs](../../../src/Tests/WorkflowCollaboration.Tests/browser.mjs) 呼叫 [verifyPlanningLinks](../../../src/Tests/WorkflowCollaboration.Tests/planning-browser.mjs) |
| [工作詳情](../collaboration/adapters/workflow-review.spec.md)、[CQ-03](../collaboration/queries/workflow-context.spec.md) | 讀取規劃後、讀上下文前由另一請求解除關聯，重讀後應為第 2 版且無可解除的舊卡。連續兩次版本競爭時須停止自動重讀，隱藏寫入與審閱操作。手動重讀取得第 4 版後才可操作。 | 同上 `verifyPlanningLinks` |
| [FT-Q04](collaboration/queries.test-spec.md#ft-q04) 分頁與隔離 | 在第 20 版將 25 個任務分成 20 筆和 5 筆，末頁無游標。跨 owner、store、工作或集合使用游標都遭拒。進到第 21 版後舊游標過期。另用第二筆交接加上回應欄位後超限，預期 `limit_exceeded`，不能回傳停滯的空頁。 | [SqliteCollaborationTests](../../../src/Tests/WorkflowCollaboration.Tests/SqliteCollaborationTests.cs) 的 `ContextPageRejectsAnotherWorkflowOrSectionAndExpiresOnTheNextChange`、`ContextPageRejectsASingleHandoffThatCannotFitWithItsEnvelope` |
| [CD-09](../collaboration/workflow/entity/workflow.spec.md)、[UC-16](../collaboration/workflow/behaviors/open-decision.spec.md)、[UC-17](../collaboration/workflow/behaviors/resolve-decision.spec.md) 的容量邊界 | 依序提出 32 個阻擋同一任務的問題。查詢 limit 為 1 時仍讀到全部 32 個阻擋 ID。第 33 個被拒且重送結果相同，工作修訂維持 34。解決一個再以新操作提出，總數 33、待決阻擋 32。 | [SqliteCollaborationTests](../../../src/Tests/WorkflowCollaboration.Tests/SqliteCollaborationTests.cs) 的 `PendingDecisionLimitPreservesAReadableTaskAndResolutionFreesCapacity` |
| [UC-02](../collaboration/workflow/behaviors/revise-plan.spec.md)、[CD-09](../collaboration/workflow/entity/workflow.spec.md) 的雙向引用 | 已有 32 個阻擋，另有一個只阻擋結案的問題。新任務定義加入同一個阻擋只計一次，另引用第 33 個問題則拒絕整份計畫。豁免一個原問題後，可再修訂計畫引用新問題。 | [SqliteCollaborationTests](../../../src/Tests/WorkflowCollaboration.Tests/SqliteCollaborationTests.cs) 的 `RevisionCountsEachPendingBlockerOnceAndWaiverFreesItsSlot` |
| [FT-I03](collaboration/workflow/invariants.test-spec.md#ft-i03) 承接失敗 | 認領 T1 時在提交前阻止回條寫入。預期 `storage_unavailable`、快照不變、原操作結果 unknown。解除故障後重送原文，才取得第一代承接。 | [SqliteCollaborationTests](../../../src/Tests/WorkflowCollaboration.Tests/SqliteCollaborationTests.cs) 的 `FailedClaimBeforeCommitPreservesSnapshotAndCanRetryTheSameOperation` |
| [BA-05](../collaboration/adapters/command-repository.spec.md) 提交失敗與競爭 | 使用修訂計畫命令，讓 SQLite 分別略過文件、工作狀態、事件、回條之一。預期 `storage_unavailable`、原修訂及事件保留、沒有新文件、操作結果 unknown。解除故障後重試同一請求才進到第 2 版。 | [SqliteCollaborationTests](../../../src/Tests/WorkflowCollaboration.Tests/SqliteCollaborationTests.cs) 的 `SkippedWriteRollsBackPlanAndLeavesOperationRetryable`，另有 `CompetingWritesAtOneRevisionPersistOneUpdateAndOneRejection` 驗證競爭 |
| [協作命令授權](../collaboration/workflow/behaviors/command-acceptance.spec.md)與[釋出承接](../collaboration/workflow/behaviors/release-task.spec.md) | 分別以規劃、管理、執行、決策的最小授權核對命令。唯讀的原承接者不得釋出或阻擋工作，管理者可以代為處理。指定決策者仍需決策權。 | [WorkflowScenarios](../../../src/Tests/WorkflowCollaboration.Tests/WorkflowScenarios.cs) 的 `PlanningManagementAndExecutionRequireSeparateGrants`、`ManagerMayEndAnothersAssignmentButAReadOnlyHolderCannot`、`OnlyTheRequiredDeciderCanRemoveAPendingBlock` |
| [FT-C09、FT-C14、FT-C18](collaboration/workflow/commands.test-spec.md#ft-c09) 與審閱 | 同一工作依序計畫、承接、交接、完成，核對文件雜湊及成果。瀏覽器另驗審閱草稿包含精確修訂、仍為 unsent，下載不推進工作修訂。 | [WorkflowScenarios](../../../src/Tests/WorkflowCollaboration.Tests/WorkflowScenarios.cs) 的 `PlanClaimAndCompletionRecordSpecificEvidenceWithoutAdvancingOtherFacts` 及 [協作瀏覽器](../../../src/Tests/WorkflowCollaboration.Tests/browser.mjs) |
| [FT-P01、FT-P02](collaboration/protocol.test-spec.md#ft-p01) 的原始訊息 | .NET 對照固定契約向量。另啟 MCP stdio 子程序，在建立專案的原始請求中送出跳脫後重複鍵、`0e0`、`-0`，並將 [14 個非法向量](../../../src/BC-Contracts/Collaboration/vectors.json)逐一寫入 `expected_revision`。17 筆皆須回 JSON-RPC `-32700`，產品仍查無資料，後續工具探索成功。 | [CollaborationWireTests](../../../src/Tests/WorkflowCollaboration.Tests/CollaborationWireTests.cs) 的 `CanonicalEncodingAndDigestMatchIndependentWireVectors`、`MalformedMessagesCannotBeDigestedAsAcceptedInput`，以及 [Board.Browser/clients.mjs](../../../src/Tests/Board.Browser/clients.mjs) 的 `spawnSync` 原始輸入 |
| [FT-P07](collaboration/protocol.test-spec.md#ft-p07) 與跨程序接手 | 核對撤銷、過期、同一綁定換憑證及不同身分重送。另從首頁開啟原生卡所連工作，CLI 重送、獨立 MCP 讀回同一工作與修訂。Windows 另驗測試用 Credential Manager profile。 | [協作身分](../../../src/Tests/WorkflowCollaboration.Tests/browser.mjs)、[CLI 收據驗證及 MCP 工具權限](../../../src/Tests/Board.Browser/clients.mjs)、[跨領域接手](../../../src/Tests/Board.Browser/core.mjs)、[YARP 入口及唯讀模式](../../../src/Tests/Board.Browser/smoke.mjs) |

## 工作紀錄與還原

[WorkRecords.Tests/gateway.mjs](../../../src/Tests/WorkRecords.Tests/gateway.mjs) 啟動本機服務及獨立客戶端，也會執行 [record-forms.mjs](../../../src/Tests/WorkRecords.Tests/record-forms.mjs) 的表單情境。下列 .NET 方法位於 [WorkRecordScenarios.cs](../../../src/Tests/WorkRecords.Tests/WorkRecordScenarios.cs)。

| 規格及情境 | 判定依據 | 測試入口 |
| --- | --- | --- |
| [FT-H08、FT-H09](board-human/workflow/commands.test-spec.md#ft-h08)、[FT-U03、FT-U04](board-web/browser.test-spec.md#ft-u03) | 人工命令確認後遺失回應，重載查回原操作。兩份工作皆為第 1 版，切換時延遲第二份並回 503，舊表單消失，重新讀取後只有第二份內容。另驗寫入中斷及文件原文。 | `gateway.mjs`、`verifySelection`、`FT_H08_ZeroAffectedWorkflowRowsCannotPublishDocumentOrReceipt`、`FT_H09_ImmutableFinalAndOptionalTombstoneSurviveRestart` |
| [LR-01 至 LR-04、LR-08](../local-records/workflow/behaviors/commands.spec.md) 與可攜表單 | 經瀏覽器建立、更新、增修步驟和保存證據，再從服務讀回來源、版本、順序、結果及證據識別。匯出及還原後的原始文字仍保留整數 `9007199254740993`，payload 雜湊相同。 | `verifyRecordForms` |
| [FT-L01、FT-L02、FT-L14、FT-L15](local-records/workflow.test-spec.md) | CLI 與 MCP 交接 50 個步驟，讀回缺件、失敗證據及下一步，依原修訂追加事件。另驗外部連結精確比對、CLI 回應遺失與重試、並行寫入時工作及最後事件同版。 | `gateway.mjs` |
| [FT-X02 至 FT-X04](local-records/portability.test-spec.md#ft-x02) | 篡改雜湊、快照、回條、事件、角色或附件。預檢及還原須拒絕，目標沒有部分資料，原套件仍可匯入該目標。 | `FT_X02_X03_X04_TamperingIsRejectedBeforePublishingAnyTarget`、`FT_X04_BooleanIsNotARevisionEvenWhenItsNumericEquivalentWouldMatch` |
| [FT-X05](local-records/portability.test-spec.md#ft-x05) | 來源仍上線時還原到另一個實體庫，核對兩端 payload。關閉來源並移除原庫後，舊憑證得到 401，新憑證續寫第 56 版，舊事件不變。另在儲存層驗缺少綁定、附件位元組與原回條。 | `gateway.mjs` 的 `cutover.sqlite`、`FT_X05_RestoredArchiveKeepsBytesAndReceiptsAndCanContinueIndependently` |
| [FT-X06、FT-X07](local-records/portability.test-spec.md#ft-x06) | 交易中斷前後均不能見到部分還原。兩個 HTTP 請求競爭重試時狀態碼為 200、409，匯出等於原套件並可續寫。 | `gateway.mjs` 的 `second.sqlite` |

## 來源觀察與不可變副本

| 規格及情境 | 判定依據 | 測試入口 |
| --- | --- | --- |
| [FT-S01 至 FT-S03](source-catalog/catalog.test-spec.md#ft-s01) | 固定資料集含 201 個工作、1,752 個文件及 20 個狀態未記錄的工作。核對分頁摘要、ISSUE-354 去重、原始時間、歷史狀態及文件位元組。 | [FixedCatalogTests](../../../src/Tests/SourceCatalog.Tests/FixedCatalogTests.cs) 的 `List_Query_Facets_Pagination_Excludes_Documents_And_Matches_Unrecorded` 與 `Detail_And_Document_Preserve_Exact_Bytes_Metadata_Deduplication_And_Hash_Isolation` |
| [來源目錄](../source-catalog/queries/catalog.spec.md)的下一步 | 交接、進行中任務、文件、其他任務按優先序選取，列表與詳情一致。未解析任務保留來源資料，不列入可用任務。 | [FixedCatalogTests](../../../src/Tests/SourceCatalog.Tests/FixedCatalogTests.cs) 的 `Source_actions_follow_handoff_active_task_document_and_task_precedence_in_list_and_detail` |
| [來源副本](../source-catalog/replica.spec.md)的任務辨識與分頁 | 普通 JSON 日誌和 YAML 報告的根陣列不新增卡片。明確宣告、任務檔仍能辨識。超大單卡配合診斷資訊時核對回應上限、原識別與下一頁。 | [SourceBoardTests](../../../src/Tests/SourceReplica.Tests/SourceBoardTests.cs) 的 `Root_arrays_require_a_task_file_but_explicit_declarations_work_elsewhere`、`Diagnostic_heavy_board_preserves_identity_and_makes_progress_when_a_single_card_exceeds_the_page` |
| 發布、固定版本與回條復原 | 從給定原始位元組建立 manifest，核對發布後的任務分頁、獨立競爭、原回條與下載內容。 | [ReplicaRoundTripTests](../../../src/Tests/SourceReplica.Tests/ReplicaRoundTripTests.cs) 的 `Published_oversize_map_key_does_not_leave_a_permanent_empty_page`、`Only_one_competing_activation_advances_head_and_staged_versions_do_not_replace_published_data`、[用戶端](../../../src/Tests/SourceReplica.Tests/client.mjs)、[瀏覽器](../../../src/Tests/SourceReplica.Tests/browser.mjs) |

## 跨模組與寫入邊界

| 操作 | 獨立判定與入口 |
| --- | --- |
| 完成 Story、讀取交付與環境 | [core.mjs](../../../src/Tests/Board.Browser/core.mjs) 的 `verifyDeliveryIndependence` 核對待辦狀態與交付、環境證據分開。 |
| 查詢總覽時部分產品無法讀取 | [core.mjs](../../../src/Tests/Board.Browser/core.mjs) 以 `beforeOverview` 比較查詢前後的規劃快照，並核對產品的錯誤提示。 |
| 同時建立或補連原生與觀察卡片 | [planning-browser.mjs](../../../src/Tests/WorkflowCollaboration.Tests/planning-browser.mjs) 的 `verifyPlanningLinks` 驗證同批卡片必須一起成功或一起拒絕。 |
| 來源副本的命令、查詢及唯讀權 | [ReplicaRoundTripTests](../../../src/Tests/SourceReplica.Tests/ReplicaRoundTripTests.cs) 的 `Wrong_route_and_read_only_access_cannot_start_a_replica` 核對錯誤方向與唯讀身分遭拒，並以相同命令確認合法寫入仍可執行。 |

## 證據範圍

- FT-Q04 的 owner、store 隔離由單人本機服務拒絕其他範圍的讀取。這些測試不涵蓋多租戶登入。MCP stdio 使用實際子程序與本機 YARP，外部 agent 平台的連線另行驗證。
- 可攜還原驗證單一 namespace 的工作紀錄。全產品資料的匯出還原、外部 GitHub Issues 與 Projects 寫入、OAuth2、實際部署與環境供應端均未由上述情境驗證。
