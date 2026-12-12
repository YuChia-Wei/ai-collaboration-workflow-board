# 解除 Task 阻礙（UC-13）

## 行為契約

- 觸發者：由可信身分邊界提供的呼叫者，能力及目前狀態須符合下列前提。
- 輸入 payload：task_id、resolution；精確 required／nullable／型別／長度依目前 schema。
- 前提：read、plan；task 為 blocked 且無 assignment，Workflow 非終態；並滿足 [共通命令接受規格](command-acceptance.spec.md) 的 envelope、身分、CAS、終態及容量規則。
- 可觀察輸出：成功回 accepted receipt；確定且可持久記錄的拒絕回 rejected receipt。未知結果依 OP-01 協調，不能冒稱拒絕。
- 後置條件：保存 resolution；task 回 pending，不自動 claim；成功增加 Workflow revision 一次，狀態、facts、event 與 receipt 原子可見。
- 拒絕／失敗：illegal_transition、terminal_task、terminal_workflow；一般形狀／身分／CAS 錯誤仍適用。拒絕不留下部分領域效果。

## 規則、狀態效果與替代路徑

payload=`task_id,resolution`；resolution≤4000；read/plan。task blocked 且無 assignment、workflow 非終態。保存 unblock_resolution、task→pending；ready 仍重新依 DAG/input/decision 計算。其他狀態 illegal_transition；terminal_task/terminal_workflow 保護終態。

## 合作邊界與操作語意

[Workflow entity 規格](../entity/workflow.spec.md) 保有 CD-01–CD-09 的不變條件。所有寫入經同一聚合接受點；子實體引用不授予獨立 CRUD。重試、排序、原子性、可信 clock／ID 與事件名稱依 OP-01；不引入新的租約、排程或批准階段。

## 接受與驗證期待

驗收情境：R01、V16；新測試定位標籤 `FT-C13`。[命令正式測試規格](../../../tests/collaboration/workflow/commands.test-spec.md) 應以正例及拒絕讀回驗證上述結果；[跨命令不變條件測試規格](../../../tests/collaboration/workflow/invariants.test-spec.md) 補驗原子性與歷史。
