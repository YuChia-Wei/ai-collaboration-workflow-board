# 人工工作紀錄聚合

## Identity and structure

| 模式 | 可觀察意義 | 所有權及可變性 | lifecycle |
| --- | --- | --- | --- |
| `board` | 本人線上人工紀錄；`framework-board/1` | trusted owner 的 Workflow 持有 tasks、documents、文字 evidence、logs、handoffs；可用 commands 寫入 | `pending/in_progress/completed/deferred` |
| `source_snapshot` | 固定 repository commit 的來源原文及共通欄位投影 | 唯讀固定 dataset；不是某 owner 的執行紀錄 | 保留原值，包括 `done`、未記錄；不自動映射到新 lifecycle |

查詢需指定紀錄種類與紀錄編號。來源快照唯讀。使用者可獨立建立自己的人工紀錄。下文的 Workflow 指整份紀錄，Task 指其中的步驟，兩者共用紀錄修訂。步驟的負責技能與下一步負責人只描述分工，在此登記不會產生[工作流](../../../domain-map.md#使用者看到的名稱)的任務認領。

| 欄位/集合 | 意義、限制、初始值 |
| --- | --- |
| `id/workflow_id` | 同一 workflow identity。ID 為 1–160 字元，首字為 ASCII 英數、其餘英數/`.`/`_`/`-`；排除 `__proto__`, `constructor`, `prototype` |
| `title/goal/workflow_kind/owner_skill/authorized_scope/next_step/next_owner` | 都是不可空白文字；不是可信 actor identity 或權限憑證 |
| `service_contract_version` | 必須 `framework-board/1`；`execution_kind=human`, `lifecycle_contract=1.0`, `schema_version=1.0` |
| `namespace/record_mode` | 固定 `personal/board` |
| `status/current_phase` | 初始 `pending/planning`；transition 可映射 `in_progress/execution`, `deferred/deferred`, `completed/completed` |
| `revision` | 新 workflow 建立前為 0；每個接受命令 +1，不能按 task/document 各自 CAS |
| `source` | `repo/commit/branch` 可省略或 null；若 repo 有值，需無 user/password 的 HTTPS URL；commit 與 branch 是來源描述，不是執行驗證 |
| `work_items` | 至多 30 個 object，各 `url` 為非空 HTTPS 開頭文字；是關聯，不建立外部 Issue/PR |
| `extensions` | object；不自動增加 domain 行為 |
| `required_documents` | document ID 索引；create required document 時加入；目前沒有退役 required document 的命令 |
| `steps` | Task 的 ID→record map；並非新協作模型的 task-definition/assignment |
| `documents/evidence/logs/handoffs` | 文件 metadata/revision 索引、文字證據、日誌與交接；不執行 evidence command 字串 |

Task 具 `id/task_id/workflow_id/schema_version/title/owner_skill/status/order/created_at/updated_at/template_source/template_version/execution_kind/model/reasoning_effort/result_summary/finding_status/evidence_ids/dependencies/extensions`。新 task 狀態 pending，order 為現有 tasks 數 +1，`finding_status=open`、`result_summary=null`、`execution_kind=human`、model/effort null。依賴只能指向已存在且不是自身的 task；新增方向因此不建立循環。驗證不是任意 task DAG 編輯器。

## Invariants and lifecycle

`EB-03`：candidate 的所有 task 都要驗證 title、owner_skill、status、evidence_ids；evidence refs 必須存在。Completed task 必須非空 result_summary 且 finding_status 為 `addressed/no_findings`，**沒有必須至少一筆 evidence 的規則**。Deferred task 要非空延期理由與恢復條件。

`EB-04`：workflow in_progress 時恰好一個 in_progress task；其他 workflow status 不得有 in_progress task。啟動 task 的依賴都必須 completed。next_task_id 只可選 pending/deferred task 且依賴完成。可在同一 transition 完成舊 task 並啟動新 task；若只完成唯一 active task 而仍保留 in_progress workflow，拒絕 `exactly_one_active_task`。completed task 不能再 transition；completed workflow 不能 add_task/transition。

`EB-05`：completed workflow 至少一 task、所有 task completed、phase completed/closed、非空 workflow result_summary、finding_status addressed/no_findings、所有 required documents 存在且未 deleted。Deferred workflow 要理由/恢復條件。人工 profile 沒有宣告完整的狀態轉移邊表；nonterminal transition 是否可返回 pending 由上述 candidate invariants 決定，不可擅加 local 的 planned→active 邊規則。完成後仍可有合規文件增補、log、handoff/evidence 或 metadata update，所有命令均重新驗證 terminal 不變量。

### Document

`EB-06`：create 不可覆用 ID；name 預設 ID、kind=markdown、required/final 轉為 boolean。create/revise content 必須 string，UTF-8 ≤256,000；可以空字串，不能新增未觀察到的非空規則。每次內容修訂分配連續 revision 從 1 開始、保存 SHA-256(content UTF-8)、final、relation、created_at。原內容不可覆寫。若最新 revision final=true，後續需 `erratum/addendum/successor`；缺少則 `final_requires_successor`。

rename 只變 metadata name，要求非空文字；archive 保存 deleted=true/deleted_at，不刪任何 revision。當 ID 位於 required_documents，一律拒絕 `required_document_archive_forbidden`，所有 lifecycle 相同。已 deleted 文件不允許 revise/rename/archive。查閱 archived 原始 revision 仍是合法讀取；寫拒絕不等於歷史不可讀。

## Verification expectations

EB-01..06：模式隔離、完整 candidate、單一 in_progress、completion、延期、final successor、tombstone。


工作基本 metadata 的 UTF-8 JSON 不超過 64,000 bytes，計算時排除子項目、文件、證據、日誌及交接集合。各項 task、文件 metadata 與 entry 各自受 64,000 bytes 限制。
