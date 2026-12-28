# 保存交辦資訊（UC-18）

## 行為契約

- 觸發者：由可信身分邊界提供的呼叫者，能力及目前狀態須符合下列前提。
- 輸入 payload：task_id（可 null）、handoff；精確 required／nullable／型別／長度依目前 schema。
- 前提：read、plan；指定 task 及文件引用存在；終態也可追加；並滿足 [共通命令接受規格](command-acceptance.spec.md) 的 envelope、身分、CAS、終態及容量規則。
- 可觀察輸出：成功回 accepted receipt；確定且可持久記錄的拒絕回 rejected receipt。未知結果依 OP-01 協調，不能冒稱拒絕。
- 後置條件：新增 handoff，更新 latest_handoff_id；不改 assignment 或 task lifecycle；成功增加 Workflow revision 一次，狀態、facts、event 與 receipt 原子可見。
- 拒絕／失敗：task_not_found、revision_not_found，以及 ID port 錯誤；一般形狀／身分／CAS 錯誤仍適用。拒絕不留下部分領域效果。

## 規則、狀態效果與替代路徑

payload=`task_id|null,handoff`；read/plan，終態可追加。task 非 null 須存在，artifact 文件 refs 存在，服務產生 handoff ID，保存實際 actor、時間及 workflow revision 並更新 latest_handoff_id。不改 task/assignment/decision；next_actor_hint 只是提示。R02/B05/V02/V14：只讀及交辦不等於已認領，unfinished release 必須用 release/block。

## 合作邊界與操作語意

[Workflow entity 規格](../entity/workflow.spec.md) 保有 CD-01–CD-09 的不變條件。所有寫入經同一聚合接受點；子實體引用不授予獨立 CRUD。重試、排序、原子性、可信 clock／ID 與事件名稱依 OP-01；不引入新的租約、排程或批准階段。

## 接受與驗證期待

驗收情境：R02、B05、V02、V14；新測試定位標籤 `FT-C18`。[命令正式測試規格](../../../tests/collaboration/workflow/commands.test-spec.md) 應以正例及拒絕讀回驗證上述結果；[跨命令不變條件測試規格](../../../tests/collaboration/workflow/invariants.test-spec.md) 補驗原子性與歷史。
