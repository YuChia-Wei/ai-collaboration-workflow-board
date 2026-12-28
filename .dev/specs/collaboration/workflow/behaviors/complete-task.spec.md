# 提交 Task 完成成果（UC-14）

## 行為契約

- 觸發者：由可信身分邊界提供的呼叫者，能力及目前狀態須符合下列前提。
- 輸入 payload：task_id、assignment、result；精確 required／nullable／型別／長度依目前 schema。
- 前提：read、execute；active 或 paused；原 actor 與有效 assignment 相符；全部 criteria satisfied，無阻擋決策；並滿足 [共通命令接受規格](command-acceptance.spec.md) 的 envelope、身分、CAS、終態及容量規則。
- 可觀察輸出：成功回 accepted receipt；確定且可持久記錄的拒絕回 rejected receipt。未知結果依 OP-01 協調，不能冒稱拒絕。
- 後置條件：保存帶工作依據的 result，結束 assignment；task 成為 completed；成功增加 Workflow revision 一次，狀態、facts、event 與 receipt 原子可見。
- 拒絕／失敗：incomplete_criteria、invalid_evidence_reference、missing_required_artifacts、decision_required，以及 assignment／actor／版本錯誤；一般形狀／身分／CAS 錯誤仍適用。拒絕不留下部分領域效果。

## 規則、狀態效果與替代路徑

payload=`task_id,assignment,result`；read/execute。active/paused、非終態 task、有有效 ref 且原 actor、無 task 阻擋 pending decision。result 的 criterion_results 要對目前全部 criteria 恰好一筆、0-based index 唯一且不缺、不超界、全部 satisfied；結果 artifact 文件版次有效，evidence ID 唯一/不可改寫，每個 criterion evidence_id 均已存在或同命令新增。expected_artifacts 非空要 artifacts 非空。

保存 result，加 definition_revision、plan_basis、actor、completed_at；追加 completed assignment fact，assignment=null/task=completed。前置完成可使下游 ready，沒有自動開始。拒絕 incomplete_criteria/invalid_evidence_reference/missing_required_artifacts、decision_required 及一般 ref/actor 錯誤。R03/B07/V17：無關 P2 只需 workflow CAS 協調，仍按 D1/P1 完成；R05/B11：paused 可完成。結果結構不證明每項自然語言 artifact 或品質已符合。

## 合作邊界與操作語意

[Workflow entity 規格](../entity/workflow.spec.md) 保有 CD-01–CD-09 的不變條件。所有寫入經同一聚合接受點；子實體引用不授予獨立 CRUD。重試、排序、原子性、可信 clock／ID 與事件名稱依 OP-01；不引入新的租約、排程或批准階段。

## 接受與驗證期待

驗收情境：R03、R05、B07、B11、V17；新測試定位標籤 `FT-C14`。[命令正式測試規格](../../../tests/collaboration/workflow/commands.test-spec.md) 應以正例及拒絕讀回驗證上述結果；[跨命令不變條件測試規格](../../../tests/collaboration/workflow/invariants.test-spec.md) 補驗原子性與歷史。
