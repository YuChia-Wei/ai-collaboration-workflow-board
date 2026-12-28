# 建立 Workflow（UC-01）

## 行為契約

- 觸發者：由可信身分邊界提供的呼叫者，能力及目前狀態須符合下列前提。
- 輸入 payload：title、goal、scope、skill、external_work_refs；精確 required／nullable／型別／長度依目前 schema。
- 前提：read、plan；目標不存在；expected_revision=0；並滿足 [共通命令接受規格](command-acceptance.spec.md) 的 envelope、身分、CAS、終態及容量規則。
- 可觀察輸出：成功回 accepted receipt；確定且可持久記錄的拒絕回 rejected receipt。未知結果依 OP-01 協調，不能冒稱拒絕。
- 後置條件：draft、revision=1，無 plan、task 或 assignment；成功增加 Workflow revision 一次，狀態、facts、event 與 receipt 原子可見。
- 拒絕／失敗：workflow_exists；一般形狀／身分／CAS 錯誤仍適用。拒絕不留下部分領域效果。

## 規則、狀態效果與替代路徑

Actor 是有 read/plan 的可信呼叫者。payload=`title,goal,scope,skill,external_work_refs`；title≤160、goal≤4000、skill `{id,version|null}`、external_work_refs≤30。ref 不存在、expected_revision=0。建立 draft/revision 1，plan、result、latest_handoff_id 皆為 null、tasks、decisions、document_heads 為空集合、completion_requirements、requirement_dispositions 為空陣列，保存建立及更新時間。允許先沒有 plan/tasks；不得覆蓋既有 ref（workflow_exists）；external refs 不被當成外部已更新或已讀取的證據。驗證期待：可引用多個 PBI 且 unresolved 保留（V01），相同 ID 僅能在指定產品及工作種類讀取（R06/V12）。

## 合作邊界與操作語意

[Workflow entity 規格](../entity/workflow.spec.md) 保有 CD-01–CD-09 的不變條件。所有寫入經同一聚合接受點；子實體引用不授予獨立 CRUD。重試、排序、原子性、可信 clock／ID 與事件名稱依 OP-01；不引入新的租約、排程或批准階段。

## 接受與驗證期待

驗收情境：R06、V01、V12；新測試定位標籤 `FT-C01`。[命令正式測試規格](../../../tests/collaboration/workflow/commands.test-spec.md) 應以正例及拒絕讀回驗證上述結果；[跨命令不變條件測試規格](../../../tests/collaboration/workflow/invariants.test-spec.md) 補驗原子性與歷史。
