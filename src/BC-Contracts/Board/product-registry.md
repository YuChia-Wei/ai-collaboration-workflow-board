# 產品登錄

本機 Board 以一個資料庫作為一位使用者的一份產品目錄。可信身分與資料範圍由部署決定；服務在 Gateway 後檢查讀取、規劃權限。同一份目錄可以有重名產品。產品 ID 是 GUID，登錄修訂獨立於產品待辦修訂。建立產品須在沒有待辦、Sprint 或外部資料時也能完成。

## 操作

以下路徑接在 `/api/local/products` 後方。GUID 的 JSON 表示為字串。產品包含 `id`、`name` 與 `revision`。名稱會去除首尾空白，須有 1 至 160 個 Unicode 碼點。`GET /api/local/access` 的 `canPlan` 決定畫面是否提供建立及改名，伺服器獨立檢查寫入能力。

| 方法與路徑 | 輸入 | 結果 |
| --- | --- | --- |
| GET `/` | 選填 `limit`（1–100，預設 50）、`cursor` | `{items,nextCursor}`。依 ID 升序列出明確建立的產品，新目錄為空。有下一頁時回傳不透明 cursor，最後一頁為 null。下一次讀取帶相同 limit 與 cursor；無效游標或不同頁大小為 400。列舉期間可讀到更新後的名稱 |
| GET `/{id}` | 穩定產品 ID | 回傳該產品。不在該目錄回 404 |
| PUT `/{id}` | `{operationId,expectedRevision:0,name}` | 建立產品並回傳操作回條，初始登錄修訂為 1。新操作嘗試重建相同 ID 回 409 |
| PUT `/{id}/name` | `{operationId,expectedRevision,name}` | 依目前修訂改名。成功後登錄修訂加一，既有待辦、Sprint 與產品書籤仍指向原 ID。修訂過期回 409，未登錄的產品回 404 |
| GET `/{id}/operations/{operationId}` | 同一產品與同一操作的 GUID | 200 回傳已保存的接受或拒絕回條。查無回條為 404，`error` 為 `operation_unknown` |

## 回條與重送

```json
{
  "productId": "3628d89d-0a91-4b61-b339-7b93bf1b479f",
  "operationId": "f6a56195-c9e2-4c11-9186-9613ba8c1a86",
  "accepted": true,
  "revision": 1,
  "product": { "id": "3628d89d-0a91-4b61-b339-7b93bf1b479f", "name": "門診預約", "revision": 1 },
  "error": null
}
```

確認接受時狀態碼為 200。確定的業務拒絕會保存同樣形狀的回條，`accepted` 為 false、`product` 為 null、`revision` 為判定當時的登錄修訂（尚無產品為 0）。可讀的拒絕代碼為 `product_already_exists`、`product_not_found` 與 `revision_conflict`。無效欄位為 400，唯讀身分嘗試寫入為 403。

產品狀態與操作回條在同一交易中提交。同一產品下的操作識別綁定命令類型、目標、名稱與預期修訂。相同操作與內容重送時，即使產品已經再次改名，也會取得第一次的決定與當時的修訂。同一操作改用其他內容回 409，`error` 為 `operation_payload_conflict`。不同產品內的操作各自查詢。

若回應中斷，保留原產品與原請求。先查回條，查無時再送出完全相同的請求。確定修訂衝突後應重新讀取產品，從新修訂另發操作。瀏覽器的產品目錄可分頁、建立產品、改名及恢復當頁未確認的寫入；產品書籤可直接開啟未列在當頁的產品。
