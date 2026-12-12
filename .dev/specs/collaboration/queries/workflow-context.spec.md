# 讀取 Workflow 接手上下文（CQ-03）

## 行為契約

- 觸發者：可信身分及 read 能力的呼叫者；身分來自 adapter，不接受 payload 指定 owner／actor。
- 輸入 envelope：`service_contract_version,schema_version,query,payload`，精確版本相等，拒絕未知欄位。
- required payload：`workflow_ref,limit`；所有 required 欄位都須提供；schema 允許 null 時也不得省略。
- 前提：本查詢指定的 owner／store／project 的完整範圍或 WorkflowRef 可讀；查詢授權先於私有讀取；必要版本與 cursor 依本用例及共通規格驗證。
- 可觀察輸出／後置條件：以下結果契約；查詢不建立 assignment、不改 task／decision／Workflow lifecycle、不增加命令事件。

## 結果與規則

context 含版本/ref/revision/workflow header/tasks/decisions/handoffs/missing；limit 為 1–20，同一 revision，完整 header，集合有界分頁。

任務摘要的 `blocking_decision_ids` 列出[任務受到的全部待決阻擋](../workflow/entity/workflow.spec.md)，即使當頁 decisions 僅列出其中一筆，也須保留該任務的完整 ID 聯集。

草稿工作可以先有任務。尚無計畫依據時，任務摘要的 `plan_basis` 明列 null，`ready` 和 `claimable` 均為 false。尚未建立的依據不列入 `missing`。後續頁使用相同摘要規則。[首次補計畫](../workflow/behaviors/revise-plan.spec.md) 後，從新工作快照讀取新的定義版次與精確引用。

所有精確欄位、required、nullable、enum、陣列上限與錯誤形狀以固定 schema 的 query 及 named result definition 為準。
[共通 envelope、容量、錯誤與快照邊界](../workflow/behaviors/command-acceptance.spec.md) 固定完整 context header、同 revision 分頁／點讀及 missing 語意；必須讀到指定修訂。Find 不宣稱跨 Workflow 原子全站 snapshot。Resume 是 context 加按需指定版本讀取的 client 用例，不自動 claim。

## 拒絕、失敗與操作語意

未認證／未授權拒絕不洩漏他人資料。形狀或版本錯誤回報給呼叫者。

目標不存在或不可讀時明確拒絕；header 不能截斷。集合頁可少於 limit 以符合 bytes 預算，有非空剩餘須有效 cursor；單項放不進預算回 limit_exceeded，不回不會前進的空頁。missing 必須明列，不能宣稱完整。

## 接受與驗證期待

驗收情境：R02、R06、B05、V02、V11、V21；查詢定位標籤 `FT-Q03`。[查詢正式測試規格](../../tests/collaboration/queries.test-spec.md) 指定 setup、observable oracle 與真實 storage／client 證據；[協定正式測試規格](../../tests/collaboration/protocol.test-spec.md) 補 wire、bytes 與版本。
