# Board Web 瀏覽器呈現與寫入協調 正式測試規格

## 測試資料

受控 HTTP responses、固定 source catalog、可觀測 DOM／network；每情境隔離 browser sessionStorage 與 pending body。使用者的實際網站／資料不可作 fixture。

## GWT 情境與具體斷言

### FT-U01

**Given**：source detail 含 unknown status、原 timestamps、external refs、binary attachment metadata。

**When**：browser 載 detail/doc。

**Then**：顯示未記錄／來源限定、原 timestamp；binary 只描述固定 link/size/hash 及實體在 repo，不假裝 bytes 已遷入；人工 model 不適用；無 source 編輯 controls。

### FT-U02

**Given**：Markdown 含 script/iframe/img、javascriptlink、relative saved doc、relative 未保存 file。

**When**：browser renderMarkdown。

**Then**：危險 tags/attributes 被清理；savedrelative 指本地 document；未保存 relative 僅在 HTTPS 無 credentialrepo/commit 可構造固定 Gitlink；外部 targetblank+noopener noreferrer；rawview 保留 escaped 原文。

### FT-U03

**Given**：commandO1 已提交但 fetcherror 或無效 json；sessionStorage 存 pendingbody；使用者保留 input。

**When**：點確認／重試原操作。

**Then**：先 GEToperationO1，404 才重送相同 body/ID；accepted 清 pending/refetch；5xx 維持 pending；不同 payload 不能提交直到協調；409 保留可核對輸入且不自動新 ID 重播。

### FT-U04

**Given**：list/requestA 慢於 B；先選 WF1 後 WF2；docF1 慢於 F2。

**When**：舊 A/F1response 遲到。

**Then**：serialguard 使畫面維持 B/WF2/F2；不顯示錯 workflow 文件；document 按需讀而非列表帶原文。
