# 從 AI Agent 操作本機 Workflow Board

依[本機指南](../../README.md)安裝、建置並啟動 Board。支援 **MCP Streamable HTTP** 的 Agent 直接使用 `http://127.0.0.1:5180/mcp`。預設免登入，不需要安裝特定平台的外掛。此網址適用於能連到同一台電腦 loopback 的程式。遠端代管的 Agent 無法用它連回你的電腦。

## 先讀取，再選定產品

1. 由 MCP client 送出 `initialize` 與 `notifications/initialized`，接著呼叫 `tools/list`。直連 HTTP 會逐次解析請求身分，沒有跨請求保存的產品選擇。驗收包含 `2025-11-25` 的請求與 SDK 自動協商。
2. 用 `tools/call` 呼叫 `board_project_list`。下方是工具的 `arguments`，與[協作範例 P03](../Collaboration/examples.json)相同。
3. 從清單選擇目標產品的 GUID。若是空清單，可從網頁建立私人產品，或參照範例 P01 使用 `board_project_create`。產品同名時必須以 GUID 區分。
4. 將第二段範例的 GUID 換成已登錄的值，呼叫 `board_backlog_read`，就能取得待辦、期間、狀態流程及兩種修訂。

```json
{
  "service_contract_version": "workflow-board/collaboration/2",
  "schema_version": "2.0",
  "query": "project.list",
  "payload": {"store_id":"local","namespace":"personal","limit":100,"cursor":null}
}
```

```json
{"project_id":"41652f67-7505-4979-a2d8-a394aeccd606"}
```

## 取得需要的工具

預設 Planner 可探索 69 個工具，部署為 ReadOnly 時可探索 26 個唯讀工具。可在 URL 指定一個群組，例如 `/mcp?group=backlog`。指定群組同時限制清單與呼叫，未知群組回傳空清單。群組方便縮小工具選單，使用者可以更換 URL，服務仍要逐次核對能力。

| group | Planner 數量 | 用途與輸入 |
| --- | ---: | --- |
| `collaboration` | 32 | 產品、工作流、任務、文件、決策與交接。`board_` 加上把句點改為底線的操作名稱，使用完整[協作訊息](../Collaboration/README.md)。 |
| `source` | 11 | `source_replica_` 系列使用完整[副本訊息](../SourceReplica/README.md)，可上傳、啟用及查詢固定版本。 |
| `backlog` | 11 | `board_backlog_` 系列支援 `read`、`operation_get`、`create`、`create_story_with_parents`、`edit`、`move`、`configure_flow`、`transition`。`board_sprint_` 提供 `configure`、`create`、`reschedule`。 |
| `planning` | 4 | `board_planning_read`、`board_workflow_create_with_pbis`、`board_workflow_link`、`board_workflow_unlink`。 |
| `delivery` | 11 | `board_delivery_` 系列提供 `read`、`milestones`、`item`、`operation_get`、`environment`、`policy`、`applicability`、`draft`、`record`、`attempt`、`observe`。記錄嘗試與獨立觀察，不會執行部署。 |
| `product` | 26 | 合併 backlog、planning、delivery 三組，適合已選好產品的客戶端。 |

### 寫入、查回條與重送

原生產品工具的 `project_id` 在最外層。寫入需要 `plan`，必須保留 `operation_id`、`expected_revision` 及原始內容。下例在行事曆修訂為 0 時建立 Sprint。日期要符合該產品的起始星期。每個新操作請產生新的識別，請勿直接沿用範例的 GUID。

```json
{
  "project_id":"41652f67-7505-4979-a2d8-a394aeccd606",
  "operation_id":"2ec17b5c-659d-468f-9bec-223ab050f849",
  "expected_revision":0,
  "data":{"sprintId":"b46f54d1-29f5-4827-a7db-061d51ba8764","name":"Sprint 1","startDate":"2026-12-14"}
}
```

| 寫入 | 送出前核對 | 結果不明時查詢 |
| --- | --- | --- |
| 待辦與 Sprint | `board_backlog_read` 回傳的 `revision` 用於待辦，`calendarRevision` 用於 Sprint。`data` 使用 [camelCase 欄位](product-backlog.md)。編輯待辦省略 `sprintId` 會保留原指派，傳 `null` 才會清除。 | `board_backlog_operation_get` 帶 `project_id`、`operation_id`，兩者都是 GUID。 |
| 工作流與 PBI | `board_planning_read` 查工作流修訂、已連快照與觀察卡。新工作流從 0 開始，另填 `title`、`goal`。帶 `workflow_id`、`pbis` 及穩定的協作操作識別。 | `board_operation_get` 使用協作範例 Q06 的 `workflow_ref` 和 `operation_id`。 |
| 交付與環境 | `board_delivery_read` 的 `revision`，以 `payload` 及 snake_case 欄位提交。部署嘗試成功仍需 `observe` 才能確認環境版本。 | `board_delivery_operation_get` 帶 `project_id`、`operation_id`，兩者都是 GUID。 |

