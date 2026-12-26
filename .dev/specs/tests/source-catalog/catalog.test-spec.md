# ExternalSources 來源觀察、固定目錄與副本驗收

## 測試資料

固定 Git 資料集由測試環境提供。來源 unknown 或歷史 done/deferred 不得推導為人工工作的生命週期。[固定來源目錄](../../source-catalog/queries/catalog.spec.md) 只供查詢。[產品來源副本](../../source-catalog/replica.spec.md) 另有暫存及發布操作，兩者均不取得原始來源的寫入權。

## GWT 情境與具體斷言

### FT-S01

**Given**：catalog installation workflow 同 ISSUE-354 存在 task canonical 及舊重複來源。

**When**：sourceprojection/list。

**Then**：唯一 ISSUE-354 來源/tasks/；rawtimestamp `2026-09-23T16:10:34+00:00`不改；deferred 保留；source-only 結果文字不被升為產品通過。

### FT-S02

**Given**：來源紀錄 W缺 lifecycle/status/final/time。

**When**：detail/documentread。

**Then**：statusnull、lifecycle 未宣告；一版 snapshot，created_atnull、final 未宣告；不捏造歷史。

### FT-S03

**Given**：固定 catalog201WF／1752docs；20unrecorded。

**When**：list limit5,statusunrecorded。

**Then**：total20、items5、has_moretrue；每項 statusnull、摘要不含完整 documents。

### FT-S04

**Given**：固定資料集版本為 40 個 `a`，來源工作 `W1` 有文件 `D1` 第 1 版及已知 SHA-256。產品 P 的原生協作也有同名工作及關聯 PBI，人工紀錄中沒有 `W1`。產品 P、Q 均尚未發布來源副本。

**When**：經 YARP 嘗試匯入固定目錄，並以來源工作 ID 寫入人工日誌。分別以不符的雜湊查原件、損壞測試資料集的原件及目錄。另在 P 以唯讀及可規劃身分暫存副本，重送相同請求，依序測試錯誤內容、缺件發布、補齊後發布及重送發布。

**Then**：

- 本機可規劃使用者及唯讀憑證嘗試匯入均得到 403。人工日誌得到 404 `workflow_not_found` 且無回執。固定工作內容及文件原始位元組不變。
- 以錯誤雜湊讀文件得到 404 `document_not_found`。原件雜湊不符時讀取失敗，目錄雜湊不符時狀態與工作詳情查詢均失敗，皆為 503 `digest_mismatch`。
- 唯讀憑證暫存副本得到 403。可規劃使用者重送相同暫存請求得到原回執，head 仍為 0。錯誤內容得到 400 `chunk_hash_mismatch`，缺件發布得到 409 `missing_chunks`。補齊後尚未發布的版本仍不可見。
- 完整發布只推進一次 head 至 1，重送得到原回執。P 能讀回指定版本及精確位元組，Q 的清單仍為空。既有 PBI、協作及固定資料集維持原狀。
- 已有發布版本時，失敗批次不保留部分寫入，缺件或競爭落敗不得覆蓋既有版本。同一 head 上並行發布最多一個成功。

**本機驗收**　[core.mjs](../../../../src/Tests/Acceptance/Board/core.mjs) 的 `verifyReadOnlyCatalog` 使用 `/api/local/source-catalog` 與產品人工紀錄入口，`verifyReplicaPublication` 使用 `/api/local/source-replica/commands` 和 `/queries`。[ReplicaRoundTripTests](../../../../src/Tests/ExternalSources/SourceArchive.Tests/ReplicaRoundTripTests.cs) 的 `Failed_batch_is_atomic_and_byte_budget_reports_the_exact_remaining_chunk` 與 `Only_one_competing_activation_advances_head_and_staged_versions_do_not_replace_published_data` 驗證既有版本及競爭情境。

**未驗證範圍**　外部提供端如何產生固定資料集、切換啟用版本及失敗時回滾，由提供端另行驗證。產品副本的交易測試無法證明外部提供端具備相同保證。

### FT-S05

**Given**　隔離產品尚未發布[來源副本](../../source-catalog/replica.spec.md)。

**When**　在 320 × 780 的瀏覽器開啟「來源副本」。

**Then**　看得到尚無已發布副本的提示。整頁內容寬度等於 320 CSS 像素，無須橫向捲動。

**另待驗證**　有已發布版本時，展開產品權限及匯入限制，將副本工作區從寬版縮至 780 CSS 像素以下。清單與詳情須由並排改為上下排列，篩選控制可換行，長識別不撐寬整頁，所選版本不變。

### FT-S06

**Given**　可規劃使用者準備一份本機來源，含已完成的任務、格式錯誤的任務檔、報告、空檔及二進位檔。

**When**　在 1280 × 800 從「本地 Manifest 與檔案匯入」選擇目錄並開始暫存與啟用。服務已接受啟用後中斷回覆。

**Then**　網頁自動回到該固定版本的看板。本例的暫存、區塊寫入、啟用各只送一次，版本修訂為 1。看板保留原始 `done` 與結果，並提示投影不完整。完整 Manifest 驗證通過，空檔與二進位檔下載後逐位元組符合來源。

**測試入口**　[SourceArchive/browser.mjs](../../../../src/Tests/Acceptance/SourceArchive/browser.mjs) 涵蓋 FT-S05 空清單及 FT-S06。手動輸入操作編號查詢與載有資料的窄版仍需另驗。

### FT-S07

**Given**　依[兩個上下文的責任](../../domain-map.md#externalsources-的兩個限界上下文)，同一個隔離產品的目錄與副本皆從修訂 0 開始。先以操作識別 A 保存一份 partial 的觀察，含 #12 版本 v5。此時已發布副本清單應為空。

**When**　依[副本契約範例](../../../../src/BC-Contracts/SourceReplica/examples.json)接收 logical-0001，發布使用相同識別 A。讀回目錄後，以另一操作將目錄替換為 complete 且零筆，再查觀察回條並重送副本發布。

**Then**　發布後目錄仍是修訂 1、partial、v5。替換後目錄為修訂 2 且清單空白。兩邊各自取得原來的成功回條，副本清單只有 logical-0001，修訂仍為 1。指定版本的檔案仍是 `sample` 加一個 LF。

**測試入口**　[ReplicaRoundTripTests](../../../../src/Tests/ExternalSources/SourceArchive.Tests/ReplicaRoundTripTests.cs) 的 `Observation_and_archive_keep_independent_revisions_and_receipts_for_the_same_product` 使用同一個真實 SQLite 資料庫。這個情境驗證交錯寫入與回條範圍，競爭發布另見 FT-S04。
