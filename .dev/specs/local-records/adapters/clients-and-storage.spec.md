# Local HTTP、CLI、MCP 與 storage adapters

## Interface contract and mapping

瀏覽器、CLI 與 MCP 透過同一個本機 YARP 入口選取產品。HTTP 資源位於 `/api/local/products/{productId}/records/local`，以下列出相對路徑。查詢及命令使用 `?namespace=demo` 或操作者指定的 namespace。每個已登錄產品在各 namespace 的授權、事件與回條各自獨立。

| HTTP | 輸入與授權 | 可觀察結果 |
| --- | --- | --- |
| GET `/workflows` | read，可提供 external_link | workflows 與 total。按連結完整比對文字或 object.url |
| GET `/workflows/{id}/context` | read | 完整上下文、事件、文件索引與缺漏清單 |
| GET `/documents/{id}/{revision}` | read，帶 workflow_id | 指定正整數修訂的原文及 SHA-256；不存在回 404 |
| GET `/operations/{id}` | read | 已接受回條，不存在回 404 |
| GET `/events` | read，after 預設 0 | 所有 seq 大於 after 的事件 |
| GET `/blobs/{hash}` | read | 所選產品與 namespace 已保存的 hash 與 blob_base64 |
| GET `/export` | export | 固定 cutoff 的 portable package |
| POST `/commands` | write，approve 命令另需 approve 角色取代 write；最大 2 MiB | 已接受回條；服務按保存的回條與預期修訂裁定重送及競爭 |
| POST `/preflight` | read，本文為套件 | 核對封裝、歷史及內容；目標紀錄保持原狀 |
| POST `/restore` | 新目標目前的 write，帶 namespace 與 package | 在全新工作紀錄資料空間完整還原並讀回驗證；已有資料回 409 |

YARP 的本機入口驗證 Origin，再將 API 請求與內部服務憑證轉送給 Board。產品的 token 綁定由 API 主機載入，命令本文不決定角色。JSON 回應禁止快取。從產品的工作紀錄畫面可核對 expected_revision、原請求與回條，讀取精確文件修訂與封存紀錄。[操作與主機設定](../../../../src/WorkRecords/README.md)

## CLI / MCP interface and retry failures

CLI 提供 context/list/operation/export/submit，base 預設 http://127.0.0.1:5180、namespace demo、token可由WORKFLOW_TOKEN提供。HTTP client timeout=3秒且關閉proxy；這是現行binding，不是產品全域SLA。Read輸出 `{status,data}`，成功 exit0 否則1；export只在200寫output。submit讀JSON檔及指定outbox，輸出持久entry。Outbox必須在Git以外或explicitly ignored且untracked runtime目錄；tracked/nonignored paths拒絕，不偷偷把紀錄寫進repo。

`LP-08`：entry保存 command/status/attempts/observations，status pending/accepted/conflict/rejected，same ID另一command本機即拒絕。每次retry先read receipt；200且payload_hash相符→accepted、不同→conflict；401/403→rejected；404才允許原command POST；其他lookup failure保持不確定。Lifetime最多3 attempts，跨session持久化；lookup network failure也消耗attempt防無限迴圈。POST200 accepted，409 conflict，其他<500 rejected，5xx/network保留pending。最後仍可一次bounded read-only reconciliation；exhaustion時pending+retry_exhausted=true，不再POST。檔案以temp+replace保存。不能改身份、換Git儲存或自動增revision逃避conflict。

`LP-09`：MCP為stdio每行JSON-RPC2.0，initialize回protocol2025-03-26、serverInfo local-workflow-records/0.1.0、tools.listChanged=false；必須initialize及notifications/initialized後才tools/list/call，ping回{}。Tools僅workflow_context(namespace,workflow_id)、workflow_command(command)、operation_result(namespace,operation_id)。Tools/list schemas對外禁止附加欄位，但bridge實際轉發仍由HTTP/application驗證，不聲稱bridge完整schema驗證。Call result為text content JSON `{status,data}` 且isError=status≥400；unknown method→-32601；bridge解析/參數/未知tool例外→-32602。Token取environment，不從tool argument授權。

## Repository boundary policies

`BA-07`：Local HTTP 只 bind127.0.0.1；bearer→bindings 中 principal+namespace role，read/write/approve/export 分開。CLI/MCP 使用 HTTP client，不能直接碰 SQLite。Client/session 是自報 metadata。完整 route/command/package/outbox 行為見 [Local 行為與查詢](../workflow/behaviors/queries.spec.md)及[可攜套件](../portability/export-restore.spec.md)。SQLite repository 在同一個寫入交易內核對權限對應的原操作與修訂、保存紀錄、原文、附件及回條；context 與 export 各使用一致的讀取交易。

