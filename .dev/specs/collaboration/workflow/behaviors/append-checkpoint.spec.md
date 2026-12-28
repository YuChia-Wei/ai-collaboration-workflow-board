# 追加觀察與下一步（UC-19）

## 行為契約

- 觸發者：由可信身分邊界提供的呼叫者，能力及目前狀態須符合下列前提。
- 輸入 payload：observation、next_step、document_refs；精確 required／nullable／型別／長度依目前 schema。
- 前提：read、plan；指定文件引用存在；終態也可追加；並滿足 [共通命令接受規格](command-acceptance.spec.md) 的 envelope、身分、CAS、終態及容量規則。
- 可觀察輸出：成功回 accepted receipt；確定且可持久記錄的拒絕回 rejected receipt。未知結果依 OP-01 協調，不能冒稱拒絕。
- 後置條件：新增 checkpoint；task、assignment、decision 與 Workflow 狀態不變；成功增加 Workflow revision 一次，狀態、facts、event 與 receipt 原子可見。
- 拒絕／失敗：revision_not_found，以及 ID port 錯誤；一般形狀／身分／CAS 錯誤仍適用。拒絕不留下部分領域效果。

## 規則、狀態效果與替代路徑

payload=`observation,next_step,document_refs`；observation≤8000、next_step≤4000、refs≤32；read/plan，終態可追加。指定 refs 存在；服務產生 checkpoint ID、保存實際 actor、時間及 workflow revision。保持 task/assignment/decision/Workflow 狀態。Framework conditional checkpoint 須經明確 adapter 映射，不得塞任意 payload 模擬 task lifecycle。

## 合作邊界與操作語意

[Workflow entity 規格](../entity/workflow.spec.md) 保有 CD-01–CD-09 的不變條件。所有寫入經同一聚合接受點；子實體引用不授予獨立 CRUD。重試、排序、原子性、可信 clock／ID 與事件名稱依 OP-01；不引入新的租約、排程或批准階段。

## 接受與驗證期待

驗收情境：R02、R06、V11；新測試定位標籤 `FT-C19`。[命令正式測試規格](../../../tests/collaboration/workflow/commands.test-spec.md) 應以正例及拒絕讀回驗證上述結果；[跨命令不變條件測試規格](../../../tests/collaboration/workflow/invariants.test-spec.md) 補驗原子性與歷史。
