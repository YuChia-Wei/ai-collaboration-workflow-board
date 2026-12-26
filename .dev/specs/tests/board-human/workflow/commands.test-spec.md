# 人工工作紀錄操作 正式測試規格

## 測試資料

資料：owner=local-test-owner；WF=contract-test；human profile lifecycle1.0；T1/T2，T2dependsT1；固定 clock。交易與重啟情境使用獨立的 SQLite 儲存。每列獨立 fixture；Then 的全表 dump 用於比較 workflow/tasks/docs/revisions/entries/events/operations/mutation_guard。

## GWT 情境與具體斷言

### FT-H01

**Given**：原 source_records 有 untouched row；新 humanworkflow 欄位包含 extensions.domain_field。

**When**：create_workflow。

**Then**：source 原 body 不變；execution_kind=human；status pending；不捏造 AI/model/source.repo；extensions 保留。

### FT-H02

**Given**：WFpending，T1/T2 pending；T2 依 T1。

**When**：transition T1in_progress；拒絕列另加無 dependencyT3in_progress。

**Then**：正例 workflowin_progress 且唯一 T1active；second active 拒絕 exactly_one_active_task；未滿前置 T2→unmet_dependencies；直接 workflow_status=in_progress 但零 in_progress task 拒絕。

### FT-H03

**Given**：T1in_progress，T2 pending。

**When**：transition T1 completed result_summary=完成實作 finding_status=addressed next_task_id=T2。

**Then**：T1 completed、T2in_progress 同次；evidence_ids=[]仍合法；缺 result→missing_task_result 且完整 dump 不變。

### FT-H04

**Given**：T3pending。

**When**：transition deferred reason=範圍外 resume_condition=另行啟動。

**Then**：保留 deferred，不改 blocked；缺任一 context→missing_deferred_context；workflowcompletion 不能忽略 deferred。

### FT-H05

**Given**：T2 為最後 in_progress task；T3 及其他 tasks 已 completed。

**When**：同命令 complete T2/workflow，附兩級 result/findings。

**Then**：WFcompleted,current_phasecompleted；缺整體 result 或仍未完成 task 拒絕；終態 task 結果保留。

### FT-H06

**Given**：產品 P 的 A、B 和產品 Q 的 A 各自用同一組 `contract-test`、`T1`、`O1`、`O2` 建立工作和任務。各組的標題不同，修訂皆為 2。只有 P 的 A 用 `O3` 新增文件 `report.md` 第 1 版。另為 P 的 A 設定一組唯讀憑證。

**When**：經 YARP 以各組身分讀取工作內容、文件、回執。以唯讀憑證重送 `O3`、以 P 的憑證讀 Q，再分別用無效憑證、本機使用者身分及繞過閘道的請求查詢清單。

**Then**：

- 各組只見自己的工作及任務標題。P 的 A 讀回原件及原回執，修訂為 3。其餘兩組修訂仍為 2，讀原件及回執分別只得到 404 `document_not_found` 和 404 `not_found`。
- P 的 A 用唯讀憑證能讀原件，重送寫入命令得到 403 `forbidden`。P 的憑證跨產品存取 Q 也得到 403。
- 無效 Bearer 得到 401 `unauthenticated`。經 YARP 未附 Bearer 時採用本機使用者，清單不含上述三組紀錄。直接存取後端且缺少閘道憑證得到 403。

**本機驗收**　[verifyHumanIsolation](../../../../../src/Tests/Acceptance/WorkRecords/gateway.mjs) 使用 `/api/local/products/{id}/records/human` 及產品、使用者與角色綁定。[WorkRecordScenarios](../../../../../src/Tests/WorkRecords/WorkRecords.Tests/WorkRecordScenarios.Persistence.cs) 的 `FT_H06_H09_OwnerScopedOriginalBytesRemainOutsideTheAggregateMetadata` 核對儲存層隔離。外部登入、憑證核發及多租戶身分驗證不在本機驗收範圍。

### FT-H07

**Given**：O1accepted，後續 revision 已增加。

**When**：原 owner 重送同 O1/body。

**Then**：原 receipt；無新 event/revision；改 payload→conflict；舊 profile 保留既有 receipt 格式/hash/scope，不移植新 rejectedreceipt 協定。

### FT-H08

**Given**：新命令 stale、zero-rowupdate、late receipt failure 三獨立列。

**When**：document rename 或 log。

**Then**：完整交易 rollback，documents/events/receipt 不部分留下；舊 profile 拒絕沒有 durablerejectedreceipt。

### FT-H09

**Given**：doc 1 content240000chars/final，已有 10revisions。

**When**：指定 revision 1 讀；另列追加無 relation。

**Then**：old revision 保持 exact content/hash；歷史總量>2MB 而 workflow row<10000；final 追加無關係→final_requires_successor；addendum 保留所有文件修訂。

### FT-H10

**Given**：未建立 doc 名 toString；task ID __proto__/constructor/prototype 不存在。

**When**：archive toString 或 transition 保留 taskID。

**Then**：document_not_found/task_not_found 且 sharedprototype 不變；toString 明確 create 後可讀；source.repo javascript:拒絕 invalid_source。

### FT-H11

**Given**　以有編輯權的身分開啟隔離產品的[人工紀錄](../../../board-human/workflow/behaviors/commands.spec.md)，尚無紀錄。從空清單提示點「新增工作紀錄」，填入紀錄編號 `manual`、標題「人工巡檢」和其餘必填欄位。

**When**　點「工作流（另開分頁）」，回原分頁送出紀錄。在服務已接受後中斷回覆。重載原分頁，點「重試核對原命令」。

**Then**

- 入口說明以步驟記錄過程，沒有「建立工作流」按鈕。新分頁開啟同產品工作流，原表單仍有「人工巡檢」。
- 核對後提示已儲存且沒有重複送出。整段流程只有一次人工命令 POST。「最近一次操作明細」預設收合，展開才看見操作編號。
- 進入該紀錄「步驟」分頁，可見尚無步驟的提示及步驟編號欄位。

**測試入口**　[gateway.mjs](../../../../../src/Tests/Acceptance/WorkRecords/gateway.mjs) 涵蓋以上流程。其他回條核對結果見 [FT-U03](../../board-web/browser.test-spec.md#ft-u03)。篩選後無結果及唯讀空清單仍需分別驗證。
