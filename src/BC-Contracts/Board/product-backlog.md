# 產品待辦契約

從 YARP 的 `/api/local/products/{productId}/backlog` 讀寫產品自己的 Scrum 待辦。產品、項目、Sprint、操作各自用 GUID 識別。產品登錄後即可讀取空待辦。服務從目前的本機身分取得操作者與寫入權限。前端不能在 payload 指定操作者。

## 讀取

`GET /api/local/products/{productId}/backlog` 回 200，產品不存在回 404。回應包含以下欄位。

| 欄位 | 語意 |
| --- | --- |
| `revision` | 此產品的待辦修訂。初始為 0，所有類型的成功寫入共用一個遞增序列。 |
| `items` | 項目陣列。以 `parentId` 分組後，陣列中的先後即同層順序。每項含 `id,kind,title,description,parentId,relatedStoryId,expectedBehavior,actualBehavior,sprintId,status,stateId,sourceVersion,updatedAt,history`。 |
| `sprintSettings` | `{durationWeeks,startWeekday}`，初始兩週、星期一（1）。 |
| `sprints` | `[{id,name,startDate,endDate}]`，首尾日皆含，依開始日排序。 |
| `flows` | 以 `Epic`、`Feature`、`User Story`、`Task`、`Bug` 為鍵。每類有一個 `{initial,states,transitions}`。狀態為 `{id,label,category}`，轉換為 `{from,to,mode}`。 |

項目的 `status` 為目前階段的 `open` 或 `closed` 分類。`sourceVersion` 是供工作關聯選取的字串，跟隨該卡最近一次變動；重新命名流程標籤保留既有卡的歷史。歷史包含建立時的初始階段及每次轉換的 `revision,at,actor,from,to,reason,resolution,originalId`，其中 `from`、`to` 保存當時的完整狀態。建立時 `from` 為 null。

## 寫入與回條

以 `PUT /api/local/products/{productId}/backlog/operations/{operationId}` 送出一個操作。JSON 的 `expectedRevision`、`type`、`data` 為必填。修訂為非負整數。每次新意圖使用新的操作 ID；恢復一次未確認的送出時，使用原 ID、原修訂及原資料。

| type | data 必填 | data 選填及行為 |
| --- | --- | --- |
| `create` | `itemId,kind,title` | `description,expectedBehavior,actualBehavior` 預設空字串；`parentId,relatedStoryId,sprintId` 預設 null。Epic、Bug 在根層。Feature、User Story、Task 依序指向同產品內的 Epic、Feature、User Story。Bug 必填預期及實際行為，可關聯一張同產品 Story。 |
| `edit` | `itemId,title,description,relatedStoryId,expectedBehavior,actualBehavior` | `sprintId` 省略則保留原排期，null 明確移出，指定 ID 則排入該期。父項與類型在建立時決定。對其他類型的卡將 Bug 專用欄位填為空字串／null。 |
| `move` | `itemId,beforeId` | 在同層將項目放到指定卡之前；`beforeId:null` 表示放在同層最後。 |
| `configureSprints` | `durationWeeks,startWeekday` | 節奏限定 1–4 週，星期一至星期日為 1–7，設定適用於之後建立的 Sprint。 |
| `createSprint` | `sprintId,name,startDate` | 日期格式 `YYYY-MM-DD`，符合起始星期。期間長度為 7 × 週數，含首尾日；同產品內不可重疊。Sprint 名稱最多 160 字。 |
| `configureFlow` | `kind,flow` | flow 與讀取形狀相同。2–32 個階段、最多 256 個轉換，名稱 1–100 字。階段 ID 以小寫英文字母起首，後續可含小寫字母、數字、底線、連字號，總長至多 64；保留名稱為 prototype 和 constructor。初始為 open，各階段都可從初始抵達且能走到 closed，每個 closed 可直接重開。使用中階段的 ID、分類須保留。 |
| `transition` | `itemId,toState` | `reason` 預設空字串，`resolution,originalId` 預設 null。普通轉換的模式為 `normal`。Bug 可有 `bug_resolution` 的 open → closed 轉換，執行時填原因及 `duplicate`（另需另一張同產品 Bug 的 originalId）或 `wont_fix`。 |

標題去除首尾空白，須有內容，輸入長度最多 300 字元。說明、預期、實際及處置原因各限 4000 字元。項目、Sprint 的外部引用均在選定產品內解析。建立、編輯或轉換只更動選定卡的版本；移動保留子孫與原有父項。

以下是在修訂 0 的空產品送出第一張 Bug 的 body：

```json
{
  "expectedRevision": 0,
  "type": "create",
  "data": {
    "itemId": "ff6e5db2-09ca-4c52-9f8d-9b8eb852553b",
    "kind": "Bug",
    "title": "週日可預約",
    "expectedBehavior": "週日停診",
    "actualBehavior": "週日仍可選取時段"
  }
}
```

成功回 200 及 `{productId, operationId, accepted:true, revision, status:200, error:null}`。回條與待辦寫入同一交易。讀取最新待辦可取得新增卡的詳細資料。重送相同操作會取得原回條，即使其他操作已推進修訂。兩筆新操作同時以同一修訂送出，只能有一筆成功。

授權後通過格式解析的領域拒絕也有回條，`accepted:false`、`revision` 為拒絕時的修訂，`status` 與 HTTP 錯誤類別一致，`error` 說明原因。400 表示輸入、父項或流程設定不合法；404 表示找不到所選項目、產品或 Sprint；409 表示修訂、順序、流程狀態、重複識別或時段衝突。同一操作 ID 改送其他意圖回 409，保留第一份回條。寫入權限不足回 403。格式錯誤或產品不存在的請求不會建立回條。

`GET /api/local/products/{productId}/backlog/operations/{operationId}` 查詢該產品的回條；查到時回 200 和已保存的結果，查無回 404 `operation_unknown`。