連結原生卡時，從待辦讀取卡片的 `id` 與 `sourceVersion`，在 `pbis` 中放入 `{"source":"native","item_id":"…","source_version":"…"}`。外部觀察卡使用 `{"repository_id":"…","issue_id":"…","source_version":"…"}`。解除關聯使用原先連結時保存的版本。若出現 `pbi_version_conflict`，重新確認選取內容再以新操作識別送出。

讀取工具結果時先看 `isError` 與 `structuredContent`。若收到拒絕回條，保留其中的錯誤與修訂。若回覆中斷、CLI 退出碼為 5 或回條與目標不符，先查原操作。需要重送時，使用同一身分、目標、操作識別、修訂與原始內容。避免另建一次寫入。[端對端案例](../../Tests/Acceptance/Board/mcp-http.mjs)涵蓋三組工具、拒絕、重送及跨入口讀回。

## stdio 與 CLI

在 `src/` 使用 `node Clients/WorkflowBoard.Mcp/main.mjs` 作為 stdio server。`BOARD_ENDPOINT` 設為 `http://127.0.0.1:5180`，只填 origin。未設 `BOARD_PROJECT_ID` 時僅提供 `board_project_list`。設為已登錄的產品 GUID 並重啟 client，即可探索該產品可用工具。呼叫時仍須帶正確目標。stdio 支援 `2025-11-25` 與 `2025-06-18`。

CLI 的 `tools` 與 `tool` 使用 product 群組。將前面的待辦查詢 JSON 存成 `input.json`，檔內 `project_id` 要與 `--project` 完全相同。

```powershell
node Clients/WorkflowBoard.Cli/main.mjs projects --json
$product = Read-Host "產品 GUID"
node Clients/WorkflowBoard.Cli/main.mjs tools --project $product --json
node Clients/WorkflowBoard.Cli/main.mjs tool --project $product --name board_backlog_read --file input.json --json
```

[本機可攜工作紀錄](../../WorkRecords/README.md)有獨立的 .NET stdio server、三個工具和 `WORKFLOW_TOKEN`。它的 namespace 與審閱權限獨立，不計入上述 69 個工具。

## 匿名與選配的 Agent 身分

- 未帶 `Authorization` 時以 `local-owner` 操作。所有可連線的本機程式都能使用這個預設身分。只在可信任的單機環境使用，請勿將匿名入口公開到網路。
- 需要區分代理時，依[本機操作者綁定](../Collaboration/README.md)為每位 Agent 分配不同的隨機 token、`SubjectId` 和 `BindingId`，以索引 0、1 分別設定雜湊，`Kind` 用 `agent`。給兩者 `read` 與 `execute` 即可試驗交接。設定後重啟服務。HTTP client 傳 `Authorization: Bearer <token>`，Node CLI 與 stdio client 各自透過 `WORKFLOW_BOARD_TOKEN` 取得自己的 token。
- A 認領後，B 不能代替 A 回報。A 回報、釋出後，B 可看到 A 的進度並重新認領。錯誤的 bearer 會被拒絕。省略 bearer 仍可使用匿名身分，因此這種設定只適合驗證操作歸屬。`Board__Access=ReadOnly` 重啟後，兩種身分都只能讀取。
- 快速驗證可從已建置的 `src/` 執行 `node Tests/Acceptance/Board/mcp-http.mjs`。測試自行建立隔離資料庫和短期測試用憑證，結束後關閉測試服務，不需要修改平常使用的身分設定。

## 舊版相容範圍

舊版 Sites 的 `v2_` 與 `source_v1_` 工具在這裡分別以 `board_` 與 `source_` 命名。請重新探索 schema，使用 `local`、`personal` 和此部署的產品 GUID。`task.read` 的回應含 `progress`，尚未回報時可為 `null`。舊 V1 操作及舊站資料沒有自動轉換。外部 OAuth 與線上 Codex Plugin 驗收另行處理。
