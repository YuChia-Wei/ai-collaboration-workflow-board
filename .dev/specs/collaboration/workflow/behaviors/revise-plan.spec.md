# 修訂計畫與工作定義（UC-02）

## 行為契約

- 觸發者：由可信身分邊界提供的呼叫者，能力及目前狀態須符合下列前提。
- 輸入 payload：plan、execution_impact、task_changes、unaffected_task_ids、decision_dispositions、completion_requirements、requirement_dispositions；精確 required／nullable／型別／長度依目前 schema。
- 前提：read、plan；Workflow 非終態；決策沿用／豁免及範圍處置須額外授權；並滿足 [共通命令接受規格](command-acceptance.spec.md) 的 envelope、身分、CAS、終態及容量規則。
- 可觀察輸出：成功回 accepted receipt；確定且可持久記錄的拒絕回 rejected receipt。未知結果依 OP-01 協調，不能冒稱拒絕。
- 後置條件：新文件／定義／決策版本及交付清單同次接受；成功增加 Workflow revision 一次，狀態、facts、event 與 receipt 原子可見。
- 拒絕／失敗：active_assignment、definition_conflict、decision_disposition_required、requirement_history_required；一般形狀／身分／CAS 錯誤仍適用。拒絕不留下部分領域效果。

## 規則、狀態效果與替代路徑

payload=`plan,execution_impact,task_changes,unaffected_task_ids,decision_dispositions,completion_requirements,requirement_dispositions`，全部 required。plan 是 DocumentWrite 或 null。impact=`none|declared`。task change 是 add(definition) 或 replace(definition,expected_definition_revision)。workflow 非終態、read/plan，必要時另要 decide/change_scope。

先核對 changed/unaffected 不重複、不交集，每個未終態 task 恰好處置一次，unaffected 只引用現有非終態 task。add ID 不存在。replace 要求任務存在、非終態、無有效 assignment、definition revision 相符。none 要求沒有任務定義變更、決策處置，交付清單及範圍處置完全相同。

**只新增任務**時送出 `plan: null` 和 `execution_impact: "declared"`。至少一項變更，僅允許 add。決策處置須空白，範圍處置與既有交付保持原樣。新交付只能引用此次新增的任務，不能引用文件。新定義的 `plan_basis` 須等於目前工作計畫引用，尚無計畫時明列 null。工作原有計畫與文件版次不變。尚無計畫依據的任務可儲存與讀回，但不可認領。

**儲存工作計畫**時提供文件原文及預期版次，新增計畫版本。所有新增或替換的任務定義使用新計畫的精確引用。首次提供計畫且仍有未結束任務時，必須宣告 `declared`。工作為列在 unaffected 的任務逐一建立新定義，沿用任務內容，只補上首版計畫依據。已取消的任務維持原定義。後續編寫計畫時，unaffected 任務已經有自己的計畫依據，保持其原版本。

例如先新增一張「核對班表」任務卡，重新開啟工作即可看到說明與完成條件。任務定義第 1 版暫無計畫依據。首次補上整份工作的計畫後，原卡的定義升為第 2 版，計畫為第 1 版。之後再新增一張任務卡，工作計畫仍為第 1 版，沒有新增同內容的文件。

文件/decision/input refs 存在；改掉 decision basis 文件須明示 disposition，移除 decision_ids 關聯須 waive。decision dispositions 不重複、expected_decision_revision 正確、basis 存在；reconsider→pending 新版本，carry_forward 要原 decided 且合法決定者、保留 value，waive 要合法決定者/value=null；全部保存新 decision history。既有 CompletionRequirement 完整保留，IDs 去重，新增引用存在且至少一個 task/document；任何 disposition 清單改變要 change_scope；follow_up 非 null。存在 tasks 時要非空交付清單。最後驗證完整 DAG、limits/header 預算。任一步失敗整筆不接受。

特有拒絕：invalid_task_changes、missing_task_disposition、undeclared_execution_change、invalid_plan_basis、task_exists/task_not_found、terminal_task、active_assignment、definition_conflict、decision_disposition_required、decision_revision_conflict、decision_actor_mismatch、decision_required、invalid_requirements、requirement_history_required、missing_follow_up、document_revision_conflict、document_role_conflict、revision_not_found、invalid_dependency/dependency_cycle、limit_exceeded。R03/B06–B08/V06/V17/V18 需驗證原 plan/tasks/decision 全部保留；V21 禁止截斷狀態驗證。

## 合作邊界與操作語意

[Workflow entity 規格](../entity/workflow.spec.md) 保有 CD-01–CD-09 的不變條件。所有寫入經同一聚合接受點；子實體引用不授予獨立 CRUD。重試、排序、原子性、可信 clock／ID 與事件名稱依 OP-01；不引入新的租約、排程或批准階段。

## 接受與驗證期待

驗收情境：R03、B06–B08、V06、V17、V18、V21；新測試定位標籤 `FT-C02`。[命令正式測試規格](../../../tests/collaboration/workflow/commands.test-spec.md) 應以正例及拒絕讀回驗證上述結果；[跨命令不變條件測試規格](../../../tests/collaboration/workflow/invariants.test-spec.md) 補驗原子性與歷史。
