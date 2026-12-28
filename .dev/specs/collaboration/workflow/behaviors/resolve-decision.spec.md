# 記錄決定或豁免（UC-17）

## 行為契約

- 觸發者：由可信身分邊界提供的呼叫者，能力及目前狀態須符合下列前提。
- 輸入 payload：decision_id、expected_decision_revision、basis、outcome、value、reason；精確 required／nullable／型別／長度依目前 schema。
- 前提：read、decide，且符合 required_decider；目前 pending；revision 與 basis 精確匹配；並滿足 [共通命令接受規格](command-acceptance.spec.md) 的 envelope、身分、CAS、終態及容量規則。
- 可觀察輸出：成功回 accepted receipt；確定且可持久記錄的拒絕回 rejected receipt。未知結果依 OP-01 協調，不能冒稱拒絕。
- 後置條件：追加 decided 或 waived revision；保存實際 actor／理由／時間；成功增加 Workflow revision 一次，狀態、facts、event 與 receipt 原子可見。
- 拒絕／失敗：decision_not_found、decision_revision_conflict、decision_actor_mismatch、decision_already_resolved、invalid_command；一般形狀／身分／CAS 錯誤仍適用。拒絕不留下部分領域效果。

## 規則、狀態效果與替代路徑

payload=`decision_id,expected_decision_revision,basis,outcome,value,reason`；read/decide 且符合原 required_decider。revision 及 basis 完整順序相等、當前 pending。outcome=decided 要非空 value、waived 要 null；新 revision+1/status，並記 value/reason/actor/decided_at history。拒絕 decision_not_found/decision_revision_conflict/decision_actor_mismatch/decision_already_resolved；形狀錯誤 invalid_command。Agent 不可自填 human；options 不是現行 value 枚舉限制。R03/B08/V18。

## 合作邊界與操作語意

[Workflow entity 規格](../entity/workflow.spec.md) 保有 CD-01–CD-09 的不變條件。所有寫入經同一聚合接受點；子實體引用不授予獨立 CRUD。重試、排序、原子性、可信 clock／ID 與事件名稱依 OP-01；不引入新的租約、排程或批准階段。

## 接受與驗證期待

驗收情境：R03、B08、V18；新測試定位標籤 `FT-C17`。[命令正式測試規格](../../../tests/collaboration/workflow/commands.test-spec.md) 應以正例及拒絕讀回驗證上述結果；[跨命令不變條件測試規格](../../../tests/collaboration/workflow/invariants.test-spec.md) 補驗原子性與歷史。
