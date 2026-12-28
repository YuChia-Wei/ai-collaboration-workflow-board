# 人工工作紀錄的八種受控命令

## 從畫面建立與接續紀錄

「管理與資料 → 工作紀錄」預設開啟「人工紀錄」。這裡按步驟記下做過的事，供後續查核文件、日誌、交接與證據。下文的 `workflow_id` 是紀錄編號，`task_id` 是其中的步驟編號。建立、完成或延期步驟都不會改變[工作流的協作任務](../../../domain-map.md#使用者看到的名稱)。若要建立或認領任務，使用「工作流（另開分頁）」前往同產品的工作流，原分頁保留尚未送出的輸入。

| 操作 | 預期結果 |
| --- | --- |
| 開啟空清單 | 有編輯權且尚無紀錄時，引導從「新增工作紀錄」填寫目標與下一步。若只是沒有符合搜尋或篩選的紀錄，提示調整條件。 |
| 新增或編輯 | 以紀錄編號和 BH-01 的資料建立。儲存後選取該紀錄，在概覽查看目標、負責技能、授權範圍、下一步與負責人。編輯基本資料用 BH-02。 |
| 開啟「步驟」 | 尚無步驟時顯示空白提示。有編輯權時可加入有前置關係的步驟（BH-03），也可在這裡更新步驟與整份紀錄狀態，包含完成目前步驟並接續下一步（BH-04）。 |

建立與更新成功時先顯示簡短結果。展開「最近一次操作明細」才顯示操作識別、紀錄編號、修訂、身分與命令雜湊。若儲存回覆遺失，依[瀏覽器 EB-11](../../../board-web/adapters/browser.spec.md)核對原命令，查回相符回條時明示已確認儲存且沒有重複送出。驗收見 [FT-H11](../../../tests/board-human/workflow/commands.test-spec.md#ft-h11)。

## Behavior contract

### 共同接受契約

共同 envelope：`service_contract_version`, `workflow_id`, `operation_id`, `expected_revision`, `type`, `payload`。operation ID 為非空文字且至多 160 字元；payload 為 object。整個命令的 UTF-8 bytes ≤300,000。expected revision 為非負整數。payload 未列出的欄位拒絕 `invalid_fields`。成功 receipt：`accepted:true`, `service_contract_version`, `operation_id`, `workflow_id`, `revision`, `principal`, `payload_hash`。

### BH-01：`create_workflow`

- Type：production 子契約；同一 profile 的命令家族，共用 envelope、授權、CAS 與候選驗證。
- Actor/trigger：有權呼叫者提交 `create_workflow`。
- Inputs / preconditions：title, goal, workflow_kind, owner_skill, authorized_scope, next_step, next_owner；optional source/work_items/extensions；ID 尚不存在，expected=0
- Main behavior / outputs / postconditions / failures：建立 [Workflow 初始 aggregate](../entity/workflow.spec.md#identity-and-structure)；revision=1。存在→`workflow_exists`；錯誤 revision→`revision_conflict`
- State effects：按該命令更新 Workflow candidate；共同驗證或交易失敗不部分接受。

### BH-02：`update_workflow`

- Type：production 子契約；同一 profile 的命令家族，共用 envelope、授權、CAS 與候選驗證。
- Actor/trigger：有權呼叫者提交 `update_workflow`。
- Inputs / preconditions：只容許上述 create 可寫欄位
- Main behavior / outputs / postconditions / failures：合併 candidate 後再驗證；更新 updated_at、revision。沒有 status 直接寫入，也不能更換 profile
- State effects：按該命令更新 Workflow candidate；共同驗證或交易失敗不部分接受。

### BH-03：`add_task`

- Type：production 子契約；同一 profile 的命令家族，共用 envelope、授權、CAS 與候選驗證。
- Actor/trigger：有權呼叫者提交 `add_task`。
- Inputs / preconditions：id,title,owner_skill；optional dependencies/extensions；workflow 未 completed
- Main behavior / outputs / postconditions / failures：新 task pending；依賴皆已存在；重複/欄位不完整→`invalid_task`；不合法依賴→`invalid_dependency`
- State effects：按該命令更新 Workflow candidate；共同驗證或交易失敗不部分接受。

### BH-04：`transition`

- Type：production 子契約；同一 profile 的命令家族，共用 envelope、授權、CAS 與候選驗證。
- Actor/trigger：有權呼叫者提交 `transition`。
- Inputs / preconditions：optional task_id/status/result_summary/finding_status/deferred_reason/resume_condition/evidence_ids/next_task_id/workflow_status/workflow_result/workflow_finding_status/next_step/next_owner
- Main behavior / outputs / postconditions / failures：在同一 candidate 更新目前 task、可啟動下一 task、workflow 狀態與交接資訊；整組通過才接受。下段列完整不變量
- State effects：按該命令更新 Workflow candidate；共同驗證或交易失敗不部分接受。

### BH-05：`document`

- Type：production 子契約；同一 profile 的命令家族，共用 envelope、授權、CAS 與候選驗證。
- Actor/trigger：有權呼叫者提交 `document`。
- Inputs / preconditions：id,action；optional name/content/required/final/relation
- Main behavior / outputs / postconditions / failures：action=create/revise/rename/archive；文件與 revision 規則見下段
- State effects：按該命令更新 Workflow candidate；共同驗證或交易失敗不部分接受。

### BH-06：`log`

- Type：production 子契約；同一 profile 的命令家族，共用 envelope、授權、CAS 與候選驗證。
- Actor/trigger：有權呼叫者提交 `log`。
- Inputs / preconditions：text 非空，UTF-8 ≤32,000
- Main behavior / outputs / postconditions / failures：保存 `{text,at}`；entry ID 為 operation ID；`invalid_log`
- State effects：按該命令更新 Workflow candidate；共同驗證或交易失敗不部分接受。

### BH-07：`handoff`

- Type：production 子契約；同一 profile 的命令家族，共用 envelope、授權、CAS 與候選驗證。
- Actor/trigger：有權呼叫者提交 `handoff`。
- Inputs / preconditions：next_step,next_owner 非空；blockers/failures/limitations 都是非空文字元素的 array，可空 array
- Main behavior / outputs / postconditions / failures：保存交接並更新 workflow 的下一步/owner；`invalid_handoff`
- State effects：按該命令更新 Workflow candidate；共同驗證或交易失敗不部分接受。

### BH-08：`evidence`

- Type：production 子契約；同一 profile 的命令家族，共用 envelope、授權、CAS 與候選驗證。
- Actor/trigger：有權呼叫者提交 `evidence`。
- Inputs / preconditions：id 尚不存在、command/result 非空；outcome=`passed/failed/interrupted/blocked/not_run`；environment 為 object；optional source_commit
- Main behavior / outputs / postconditions / failures：保存 observed_at 與原 payload；`invalid_evidence`。人工 Board 未要求 source_commit 非空或 environment 非空，不可把 local 嚴格規則當既有規則
- State effects：按該命令更新 Workflow candidate；共同驗證或交易失敗不部分接受。

## Rules and state effects

`EB-03`：candidate 的所有 task 都要驗證 title、owner_skill、status、evidence_ids；evidence refs 必須存在。Completed task 必須非空 result_summary 且 finding_status 為 `addressed/no_findings`，**沒有必須至少一筆 evidence 的規則**。Deferred task 要非空延期理由與恢復條件。

`EB-04`：workflow in_progress 時恰好一個 in_progress task；其他 workflow status 不得有 in_progress task。啟動 task 的依賴都必須 completed。next_task_id 只可選 pending/deferred task 且依賴完成。可在同一 transition 完成舊 task 並啟動新 task；若只完成唯一 active task 而仍保留 in_progress workflow，拒絕 `exactly_one_active_task`。completed task 不能再 transition；completed workflow 不能 add_task/transition。

`EB-05`：completed workflow 至少一 task、所有 task completed、phase completed/closed、非空 workflow result_summary、finding_status addressed/no_findings、所有 required documents 存在且未 deleted。Deferred workflow 要理由/恢復條件。人工 profile 沒有宣告完整的狀態轉移邊表；nonterminal transition 是否可返回 pending 由上述 candidate invariants 決定，不可擅加 local 的 planned→active 邊規則。完成後仍可有合規文件增補、log、handoff/evidence 或 metadata update，所有命令均重新驗證 terminal 不變量。

`EB-06`：create 不可覆用 ID；name 預設 ID、kind=markdown、required/final 轉為 boolean。create/revise content 必須 string，UTF-8 ≤256,000；可以空字串，不能新增未觀察到的非空規則。每次內容修訂分配連續 revision 從 1 開始、保存 SHA-256(content UTF-8)、final、relation、created_at。原內容不可覆寫。若最新 revision final=true，後續需 `erratum/addendum/successor`；缺少則 `final_requires_successor`。

rename 只變 metadata name，要求非空文字；archive 保存 deleted=true/deleted_at，不刪任何 revision。當 ID 位於 required_documents，一律拒絕 `required_document_archive_forbidden`，所有 lifecycle 相同。已 deleted 文件不允許 revise/rename/archive。查閱 archived 原始 revision 仍是合法讀取；寫拒絕不等於歷史不可讀。

## Verification expectations

EB-03..06：每種 command 正反例、同時接續 task、原文/terminal 保留；技術接受涵蓋 BA-03/04。


## 驗收情境

1. 已建立 pending workflow，T2 依賴 T1。開始 T1 後，T1 與 workflow 都在進行中。直接開始 T2 會因前置未完成失敗。在同一 transition 寫入 T1 的完成結果與 finding_status 並接續 T2，結果只有 T2 在進行中。即使 T1 的 evidence_ids 為空也可完成；缺少結果時則兩張卡與 revision 都不變。
2. 第三張卡延期，須能讀回理由與恢復條件。此時即使其他任務完成，結束 workflow 仍因存在未完成任務而失敗。稍後接續並完成第三張卡，所有必要文件可讀，送出 workflow 的完成摘要及 findings，才同時讀回 completed phase 與狀態。
3. Owner A 與 B 可各有同名 workflow 及 task。B 查 A 才有的文件或成功回執會取得 404。A 的同一份大型文件多次補遺後，最初 revision 的原文、hash 與 final 均保持原值。對 final 文件送出缺少 relation 的修改會拒絕，已保存 revision 仍可查閱。
4. A 送出一次 log，連線中斷；另一個操作已經推進 revision。重送完全相同的命令得到原成功回執，只追加一筆。用同一 operation_id 改文字會衝突。競爭失敗或回執寫入失敗不得留下半筆文件修改或 event。