`BA-08`：SQLite BEGIN IMMEDIATE 把完整 command 接受流程圍在 write transaction，context/export 用 read transaction，WAL 下 state/events 一致 cutoff。可攜 export 不包含 token；歷史 role_mapping 只是描述，restore 必須提供新 current bindings。preflight 不寫 target；local reducer isolated replay 是校驗手段，絕不能重播 external effects。若改為 DB+object storage，先保存 immutable hash bytes，再 commit reference；資料參照須在對應內容完整且可讀時才可發布。Orphan 清理需要獨立 retention 決策，不得當本次 restore cleanup 延伸授權。

## Identity mapping

`LP-01`：bindings 為 token→`{principal,namespaces:{namespace:[roles]}}`。ROLES=`read/write/approve/export`，各 permission 必須個別存在；write 不自動 imply read/export/approve。Token 缺 binding→401 unauthenticated；namespace 沒有該 role→403 forbidden。Read/context/document/event/blob/operation 需 read，command 除 approve 都需 write，approve 需 approve，export 需 export。Binding 檔與 token 不寫 tracked source、browser storage 或 export。這是 local synthetic bearer binding，不是生產 login。

Command envelope：`namespace/workflow_id/operation_id/expected_revision/type/payload`，optional `client/session`（缺則 unknown）；namespace/operation ID 非空 string，client/session 為 nonblank text。expected_revision 是 type=int 且≥0，bool 拒絕。payload object，type 僅九種 command。Principal 來自 binding；client/session 自報，不供授權或 Agent identity。

## Verification expectations

LP-01/07/08/09、BA-07/08：roles、routes、response errors、跨session lifetime budget、no-Git fallback、MCP初始化/工具/namespace、read/write atomicity。


## 本機可攜紀錄的操作與驗收

從「管理與資料 → 工作紀錄」切換至「本機可攜紀錄」。畫面以「紀錄編號」對應 `workflow_id`、以「步驟」對應 `steps`。若要建立或認領協作任務，「工作流（另開分頁）」會開啟同產品的工作流。兩者[獨立保存](../../domain-map.md#使用者看到的名稱)。

| 讀者的操作 | 成功與失敗時可觀察的結果 |
| --- | --- |
| 選擇 namespace（預設 `demo`）並輸入 token | 具讀取權時列出紀錄，選取後顯示目前修訂、目標、狀態、交接及缺少的必要文件。切換 namespace 或更換、清除 token 時移除前一範圍的清單、詳情與表單。未授權的查詢顯示拒絕。Token 僅存於頁面記憶體。 |
| 新增工作紀錄、編輯紀錄與步驟 | 建立時一併填寫來源儲存庫、分支、提交、政策與範本版本。在概覽變更紀錄狀態與下一步。在「步驟」新增有順序的步驟，完成時須填結果並選取證據。完成步驟不會自動結束紀錄。見[可攜紀錄命令](../workflow/behaviors/commands.spec.md)與 [FT-L17、FT-L18](../../tests/local-records/workflow.test-spec.md#ft-l17)。 |
| 核對操作或使用進階命令編輯器 | 成功後更新紀錄，回條收在「最近一次操作明細」。可查詢原操作回執，或編輯 JSON、核對預期修訂與操作編號。進階命令包含 `approve`，仍須獨立批准權及符合審閱人資格。 |
| 同一人於網頁或 CLI 匯出 | 使用 export 角色，將所選 namespace 的完整 `workflow-portable` package 存成本機 JSON。可用 preflight 確認內容，另給新的 bindings 與尚未存在的 target 執行 restore。篡改附件、語意歷史、角色或已接受回執應拒絕；目標原有資料保留。[完整匯出與還原](../portability/export-restore.spec.md) |
| CLI 結束，由新的 MCP session 接手 | 新 session 經 `workflow_context` 可讀前次已保存的文件、證據、event 與交接，也能用 `operation_result` 查詢回執。CLI 在回覆中斷後依同一份 outbox 經 HTTP 查詢回執，核對成功只會有一次寫入。另一 namespace 或宣稱的 client/session 標籤不能取得額外權限。 |
| 停用舊 store 後續作 | 以乾淨 target 成功 restore，新的 write binding 可在原 revision 後續作，停用的身分不能寫入。歷史作者及其角色仍然可查。再次要求還原至同一目標時拒絕覆寫。 |

CLI 提供 context、list、operation、export、submit；stdio MCP 提供 workflow_context、workflow_command 及 operation_result。

瀏覽器的待確認命令依產品、模式、namespace 與憑證指紋隔離。重載後要回到原範圍並重新提供憑證，才能依[瀏覽器 EB-11](../../board-web/adapters/browser.spec.md)重試核對原命令。上述 LP-08 的三次嘗試上限只適用於 CLI outbox。
