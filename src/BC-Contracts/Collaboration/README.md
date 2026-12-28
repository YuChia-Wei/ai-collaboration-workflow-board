# 專案內的工作協作

.NET Board 經 YARP 在 `POST /api/local/collaboration/commands` 接受協作命令，在 `POST /api/local/collaboration/queries` 提供查詢。服務識別為 `workflow-board/collaboration/2`，訊息 schema 為 `2.0`。本機 store 為 `local`，project ID 使用已登錄產品的 GUID。[產品目錄及待辦](../Board/README.md)

## 本機操作者綁定

本機入口信任可連到該 loopback 服務的使用者。不帶 Authorization 時，服務使用單人空間的 `local-owner`，actor kind 為 `agent`，binding ID 為 `local-board`。部署層級的 `Board__Access=ReadOnly` 會把所有協作身分限制為讀取。外部 OAuth 2.0 整合排在本機 MVP 驗收之後。

同一個 owner 底下可為每個協作者配置獨立 bearer 憑證。服務從 `Board:Collaboration:Bindings` 依雜湊尋找有效綁定，以設定檔的身分與能力檢查每個請求。下列名稱使用 .NET 環境變數的雙底線表示法，索引從 0 開始。

| 設定 | 意義 |
| --- | --- |
| `Board__Collaboration__Bindings__0__TokenSha256` | 隨機高熵 token 的 SHA-256，64 個十六進位字元。客戶端透過 `Authorization: Bearer <token>` 提供原始 token。 |
| `…__SubjectId`、`…__BindingId` | 穩定的操作者與授權識別。輪替 token 時保留這兩欄，即可查回及重送相同操作。 |
| `…__Kind` | `agent` 或 `human`。只將可信且獨立的人員憑證設為 human。 |
| `…__Capabilities__0` 等索引項 | 從 read、plan、execute、manage、decide、change_scope 逐項配置。read 必填，其他項依工作授予。 |
| `…__ExpiresAt`、`…__Enabled` | 選填 UTC 到期時間。Enabled=false 停用憑證。移除綁定也會撤銷該 token。 |

環境變數變更後重新啟動服務，使新設定生效。停用或過期的憑證查詢回條也會被拒絕。不同 actor 即使同屬一個產品，也要通過目前 assignment 或決策所指定的身分檢查。請使用各部署的機密儲存或程序設定提供憑證與雜湊。

## 資料與身分

以 [schema.json](schema.json) 的 `$defs` 取得 command、query 與各類結果。每個命令帶完整目標、operation_id、expected_revision、command 與 payload，欄位大小寫固定。[examples.json](examples.json) 依 schema 定義名稱列出全部 21 個命令、11 個查詢及代表性讀回。

ProjectRef 由 store_id、namespace=personal、project_id 組成。WorkflowRef 再帶 record_kind=collaboration 與 workflow_id。目標產品必須已由目錄登錄。可信 owner、store 與行為能力限制所有讀寫。呼叫端核對回應的完整目標與要求的文件版本。同名 workflow、task 或文件可存在不同專案。

| 欄位 | 語意 |
| --- | --- |
| ID | 大小寫有別，1–160 個 ASCII 字元，首字為字母／數字，後續允許字母、數字、點、底線、連字號；保留字 constructor／prototype／__proto__ 不作實體 ID |
| Revision | 0–9007199254740991 的安全整數；create expected_revision=0，其餘命令 >0；指定文件版次 >0，沒有「0 表示 latest」 |
| Timestamp | Gregorian 年 0001–9999、UTC、固定毫秒，例 `2026-10-12T00:00:00.000Z`；使用 format assertion 驗證真實日期，不只 regex |
| Unknown／missing | Nullable 欄位以 null 表示明確未知；required 不可省略。沒有伺服器偷偷補預設後再 hash；空字串、null、缺欄位不同 |
| Text | Unicode scalar values，不做 NFC、換行、空白或大小寫正規化；拒絕孤立 surrogate |
| Number | Wire JSON 僅十進位整數 token，拒絕小數、exponent、-0、不安全整數及非有限數；ID 與任意精度數值使用字串 |
| 重複 key／額外欄位 | 重複 key 在 parse 階段拒絕，包括跳脫後同名；具體 DTO 拒絕未知欄位，不忽略 actor、owner 或未支援命令 |
| 集合 | 陣列順序保留並參與 digest；需去重的集合由 schema／domain 明列，不在 hash 前自動排序 |
| DocumentRevisionRef | document_id、正整數 revision、sha256 content_hash；屬於外層 WorkflowRef，不能靠同名 ID 跨 workflow 查詢 |

