# Local Records 用例與客戶端整合 正式測試規格

## 測試資料

這是另一個 workflow-record context，states planned/active/blocked/completed 等以本機 validation 為準；不要套 Boardtaskassignment 語意。.NET、Git、YARP loopback HTTP 與 SQLite，CLI/MCP 使用獨立子程序。測試每次產生個別 token、產品、資料庫與 namespace。角色 writer/read/export、reader/read、reviewer/approve 與 principal 分開；沒有線上登入、externalwriter 或真實資料 migration 授權。

## GWT 情境與具體斷言

### FT-L01

**Given**：50 steps synthetic-416，CLI A 寫 log 後退出，新 MCP B initialize/listtools。

**When**：B context 後按 revision 續寫 log（有意 cross-client 序列）。

**Then**：context 完整 50 steps、missing-required 明列、handoffs/evidencefailure/sourcecommit 保留；B 新事件 revision+1；transcript real_agent_E2E=false；不證真實 agents。

### FT-L02

**Given**：50 steps、external link example.invalid/416。

**When**：HTTP list external link。

**Then**：一筆 workflow、50 steps；沒有 providerwriter；不創建 Issue。

### FT-L03

**Given**：兩 log 同 expected revision，不同 operation ID。

**When**：真正兩 threadHTTP 同時 POST。

**Then**：sorted status=[200,409]、revision delta1；loser 不留 event/receipt。

### FT-L04

**Given**：T2planned，未有 evidence。

**When**：update_step completed（另列先 active 再 missing evidence complete）。

**Then**：illegal_transition 或 missing_required_evidence 422；snapshot 不變；該 operation 查 404（既有 local 語意）。

### FT-L05

**Given**：O1log durable 但 response 被丟；clientoutboxignored；離線 port1 另列。

**When**：submit 原 O1；另列原 ID 改 body。

**Then**：originalaccepted once/replay 相同；改 body 409；offline 最多 3 attempts（operation GET 失敗也消耗 attempt，可能 0 POST）,pending/retry_exhausted；readerdenial 一次即 rejected、不 retry。

### FT-L06

**Given**：writer/demo；reader 只讀；reviewer 批准；invalid token/other namespace。

**When**：各列讀/寫/approve/acl/publish/sql/create_issue／Originoutside。

**Then**：other 403、invalid 401、writer privileged 403、reader write 403、reviewer approve 200 但 log 403、outside Origin 403；trusted principal 不取 payload actor。

### FT-L07

**Given**：final plan revision 1 附 DEC-1；scratch optional。

**When**：doccreate/revise-addendum/rename/archive 各獨立列。

**Then**：final 無 relation 422；明確 addendum 新增 rev 2，revision 1 decision refs 保留；rename 不改歷史；scratch tombstone；指定 plan revision 1 原文可讀。

### FT-L08

**Given**：required_documents 含 plan；另列 indexed-only required flag=false 但 index 含它。

**When**：archive document。

**Then**：required_document_archive_forbidden 422，payload 不變；只有 indexed-only 且 required=false 的文件移出必要 index 後才可 archive；required=true 的文件必須保留必要索引，不能藉移出繞過；optional 兩版+tombstone export/restore 等值。

### FT-L09

**Given**：E1blob=`atomic`bytes、base64 有效、command/result/outcome/source/environment 完整。

**When**：evidence command。

**Then**：blob hash 為原 bytes 的 SHA-256，metadata 不存 base64；duplicate ID 拒絕；invalid base64→invalid_blob；>1MiB→blob_too_large 413；不能執行 evidence.command；跨 namespace blob 404。

### FT-L10

**Given**：reviewer 具 approve；finaldoc 由不同 principal 作者；另一列 reviewer 曾撰寫同 workflow 任一文件／non-final。

**When**：approve document。

**Then**：保存 current final revision+actual principal；同 workflow 曾撰寫任一文件的 principal → independent_approval_required 403，non-final→not_final；writer 無 approve 先拒絕。

### FT-L11

**Given**：completed step T1 有 result/E1。

**When**：update_step 不帶 status 但 result 空白／evidence=[]；或 evidenceidsmissing/string/null。

**Then**：missing_required_evidence／invalid_step_relationship 422；既有 complete 成果不能退化；export 仍 valid。

### FT-L12

**Given**：activeWF 必要 plan；plannedcandidate 加入 missingdoc；completed WF 另列。

**When**：completed＋required_documents=[new-missing]；或 completed 後 add unfinished step。

**Then**：missing_required_documents/incomplete_steps；候選完整狀態驗證；終態仍可 log/finaladdendum 但不能重開或破壞結案。

### FT-L13

**Given**：evidence 內容 null/blank/emptyenv/inventedoutcome 各列；有效 failed evidence 另列。

**When**：evidence 或 complete resultwhitespace。

**Then**：invalid_evidence_content 或對應 422；failed evidence 可保留調查完成，不能被寫成 passed；result 空白不能 complete。

### FT-L14

**Given**：maximum write attempts 已用完但最後 O1 可能 accepted；另列第三次 response 丟失。

**When**：再 submit/reconcile 原 outbox。

**Then**：仍先 operation GET；accepted 停止 POST；attempt budget 不阻止讀回；保持原 ID 與 result。

### FT-L15

**Given**：context 讀取中另一 connection 可寫下一 revision。

**When**：context 一次。

**Then**：workflowrev 與 events[-1].after_revision 同 snapshot；後續 context 才見 rev+1；不混版。

### FT-L16

**Given**：receipt INSERT trigger abort，evidence blob 候選已準備。

**When**：command evidence。

**Then**：SQLite IntegrityError；workflow/events/operations/blobs 全 rollback；atomicblob hash 無 row。

### FT-L17

**Given**　在隔離產品切換到[本機可攜紀錄](../../local-records/adapters/clients-and-storage.spec.md)，以具讀寫權的憑證選用 `demo`。頁面說明以命名空間保存步驟、文件與附件。

**When**　透過表單建立「可攜盤點」，來源為 `inventory/main` 的 `r77`，政策與範本版本分別為 3、5。將紀錄改為進行中，下一步改為「核對設備」。在「步驟」新增順序 7 的 `check` 並啟動，提交證據 `proof`，選取此證據並填「盤點完畢」完成步驟。

**Then**　建立時提示「已建立工作紀錄」。六次儲存各推進一版，從服務讀回的來源與版本符合輸入。`check` 為 `completed`，保留順序、結果及證據識別。整份紀錄仍為 `active`，下一步仍是「核對設備」。

### FT-L18

**Given**　`demo` 有一筆可見的「可攜盤點」，同一憑證沒有 `forbidden` 讀取權。

**When**　改用 `forbidden`，再切回 `demo` 選取該紀錄並清除憑證。

**Then**　未授權的範圍顯示拒絕且看不到原標題。清除憑證後標題與編輯欄位均消失。

**測試入口**　[record-forms.mjs](../../../../src/Tests/Acceptance/WorkRecords/record-forms.mjs) 的 `verifyRecordForms` 涵蓋 FT-L17、FT-L18。可攜模式的遺失回覆情境另需以兩組憑證、兩個 namespace 驗證，其他範圍不得顯示或重送原命令，回原範圍才可依 [FT-U03](../board-web/browser.test-spec.md#ft-u03) 核對。
