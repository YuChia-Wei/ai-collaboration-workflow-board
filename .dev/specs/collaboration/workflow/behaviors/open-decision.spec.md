# 提出指定決策問題（UC-16）

## 行為契約

- 觸發者：由可信身分邊界提供的呼叫者，能力及目前狀態須符合下列前提。
- 輸入 payload：decision_id、question、options、required_decider、blocks、basis；精確 required／nullable／型別／長度依目前 schema。
- 前提：read、plan；新 decision ID；引用 tasks 及文件存在；Workflow 非終態；並滿足 [共通命令接受規格](command-acceptance.spec.md) 的 envelope、身分、CAS、終態及容量規則。
- 可觀察輸出：成功回 accepted receipt；確定且可持久記錄的拒絕回 rejected receipt。未知結果依 OP-01 協調，不能冒稱拒絕。
- 後置條件：建立 pending decision revision=1；不把 task 狀態改為 blocked；成功增加 Workflow revision 一次，狀態、facts、event 與 receipt 原子可見。
- 拒絕／失敗：decision_exists、task_not_found、revision_not_found；一般形狀／身分／CAS 錯誤仍適用。拒絕不留下部分領域效果。

例如 T1 已有 32 個不同的待決阻擋，新增第 33 個回 `limit_exceeded`。即使同一問題也關聯了尚有餘額的 T2，兩項任務的阻擋清單都不改變。解決一個原問題後，可用新的操作識別和最新修訂再次提出問題。重送先前被拒的原操作仍得到原拒絕回條。

## 規則、狀態效果與替代路徑

payload=`decision_id,question,options,required_decider,blocks,basis`；read/plan。新 ID、blocks task IDs 及 basis 文件存在。創建 revision 1/pending/resolution=null，保存完整 decision fact。question≤4000、options≤16 各≤1000、basis≤32。已有 ID decision_exists。若 task 正執行，新 pending 阻擋可禁止 complete 但仍允許 progress/handoff。不把所有 task 自動變 approval（R03/R06/V09）。

## 合作邊界與操作語意

[Workflow entity 規格](../entity/workflow.spec.md) 保有 CD-01–CD-09 的不變條件。所有寫入經同一聚合接受點；子實體引用不授予獨立 CRUD。重試、排序、原子性、可信 clock／ID 與事件名稱依 OP-01；不引入新的租約、排程或批准階段。

## 接受與驗證期待

驗收情境：R03、R06、V09；新測試定位標籤 `FT-C16`。[命令正式測試規格](../../../tests/collaboration/workflow/commands.test-spec.md) 應以正例及拒絕讀回驗證上述結果；[跨命令不變條件測試規格](../../../tests/collaboration/workflow/invariants.test-spec.md) 補驗原子性與歷史。
