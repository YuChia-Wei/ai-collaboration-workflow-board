# 產品登錄與待辦規劃

本機單人透過 YARP 操作同一個 Board。Web API 依產品 ID 分派資料，ProductRegistry 管理名稱及登錄修訂，ProductBacklog 管理該產品的規劃狀態。[API 路徑、欄位及錯誤](../../src/BC-Contracts/Board/README.md)

| 使用者操作 | 驗收 |
| --- | --- |
| 建立、列出、選取產品 | 新產品取得穩定識別、名稱及登錄修訂。清單支援有界分頁；指定 ID 能讀回同一產品。可直接開啟空產品，待辦初始修訂為 0。 |
| 重新命名產品 | 帶上登錄修訂，成功後保留產品 ID 與所有規劃資料。同一修訂下只接受一個新變更。 |
| 建立、編輯與排列卡片 | 原生四層依照父項類型，Bug 另在根層記錄預期與實際行為。同層重排保留其餘卡片的相對順序。無效父項或跨產品引用被拒絕。 |
| 排期 | 設定節奏並建立具名 Sprint；配卡、改排及取消分派均須是選定產品的項目及期間。歷次設定變更保留各已建立期間的日期。 |
| 設定流程與轉換工作階段 | 每類型有起始階段、允許邊及 open／closed 分類。轉換讀取目前階段與規則，記錄當時標籤、時間、操作者及處置依據。 |
| 衝突、回條與重新開啟 | 登錄及待辦分別使用對應的預期修訂。相同操作及內容回放既有結果，同一操作 ID 改內容拒絕。回覆未知時先查原產品及原領域的操作結果。從另一個工作階段讀取得到已提交的狀態。 |

[待辦與 Sprint](portfolio/backlog/native-backlog.spec.md) · [工作階段與交付的界線](portfolio/backlog/lifecycle-and-delivery.spec.md) · [專案與工作範圍](collaboration/queries/project-registry-and-scope.spec.md)
