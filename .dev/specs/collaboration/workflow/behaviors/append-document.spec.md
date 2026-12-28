# 追加文件版本（UC-03）

## 行為契約

- 觸發者：由可信身分邊界提供的呼叫者，能力及目前狀態須符合下列前提。
- 輸入 payload：document、purpose；精確 required／nullable／型別／長度依目前 schema。
- 前提：read、plan；文件目前版次匹配；purpose 不變；Workflow 終態也可追加；並滿足 [共通命令接受規格](command-acceptance.spec.md) 的 envelope、身分、CAS、終態及容量規則。
- 可觀察輸出：成功回 accepted receipt；確定且可持久記錄的拒絕回 rejected receipt。未知結果依 OP-01 協調，不能冒稱拒絕。
- 後置條件：追加原文及 hash、更新文件 head；目前 plan 不變；成功增加 Workflow revision 一次，狀態、facts、event 與 receipt 原子可見。
- 拒絕／失敗：document_revision_conflict、document_role_conflict、limit_exceeded；一般形狀／身分／CAS 錯誤仍適用。拒絕不留下部分領域效果。

## 規則、狀態效果與替代路徑

payload=`document,purpose`；purpose=`supporting|result`，document `{document_id,expected_document_revision,content}`。read/plan；允許終態附加。expected document revision 匹配 head（首次0），purpose 不能改，content≤256000 UTF-8 bytes。由原文計 hash，追加 revision+1 history、更新 head；不改目前 plan、不改 task lifecycle。拒絕 document_revision_conflict、document_role_conflict、limit_exceeded。指定原文 hash 與 CRLF/LF 可重現；document 不是任意狀態 patch。

## 合作邊界與操作語意

[Workflow entity 規格](../entity/workflow.spec.md) 保有 CD-01–CD-09 的不變條件。所有寫入經同一聚合接受點；子實體引用不授予獨立 CRUD。重試、排序、原子性、可信 clock／ID 與事件名稱依 OP-01；不引入新的租約、排程或批准階段。

## 接受與驗證期待

驗收情境：R06、B14、V11；新測試定位標籤 `FT-C03`。[命令正式測試規格](../../../tests/collaboration/workflow/commands.test-spec.md) 應以正例及拒絕讀回驗證上述結果；[跨命令不變條件測試規格](../../../tests/collaboration/workflow/invariants.test-spec.md) 補驗原子性與歷史。
