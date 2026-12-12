# 產品待辦契約

從 YARP 的 `/api/local/products/{productId}/backlog` 讀寫產品自己的 Scrum 待辦和 Sprint 行事曆。產品、項目、Sprint、操作各自用 GUID 識別。產品登錄後即可讀取空待辦與空行事曆。服務從目前的本機身分取得操作者與寫入權限。前端不能在 payload 指定操作者。

## 讀取

`GET /api/local/products/{productId}/backlog` 回 200，產品不存在回 404。回應包含以下欄位。

| 欄位 | 語意 |
| --- | --- |
| `revision` | 此產品的待辦修訂。新產品為 0，項目、排期指派、排序、流程設定及轉換成功時遞增。 |
| `calendarRevision` | 此產品的行事曆修訂。新產品為 0，建立、調整 Sprint 或設定預設週期成功時遞增。一次操作處理多期仍只增加 1。 |
| `items` | 項目陣列。以 `parentId` 分組後，陣列中的先後即同層順序。每項含 `id,kind,title,description,parentId,relatedStoryId,expectedBehavior,actualBehavior,sprintId,status,stateId,sourceVersion,updatedAt,history`。 |
| `sprintSettings` | 產品預設週期 `{durationWeeks,startWeekday}`，初始兩週、星期一（1）。每期實際期間以該期起訖日為準。 |
| `sprints` | `[{id,name,startDate,endDate}]`，首尾日皆含，依開始日排序。 |
| `flows` | 以 `Epic`、`Feature`、`User Story`、`Task`、`Bug` 為鍵。每類有一個 `{initial,states,transitions}`。狀態為 `{id,label,category}`，轉換為 `{from,to,mode}`。 |

項目的 `status` 為目前階段的 `open` 或 `closed` 分類。`sourceVersion` 是供工作關聯選取的字串，跟隨該卡最近一次變動；重新命名流程標籤保留既有卡的歷史。歷史包含建立時的初始階段及每次轉換的 `revision,at,actor,from,to,reason,resolution,originalId`，其中 `from`、`to` 保存當時的完整狀態。建立時 `from` 為 null。

## 寫入與回條

以 `PUT /api/local/products/{productId}/backlog/operations/{operationId}` 送出一個操作。JSON 的 `expectedRevision`、`type`、`data` 為必填。修訂為非負整數。待辦與行事曆共用產品內的操作 ID。每次新意圖使用新的 ID，恢復一次未確認的送出時，使用原 ID、原修訂及原資料。

| 操作類型 | 送出時的 `expectedRevision` 取自 | 成功或拒絕回條的 `revision` 表示 |
| --- | --- | --- |
| `createSprint`、`rescheduleSprint`、`configureSprints` | `calendarRevision` | 行事曆修訂 |
| `create`、`createStoryWithParents`、`edit`、`move`、`configureFlow`、`transition` | `revision` | 待辦修訂，包括指定或清除卡片的 `sprintId` |

例如讀到 `revision:8`、`calendarRevision:2`，以 8 編輯卡片說明可得到修訂 9 的回條。此時仍可以 2 建立一期，得到修訂 3 的回條。再次讀取會同時看到 `revision:9`、`calendarRevision:3` 和兩項變更。

| type | data 必填 | data 選填及行為 |
| --- | --- | --- |
| `createStoryWithParents` | `itemId,title,featureId,featureTitle,epicId` | 一次建立 Feature 與其下的 User Story。提供 `epicTitle` 表示一併建立該 Epic，否則 `epicId` 須指向既有 Epic。`description,sprintId` 僅適用於 Story。已有 Feature 時使用 `create` 指定父項。任一項失敗，全數不建立。 |
| `create` | `itemId,kind,title` | `description,expectedBehavior,actualBehavior` 預設空字串；`parentId,relatedStoryId,sprintId` 預設 null。Epic、Bug 在根層。Feature、User Story、Task 依序指向同產品內的 Epic、Feature、User Story。Bug 必填預期及實際行為，可關聯一張同產品 Story。 |
| `edit` | `itemId,title,description,relatedStoryId,expectedBehavior,actualBehavior` | `sprintId` 省略則保留原排期，null 明確移出，指定 ID 則排入該期。父項與類型在建立時決定。對其他類型的卡將 Bug 專用欄位填為空字串／null。 |
| `move` | `itemId,beforeId` | 在同層將項目放到指定卡之前；`beforeId:null` 表示放在同層最後。 |
| `configureSprints` | `durationWeeks,startWeekday` | 單獨變更產品預設週期。週數限定 1–4，星期一至星期日為 1–7。 |
| `createSprint` | `sprintId,name,startDate` | 可一併指定 `durationWeeks,startWeekday`，兩者均未指定時採用產品預設。指定週期時可加 `saveAsDefault:true` 同步更新預設，省略或為 false 時只用於這次建立的期間。可附 `following` 陣列接續建立 0–51 期。 |
| `rescheduleSprint` | `sprintId,startDate,durationWeeks,startWeekday,includeFollowing` | `includeFollowing:false` 只調整本期，保留其他期間及預設。選 true 時從指定期起按原順序重排所有後續期間，並同步更新產品預設。兩者皆保留每期的識別、名稱和待辦指派。 |
| `configureFlow` | `kind,flow` | flow 與讀取形狀相同。2–32 個階段、最多 256 個轉換，名稱 1–100 字。階段 ID 以小寫英文字母起首，後續可含小寫字母、數字、底線、連字號，總長至多 64；保留名稱為 prototype 和 constructor。初始為 open，各階段都可從初始抵達且能走到 closed，每個 closed 可直接重開。使用中階段的 ID、分類須保留。 |
| `transition` | `itemId,toState` | `reason` 預設空字串，`resolution,originalId` 預設 null。普通轉換的模式為 `normal`。Bug 可有 `bug_resolution` 的 open → closed 轉換，執行時填原因及 `duplicate`（另需另一張同產品 Bug 的 originalId）或 `wont_fix`。 |