容量限制：request 300000 UTF-8 bytes、單份文件 256000 bytes、單筆 metadata 64000 bytes、context header 16000 bytes、context／page response 64000 bytes；每 workflow 最多 100 tasks、100 decisions，每 task 最多 32 dependencies，query page 最多 20 個項目，find 最多 50 筆。Schema 的 maxLength 是字元數，**不能代替 UTF-8 bytes 上限**。這些是接受限制，不是效能測試結論；需同時滿足筆數與 bytes。依 2026-10-17 owner 採用的 GAP-17 決定，單次請求不符合 schema（包括 maxItems／maxLength）回報 `invalid_command`；請求形狀合法，但 aggregate 累積容量或 UTF-8 bytes 超限，回報 `limit_exceeded`。Transport 的原始 request bytes 限制可在 schema 驗證前拒絕；不承諾同時違反多項限制時固定先報哪一項。不分段接受命令，也不靜默刪除欄位。所有寫入必須保證必要 context header 可在預算內完整取得。

每項任務的 `blocking_decision_ids` 最多 32 筆。取 `blocks.task_ids` 指向此任務及任務定義的 `decision_ids` 所引用的 pending 決策聯集，同一 ID 只計一次。`decision.open` 或 `plan.revise` 使聯集增加到 33 筆時，以 `limit_exceeded` 拒絕整筆命令。決策解決或豁免後釋出阻擋名額，仍計入每份工作最多 100 筆決策的限制。


HTTP／MCP adapters 都呼叫相同入口：

```text
executeCommand(accessContext, command) -> accepted receipt | rejected receipt
executeQuery(accessContext, query) -> typed query result
```

accessContext 由可信 identity adapter 提供 `owner_id`、ActorRef（subject_id、kind、binding_id）及操作能力；client payload 不得提供這些欄位。binding_id 是穩定的委派／存取 binding，並非 token 或秘密，也不因正常 credential rotation 自動換成另一個 actor。SessionRef 是描述性資訊，不能建立身分。

命令依下列操作能力授權。

| 能力 | 意義 |
| --- | --- |
| read | 可讀指定 owner／store／project 的資料及原 operation 結果 |
| plan | 在已授權 scope 內建立／修訂計畫與未承接 task 定義 |
| execute | 以目前可信 actor 認領及回報自己的 assignment |
| manage | 暫停、恢復、取消或明確釋出承接；不能冒記成原 Agent 的完成成果 |
| change_scope | 明確修改授權範圍或排除必要交付；一般 plan 能力不能替代 |
| decide | 同時符合 Decision.required_decider；人的決定必須來自可信 human actor |

授權先於私有資料讀取／回條回放。Assignment ID 不是 bearer token；同 owner 不等於同承接者。Decision 沿用、豁免、移除關聯或變更阻擋，也受原 required_decider 約束。認證及授權失敗不回傳他人的 current revision、documents 或 receipts。

## 專案選擇

協作客戶端介面規劃透過 ProductRegistry 處理專案選取，`project.create` 建立、`project.rename` 改名、`project.read` 讀取、`project.list` 分頁列舉、`project.operation.get` 核對登錄回條。列舉依穩定 ID 排序，每頁 1 至 100 筆；cursor 綁 owner、store、limit 與位置。管理命令使用 project_ref、名稱及預期修訂，成功或拒絕分別回傳有持久記錄的 project_receipt。對應的現行 HTTP 入口見[產品登錄](../Board/product-registry.md)。

