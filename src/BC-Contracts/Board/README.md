# Board HTTP 契約

AI Agent 可從相同的 YARP 入口使用 [MCP Streamable HTTP、stdio 與 CLI](mcp.md)。服務端共用各領域的權限、修訂與回條。

Board 提供一組給獨立前端使用的 JSON API。瀏覽器在 YARP 的同一個 origin 呼叫 `/api/local/`。一個部署對應一個私人資料空間，操作對象用 GUID 識別。產品名稱、待辦標題可重複。產品登錄、產品待辦與 Sprint 行事曆各自驗證修訂。

| 需要 | 入口 |
| --- | --- |
| 取得畫面可用操作與身分 | `GET /api/local/access` 回傳 canPlan、actor、owner 及 actorRef（subject_id、kind、binding_id）。服務端決定目前綁定，唯讀模式的 canPlan 為 false。 |
| 找到產品、建立空產品、改名、查回條 | [ProductRegistry](product-registry.md) |
| 查看階層、報 Bug、排序、安排 Sprint、配置流程、轉換狀態、查回條 | [ProductBacklog 與 SprintCalendar](product-backlog.md) |

API 確認 Gateway 憑證後，由服務決定操作者及規劃權限。唯讀使用者可查詢資料；送出寫入會收到 403。提交命令時帶上讀取時的修訂與一個操作 ID。兩個使用者意圖使用各自的操作 ID；送出後若未取得可信結果，依原產品及操作 ID 查回條，再按原請求重送。各領域的拒絕、修訂和回條格式見上表。