標題去除首尾空白，須有內容，輸入長度最多 300 字元。說明、預期、實際及處置原因各限 4000 字元。項目、Sprint 的外部引用均在選定產品內解析。建立時為每張新卡產生版本。編輯或轉換只更動選定卡的版本，移動保留子孫與原有父項。

下例在行事曆修訂 0 建立從星期二開始的兩週 Sprint。只需送出一次，保存的期間為 2026-12-15 至 2026-12-28，產品預設與待辦修訂不變。

```json
{
  "expectedRevision": 0,
  "type": "createSprint",
  "data": {
    "sprintId": "d278cea3-ebf2-4f96-bf17-927ec35fbf79",
    "name": "十二月下旬",
    "startDate": "2026-12-15",
    "durationWeeks": 2,
    "startWeekday": 2,
    "saveAsDefault": false
  }
}
```

**連續建立**　如要接續兩期，可在上例的 `data` 加入以下欄位。後續每期只提供新的產品內識別與非空名稱，名稱最多 160 字。系統按陣列順序從前一期結束隔天開始，以相同週期算出期間。此例共建立三期，第二期為 2026-12-29 至 2027-01-11，第三期為 2027-01-12 至 2027-01-25。

```json
{
  "following": [
    { "sprintId": "3b7ea407-2794-4665-b6ea-a7a8fe5772e1", "name": "跨年" },
    { "sprintId": "f81686a8-0608-4cb2-b7aa-59755547a511", "name": "一月中旬" }
  ]
}
```

**調整週期**　沿用這三期，以下操作將第二期改為 2026-12-30 至 2027-01-05，第三期接續為 2027-01-06 至 2027-01-12。第一期不變，往後預設為一週、星期三開始。若改送 `includeFollowing:false`，則第三期保留 2027-01-12 至 2027-01-25，產品預設也維持原值。

```json
{
  "expectedRevision": 1,
  "type": "rescheduleSprint",
  "data": {
    "sprintId": "3b7ea407-2794-4665-b6ea-a7a8fe5772e1",
    "startDate": "2026-12-30",
    "durationWeeks": 1,
    "startWeekday": 3,
    "includeFollowing": true
  }
}
```

**日期與拒絕條件**　日期格式為 `YYYY-MM-DD`，開始日須符合起始星期。期間長度為 7 × 週數，含首尾日。週數和星期的範圍與產品預設相同。只提供其中一項、建立時未指定週期卻要求更新預設、超過 52 期、日期溢位或任一筆輸入無效，回 400。調整時找不到本產品的指定期回 404。起日不能越過前一期，只調整本期時也不能越過下一期。越界、日期重疊、重複識別或行事曆修訂過期回 409。

整批建立或調整連同預設更新共用一次行事曆修訂與一份回條。拒絕時所有期間、預設和修訂均維持原值。重送時須保留各期的識別、內容、順序及原操作範圍。

以下是在另一個修訂 0 的空產品送出第一張 Bug 的 body：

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

成功回 200 及 `{productId, operationId, accepted:true, revision, status:200, error:null}`。回條與對應的待辦或行事曆變更在同一交易寫入。重送相同操作會取得原回條，即使其他操作已推進修訂。同一產品內兩筆新操作競爭同一聚合的相同修訂時，至多一筆成功。待辦與行事曆分別核對修訂，兩者數值相同也能各自成功。

授權後通過格式解析的領域拒絕也有回條，`accepted:false`、`revision` 為拒絕時的修訂，`status` 與 HTTP 錯誤類別一致，`error` 說明原因。400 表示輸入、父項或流程設定不合法；404 表示找不到所選項目、產品或 Sprint；409 表示修訂、順序、流程狀態、重複識別或時段衝突。同一操作 ID 改送其他意圖回 409，保留第一份回條。寫入權限不足回 403。格式錯誤或產品不存在的請求不會建立回條。

`GET /api/local/products/{productId}/backlog/operations/{operationId}` 查詢該產品的回條；查到時回 200 和已保存的結果，查無回 404 `operation_unknown`。
