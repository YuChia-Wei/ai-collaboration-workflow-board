# 回報 Task 進度（UC-10）

## 行為契約

- 觸發者：由可信身分邊界提供的呼叫者，能力及目前狀態須符合下列前提。
- 輸入 payload：task_id、assignment、summary、evidence；精確 required／nullable／型別／長度依目前 schema。
- 前提：read、execute；active 或 paused；有效 assignment 與原 actor 相符；並滿足 [共通命令接受規格](command-acceptance.spec.md) 的 envelope、身分、CAS、終態及容量規則。
- 可觀察輸出：成功回 accepted receipt；確定且可持久記錄的拒絕回 rejected receipt。未知結果依 OP-01 協調，不能冒稱拒絕。
- 後置條件：保存 progress 與 evidence；定義及 assignment 保留；成功增加 Workflow revision 一次，狀態、facts、event 與 receipt 原子可見。
- 拒絕／失敗：terminal_task、illegal_transition、assignment_expired、definition_conflict、assignment_actor_mismatch、invalid_evidence、evidence_exists、revision_not_found；一般形狀／身分／CAS 錯誤仍適用。拒絕不留下部分領域效果。

## 規則、狀態效果與替代路徑

payload=`task_id,assignment,summary,evidence`；summary≤8000、evidence≤32；read/execute。active/paused、非終態 task、有效 ref 且原 actor。保存/核對 evidence，progress=`summary,evidence_ids,actor,at`；保留 definition/assignment/status，不改 criteria/scope。拒絕 terminal_task/illegal_transition/assignment_expired/definition_conflict/assignment_actor_mismatch/invalid_evidence/evidence_exists/revision_not_found。R02/V05/V15 的舊 ref 與同 owner 的不同 actor 都不能回報。

## 合作邊界與操作語意

[Workflow entity 規格](../entity/workflow.spec.md) 保有 CD-01–CD-09 的不變條件。所有寫入經同一聚合接受點；子實體引用不授予獨立 CRUD。重試、排序、原子性、可信 clock／ID 與事件名稱依 OP-01；不引入新的租約、排程或批准階段。

## 接受與驗證期待

驗收情境：R02、V05、V15；新測試定位標籤 `FT-C10`。[命令正式測試規格](../../../tests/collaboration/workflow/commands.test-spec.md) 應以正例及拒絕讀回驗證上述結果；[跨命令不變條件測試規格](../../../tests/collaboration/workflow/invariants.test-spec.md) 補驗原子性與歷史。
