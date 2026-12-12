# 認領 Task（UC-09）

## 行為契約

- 觸發者：由可信身分邊界提供的呼叫者，能力及目前狀態須符合下列前提。
- 輸入 payload：task_id、expected_definition_revision、session（可 null）；精確 required／nullable／型別／長度依目前 schema。
- 前提：read、execute；active Workflow；task ready，定義版次正確；並滿足 [共通命令接受規格](command-acceptance.spec.md) 的 envelope、身分、CAS、終態及容量規則。
- 可觀察輸出：成功回 accepted receipt；確定且可持久記錄的拒絕回 rejected receipt。未知結果依 OP-01 協調，不能冒稱拒絕。
- 後置條件：建立服務產生的 assignment ID、新 generation；task 成為 in_progress；成功增加 Workflow revision 一次，狀態、facts、event 與 receipt 原子可見。
- 拒絕／失敗：task_not_found、task_not_ready、definition_conflict、duplicate_generated_id、invalid_generated_id；一般形狀／身分／CAS 錯誤仍適用。拒絕不留下部分領域效果。

## 規則、狀態效果與替代路徑

任務必須有明確的計畫依據才能就緒。成功認領時，承接紀錄保留該任務定義的完整計畫引用。尚無計畫依據的任務不能認領。

payload=`task_id,expected_definition_revision,session|null`；read/execute。workflow active、task pending 無 assignment、所有前置 completed、external inputs available 且 observed_at 非 null、無阻擋 pending decision；definition revision 相符。可信 IDs port 產生新 assignment ID，generation+1，綁完整 actor、definition revision、task plan basis/session/started_at；task→in_progress，追加 active assignment history。拒絕 task_not_found、task_not_ready、definition_conflict、duplicate_generated_id/invalid_generated_id（unavailable）。R01/B02–B03/V03–V04/V16：同 task 競爭只有一個有效承接，不同 ready tasks 可在 CAS 協調後並行。

## 合作邊界與操作語意

[Workflow entity 規格](../entity/workflow.spec.md) 保有 CD-01–CD-09 的不變條件。所有寫入經同一聚合接受點；子實體引用不授予獨立 CRUD。重試、排序、原子性、可信 clock／ID 與事件名稱依 OP-01；不引入新的租約、排程或批准階段。

## 接受與驗證期待

驗收情境：R01、B02、B03、V03、V04、V16；新測試定位標籤 `FT-C09`。[命令正式測試規格](../../../tests/collaboration/workflow/commands.test-spec.md) 應以正例及拒絕讀回驗證上述結果；[跨命令不變條件測試規格](../../../tests/collaboration/workflow/invariants.test-spec.md) 補驗原子性與歷史。