## 工作命令

每個命令固定攜帶 profile、schema、完整 WorkflowRef、operation_id、expected_revision、command、payload。Command 與 payload 的精確欄位以 schema 為準。

| 命令 | 必須另外驗證的行為 |
| --- | --- |
| workflow.create | 建立 draft；不得覆蓋既有 ref；scope／skill／來源引用完整，允許先沒有 plan／tasks |
| plan.revise | 可只新增任務，也可儲存工作計畫並同時處理任務、決策與交付清單。只有提供計畫文件才會產生新文件版本。 |
| document.append | 只追加 supporting／result 文件；驗證原文 bytes、hash 與預期文件版本，不藉此更改目前 plan |
| workflow.start | Draft 有目前 plan、scope 及至少一個 ready task；ready 不依賴 workflow active |
| workflow.pause／resume | Active→paused／paused→active；pause 阻止新 claim，但現有 assignment 可以回報／交接／完成 |
| workflow.complete | Active／paused；必要交付完成或具合法處置、所有 tasks 終態、無有效 assignment 或結案阻擋；至少一個 task completed |
| workflow.cancel | 記錄原因及剩餘工作；將所有未終態 task 取消並使其 assignment 失效，不宣稱外部程序已停止 |
| task.claim | Active、pending、前置 completed、輸入條件滿足、無阻擋決策及 assignment；server 產生 assignment ID 與新 generation，綁定 actor／definition revision／plan basis |
| task.progress | Active／paused；actor、assignment ID、generation、definition revision 全部有效；不能改完成條件／scope |
| task.release／block | 原子保存 handoff 並結束 assignment；回到 pending／blocked。原承接者或具 manage 能力者可操作，保留實際 actor |
| task.unblock | 已記錄阻礙的處置，無 active assignment；blocked→pending，不自動 claim |
| task.complete | 有效承接；criterion_results 對應每個 completion criterion，索引不可重複／缺漏，全部 satisfied；保存結果並結束 assignment |
| task.cancel | Pending／blocked 可直接記錄原因；in_progress 須同一命令提供目前 assignment 與 handoff 並終止承接；不可把 cancelled 視為 dependency completed |
| decision.open | 新 ID、指定問題與決定者、明確 task／closure 阻擋範圍及依據版本；不能藉新增同名／替代問題解除既有阻擋 |
| decision.resolve | expected_decision_revision 及 basis 完整匹配；decided 要有 value，waived 的 value=null；決定者要求與授權同時滿足 |
| handoff.record | 保存資訊／完成後交辦意圖；沒有釋出語意。未完成工作的釋出須用 task.release／block，不能只留下 handoff 就認定釋出 |
| checkpoint.append | 保存觀察、指定文件 refs 與下一步；不改 task、assignment、decision 或 workflow lifecycle |

### 工作計畫與新增任務

工作計畫說明整份工作的做法與順序。任務說明只描述這一項工作，完成條件也逐項記在任務定義。Web、CLI 與 MCP 都使用 `plan.revise`，`payload.plan` 與每份定義的 `plan_basis` 均須提供，允許為 null 的情形如下。

| 操作 | 計畫與任務版本 |
| --- | --- |
| 只新增任務 | `plan: null`、`execution_impact: "declared"`，至少一個 add，不接受 replace、決策處置或範圍處置變更。保留既有交付，新交付只能引用此次新增的任務。計畫保持原狀，新任務的 `plan_basis` 必須精確等於目前計畫引用，尚無計畫時為 null。 |
| 儲存工作計畫 | 提供 DocumentWrite，新文件版本為 `expected_document_revision + 1`。新建或替換的任務定義使用新計畫的完整引用。已有計畫依據且列為 unaffected 的任務保留其原版本。 |
| 首次補計畫 | 有未結束的草稿任務時須宣告 `declared`。列在 `unaffected_task_ids` 的任務保留內容，由工作一併建立含首版計畫依據的新定義版本。已取消任務與歷史定義維持原樣。 |

