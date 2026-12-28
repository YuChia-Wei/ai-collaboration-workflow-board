# 讀取指定 Task 定義（CQ-05）

## 行為契約

- 觸發者：可信身分及 read 能力的呼叫者；身分來自 adapter，不接受 payload 指定 owner／actor。
- 輸入 envelope：`service_contract_version,schema_version,query,payload`，精確版本相等，拒絕未知欄位。
- required payload：`workflow_ref,task_id,definition_revision,at_revision`；所有 required 欄位都須提供；schema 允許 null 時也不得省略。
- 前提：本查詢指定的 owner／store／project 的完整範圍或 WorkflowRef 可讀；查詢授權先於私有讀取；必要版本與 cursor 依本用例及共通規格驗證。
- 可觀察輸出／後置條件：以下結果契約；查詢不建立 assignment、不改 task／decision／Workflow lifecycle、不增加命令事件。

## 結果與規則

task_record=`workflow_ref,snapshot_revision,summary,definition,progress,result`。讀取精確的快照及定義版次。`snapshot_revision` 是工作流快照版次，`summary.definition_revision` 是任務定義版次。摘要另含 `id,title,status,dependencies,plan_basis,assignment,ready,claimable,blocking_decision_ids`。

摘要與定義的 `plan_basis` 相符。任務先於計畫建立時，兩處都回傳 null，`ready` 與 `claimable` 均為 false。首次補計畫後，以新工作快照及新定義版本讀取該任務的計畫依據。已取消的任務仍可保留未指定計畫的原定義。

在指定工作快照中，`progress` 提供該任務最近一次成功回報的摘要、證據識別、回報人及時間（`summary,evidence_ids,actor,at`）。尚未回報時為 null。後續回報取代先前的進度摘要，完成成果仍由 `result` 獨立呈現。查詢不會把進度視為已完成，也不會因重新指派而把回報人改成目前承接者。

所有精確欄位、required、nullable、enum、陣列上限與錯誤形狀以固定 schema 的 query 及 named result definition 為準。
[共通 envelope、容量、錯誤與快照邊界](../workflow/behaviors/command-acceptance.spec.md) 固定完整 context header、同 revision 分頁／點讀及 missing 語意；必須讀到指定修訂。Find 不宣稱跨 Workflow 原子全站 snapshot。Resume 是 context 加按需指定版本讀取的 client 用例，不自動 claim。

## 拒絕、失敗與操作語意

未認證／未授權拒絕不洩漏他人資料。形狀或版本錯誤回報給呼叫者。

指定 task／definition revision 不存在時明確 not_found／revision_not_found；無法保存 at_revision 對應 snapshot 時回 snapshot_expired。不得用目前定義或目前 assignment 代替指定 snapshot 狀態；definition_revision 及 at_revision 都必須為正整數。

## 接受與驗證期待

驗收情境：R03、R06、V11、V17；查詢定位標籤 `FT-Q05`。[查詢正式測試規格](../../tests/collaboration/queries.test-spec.md) 指定 setup、observable oracle 與真實 storage／client 證據；[協定正式測試規格](../../tests/collaboration/protocol.test-spec.md) 補 wire、bytes 與版本。