所有未終態任務必須恰好出現在 `task_changes` 或 `unaffected_task_ids` 一次。僅未承接的非終態任務可 replace，變更後定義版次遞增。取消使用 `task.cancel` 並保留歷史。任何變更都要檢查完整依賴圖，禁止引用不存在的任務、自己、其他工作或形成循環。

以 [C07](examples.json) 的資料為例，若先送出 `plan: null` 並將 T1 的 `plan_basis` 設成 null，T1 定義第 1 版會保留在草稿中。下一次使用新的操作識別及最新工作版本，送出原 C07 的計畫、空的 `task_changes`、`unaffected_task_ids: ["T1"]`，其餘欄位保留。接受後計畫為第 1 版，T1 定義為第 2 版。直接送出原 C07 仍可同時建立計畫與 T1，各為第 1 版。

execution_impact=none 時 task_changes 與 decision_dispositions 必須為空，既有交付及處置清單必須相同。Declared 影響由有權呼叫者提出，服務僅驗證可機械判定的版本／引用／授權；不宣稱已理解自然語言差異。Plan 引用新決策依據時，decision_dispositions 必須明列；reconsider 產生新 pending decision revision 並保留原 revision，carry_forward／waive 須符合原決定者要求。決定紀錄本身不可覆寫，decide／waive 也產生新 revision。

必要交付引用的 task／document 必須存在；既有必要交付的定義保留，新增需求使用新 ID。原交付不再適用時，保留原定義並給予 excluded／follow_up 處置；處置異動要 change_scope 能力與理由，follow_up 須有可追溯 ref。Workflow 的原始 goal／scope／外部 refs 首版建立後固定；計畫與新增 task 表達後續細化，不提供任意 patch 擴大原始授權範圍。取消 task 的 reason 不能單獨替代範圍處置。Task.completed 只表明已提交對應完成條件的結果；服務的結構驗證不證明自然語言成果品質、發布或正式採用。

## 查詢與固定快照


| Query | 精確語意／結果 schema |
| --- | --- |
| capabilities | 只廣告實際可用的 profile、命令／查詢及 limits；未實作的 profile 不回傳 implemented。結果 capabilities |
| workflow.find | 在授權 owner、store 與 project 內搜尋有界摘要。結果 find_result |
| workflow.context | 在同一 workflow revision 取得完整 header（goal、scope、plan、skill、外部 refs、必要交付與處置），及 tasks／decisions／handoffs 有界頁面。結果 context |
| context.page | Cursor 綁定 owner、store、project、workflow、section、snapshot revision、查詢／頁面位置；同 revision 後續頁。結果 context_page |
| task.read | 以 at_revision 及指定 definition_revision 取得完整工作定義、對應狀態、assignment、最新進度與結果。回傳 task_record，未回報進度時 progress 為 null。定義及摘要同時呈現該版的 plan_basis。 |
| decision.read | 以 at_revision 及指定 decision_revision 取得問題、適用範圍、依據及決定結果／實際 actor。結果 decision_record |
| document.read | 按 DocumentRevisionRef 取得原文並核對 content_hash；不存在的版本回報 not_found，不能換成最新版。結果 document |
| operation.get | 先以 owner／store／project／operation ID 查原結果，再核對所請求的 WorkflowRef。結果 operation_result：accepted、rejected 或 unknown |

`workflow.context`、`context.page` 與 `task.read` 均保留未指定計畫的 `plan_basis: null`。任務此時 `ready`、`claimable` 皆為 false，尚未建立的計畫不列入 `missing`。承接及完成成果仍要求完整的計畫引用。首次補計畫後須重新讀取任務定義版本，再以最新版本認領。

Context header 不能截斷；集合頁可少於 limit 以遵守 bytes 上限，須提供 total、has_more、cursor。每個非空剩餘集合要有有效 cursor；若連單項都無法放入預算，回報 limit_exceeded，不回傳不會前進的空頁。has_more=false 時 cursor=null；有缺漏以 missing 明列，缺漏資料不能被當成完整內容。

第一個 context 與其 task／decision 點讀都須對應同一 snapshot。Storage 無法保留該 revision 時回報 snapshot_expired，client 丟棄舊頁並重取 context，不混合新舊頁面。不可用「先讀 revision，分別讀資料後未核對」冒稱一致快照。Find 的 cursor 也綁定 owner／store／project／query 及列舉基線；過期同樣重取，不保證跨 workflow 原子結案或任意時點的全站 snapshot。

Resume 是 context＋按需指定版本讀取的 client 用例，不自動 claim。必要 task 定義、decision 結果或指定文件未取得時，client 必須保留缺漏資訊，再決定是否可執行。

## 編碼、識別與原子性

以 Unicode scalar 組成字串，UTF-8 無 BOM，保留空白內容、換行與陣列順序。canonical JSON 的 object keys 依 UTF-16 code units 排序（包括看似數字的 key）。使用 JSON 字串 escaping，輸出不含額外空白。只接受安全整數，拒絕小數、指數、負零、孤立 surrogate、額外輸入與解碼後重複的 key。文件 hash 直接取原文 UTF-8，digest 為 `sha256:` 加小寫十六進位。

操作 scope key 為 canonical JSON 的 `[owner_id,store_id,project_id,operation_id]`。協作命令的 request digest 對 `{purpose,authority:{owner_id,actor},command}` 的 canonical JSON 計算 SHA-256。工作命令使用 `workflow-board-command-v2`，專案命令使用 `workflow-board-project-command-v2`。Actor 含可信 subject_id、kind、binding_id。每個專案共用操作空間，可從回條確認原目標及類別。

授權後先查原回條，再比較預期修訂。相同操作與 digest 重播原結果；變更 actor、目標或內容回 operation_payload_conflict。原子提交狀態、子項、文件原文、事件、修訂與成功回條。確定性拒絕保存原預期與實際修訂及拒絕原因，不推進工作。未確認時只查該 scope 的原回條或重送原請求；取得確定拒絕之後才用新修訂送新意圖。錯取回條類型為 operation_target_mismatch。

執行 [verify_vectors.py](verify_vectors.py) 可用 Python 標準程式庫核對參考編碼器與固定結果。[vectors.json](vectors.json) 提供 canonical JSON 的正反輸入、文件原文與跨專案請求的固定向量。完整回條、文件與操作保留在各自的工作範圍。

## 失敗結果

Domain/application 的 Fault 只包含 error code、category、details，不持有 HTTP status。MCP 的下表是工具執行錯誤（isError=true），不是 JSON-RPC parse／method error；後者由 JSON-RPC transport 處理。

| Category | HTTP | MCP |
| --- | --- | --- |
| invalid | 422 | isError；相同 code／details |
| unauthenticated | 401 | 依 transport 完成認證挑戰；用例拒絕保持相同語意 |
| forbidden | 403 | isError；不洩漏受保護資料 |
| not_found | 404 | isError；指定 ref／revision 不可讀 |
| conflict | 409 | isError；須依具體 code 協調 |
| limit_exceeded | 413 | isError；不可靜默截斷命令 |
| unsupported | 501 | isError；不得假裝成功或寫入另一種紀錄 |
| unavailable | 503 | isError；先查原 operation，結果可能未知 |

穩定 codes 至少包含 invalid_command、invalid_json、unsupported_profile、unsupported_schema、signin_required、forbidden、not_found、document_not_found、revision_not_found、revision_conflict、definition_conflict、assignment_expired、assignment_actor_mismatch、task_not_ready、decision_required、decision_actor_mismatch、invalid_dependency、dependency_cycle、terminal_workflow、incomplete_requirements、operation_payload_conflict、snapshot_expired、limit_exceeded、storage_unavailable。Schema 拒絕不取代 domain 拒絕；呼叫端須依回條核對是否已受理。對外未知技術錯誤不包含 SQL、token 或 stack trace。
