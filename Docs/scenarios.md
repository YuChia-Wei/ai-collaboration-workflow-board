# 用七個情境驗收 Workflow Board

這份清單以虛構的「稻禾預約」為例，供規劃者、執行者與審閱者核對本機產品。先依[系統說明書](system.md)開啟測試用資料空間。各情境可獨立安排，版本數字只在自己的範圍內比較。

一般操作可以手動重現。競爭、故障、雙主機切換和憑證輪替請使用所列的隔離測試。`npm test` 由 `src` 執行，涵蓋對應的程式入口。[逐步時序圖](../.dev/design/board-journeys.md)與[離線圖解](../.dev/design/board-journeys.html)可用於定位哪一方應該處理失敗。

## 情境一

**改完產品名稱，另一個入口還找得到原來的工作嗎？**

身為規劃者，我想在名稱變動後繼續找到原先的需求，也要分辨別間診所的同名產品。

- **Given**　兩個產品都叫「稻禾預約」。甲有一張 Bug 和一份工作流。記下甲、乙的產品 ID 及甲目前的登錄修訂。
- **When**　在甲的「管理與資料」改名為「稻禾門診」，再從首頁搜尋並由 CLI 列出產品。另一個入口仍拿著甲的舊修訂嘗試改名。
- **Then**　甲沿用相同 ID，Bug、排期與工作流仍在。乙保留原名。持有舊修訂的一方看見衝突，重讀才會看到已生效的名稱。若只有一個產品的總覽讀取失敗，其他產品仍可使用。

[SYS-01](../.dev/specs/system.spec.md) · [產品切換](../src/Tests/Acceptance/ProductRegistry/registry.mjs) · [同時改名](../src/Tests/ProductPlanning/ProductPlanning.Tests/ProductRegistry/ProductRegistrySqliteTests.cs) · [部分讀取](../src/Tests/Acceptance/Board/core.mjs)

## 情境二

**修正週日停診，這次要排哪張卡？**

身為規劃者，我想把這期要修的 Bug 排入 Sprint，保留其他卡片原來的排程。

- **Given**　從需求看板建立 Story「看到可約時段」，在同一表單補上 Feature「挑選時段」與 Epic「線上預約」。另建根層 Bug「週日可預約」，記下預期和實際結果，連到這張 Story。
- **When**　在「設定 → Sprint 排程」預覽並建立兩期，從 Bug 選「調整排期」移入第二期，再試著建立期間重疊的 Sprint。
- **Then**　只有 Bug 排入第二期，仍在根層。Story、Feature、Epic 不會跟著換期。重疊的期間會被拒絕，原兩期及 Bug 的指派都保留。清除 Bug 的分派可回到未排期。

[SYS-02](../.dev/specs/system.spec.md) · [待辦操作](../src/Tests/Acceptance/ProductBacklog/browser.mjs) · [多期排程](../src/Tests/Acceptance/ProductBacklog/calendar-browser.mjs) · [Sprint 邊界](../src/Tests/ProductPlanning/ProductPlanning.Tests/ProductBacklog/BacklogSprintBoundaryTests.cs)

## 情境三

**核對排班與公告，送出後沒有拿到回條怎麼辦？**

身為規劃者，我想知道當時選了哪一版公告，避免一份工作被重複建立。

- **Given**　產品有「週日排班」和一份外部公告 v1。選取兩張卡後，公告先更新為 v2。
- **When**　以舊選取建立工作流。收到拒絕後重讀，以 v2 另送一次。若第二次回覆不明，留在原頁面按「重送相同請求」。整合程式另外保留原請求、把觀察更新至 v3，重啟服務再用 CLI 核對。
- **Then**　第一次未留下任何工作。第二次只有一份工作，連結的仍是第 1 版原生卡和 v2。查回與重送得到同一回條。解除這兩筆舊連結後，歷史仍可查閱，其他產品、人工盤點和交付資料都不變。

[SYS-03、SYS-08](../.dev/specs/system.spec.md) · [瀏覽器回覆中斷](../src/Tests/Acceptance/WorkflowCollaboration/planning-browser.mjs) · [重啟與跨入口重送 SI-01 至 SI-03](../.dev/specs/tests/service-integration.test-spec.md)

## 情境四

**換人接手後，誰回報進度，誰提交成果？**

身為審閱者，我想分辨上一位執行者留下的證據和接手者的新成果，也要知道畫面是否仍是同一版工作。

- **Given**　草稿先有任務「對照公告」。補上工作計畫、啟動工作流。A 認領後先報「等待公告」，再報「已找到公告」並附 E1。
- **When**　A 釋出並交接。B 接手，沒有另報進度就逐項提交成果。審閱者另測在讀取關聯需求時，別人剛解除關聯的情況。
- **Then**　可讀到 A 最後一次進度、時間與 E1。完成成果和判定屬於 B。承接中的 B 不能用 A 的舊承接代報。審閱時若版本改變，重新取得一致內容。再次競爭時停下並提示重讀，避免新舊資料混在一起。

[SYS-04](../.dev/specs/system.spec.md) · [MCP 交接及唯讀重啟](../src/Tests/Acceptance/Board/mcp-http.mjs) · [審閱時解除關聯](../src/Tests/Acceptance/WorkflowCollaboration/planning-browser.mjs) · [任務卡](../src/Tests/Acceptance/WorkflowCollaboration/task-moves-browser.mjs)

## 情境五

**Story 完成了，院方現在用哪個版本？**

身為交付負責人，我想讓院方分清楚已收到的成果、技術人員嘗試部署的版本，以及環境讀回的版本。

- **Given**　查詢時段的 Story 已完成，匯出功能待驗收。建立 QA 與正式環境並設定交付規則。
- **When**　建立交付草案，納入查詢功能、註明匯出延期，確認交付 V3。記錄 QA 部署成功與讀回 V3，正式環境仍讀到 V2。
- **Then**　交付清單保留對象、產物、證據與延期原因。只有 QA 能確認 V3 生效。若有成功嘗試但缺少讀回，仍待核對。符合完整交付條件的未關單提醒可帶回原需求，查看提醒不會改變需求狀態。

[SYS-05](../.dev/specs/system.spec.md) · [環境與交付](../src/Tests/Acceptance/Delivery/browser.mjs) · [提醒條件](../src/Tests/Delivery/Web/closure-reminders.test.mjs) · [部署證據](../src/Tests/Delivery/Delivery.Tests/DeliveryEvidenceTests.cs)

## 情境六

**舊主機停止後，新主機能獨立接手紀錄嗎？**

身為紀錄管理者，我想讓接手者保有完整文件、事件與證據，同時使用新主機的授權。

- **Given**　先依[紀錄說明](../src/WorkRecords/README.md)準備來源的匯出權，以及空白目的產品同名 namespace 的新綁定。來源有文件、附件與操作歷史。
- **When**　在「工作紀錄 → 本機可攜紀錄」匯出，於目的地載入套件並預檢。確認目前目標與內容後還原，先比較兩端的內容。隔離測試再停止來源，改用新身分續寫。
- **Then**　文件原文、附件、事件順序與原回條一致。舊憑證不能用來續寫，新身分從原修訂接續。篡改內容、缺少新綁定或目標已有資料時，不可覆寫或留下部分結果。

轉交範圍只有匯出時的一個 namespace。日常驗收不需刪除來源。雙主機測試使用一次性資料排除對原庫的依賴。

[SYS-06](../.dev/specs/system.spec.md) · [雙主機與 CLI／MCP](../src/Tests/Acceptance/WorkRecords/gateway.mjs) · [封裝及反例](../.dev/specs/tests/local-records/portability.test-spec.md)

## 情境七

**看得到外部卡，日後也能取回當時的文件嗎？**

身為追查歷史的審閱者，我想知道哪一筆只是看過的狀態，哪一筆已保存可驗證的原檔。

- **Given**　兩個儲存庫各有第 12 號需求。載入部分觀察，再準備一份含任務與原始文件的來源清單。
- **When**　在「來源觀察」分別選取兩張同號卡。從「來源副本」提供清單與檔案，核對後發布。再發布更新，回到先前版本下載原檔。若有配置固定資料集，可另從「固定來源目錄」讀取歷史文件。
- **Then**　兩張卡依儲存庫與來源識別區分。部分觀察缺卡仍屬未知。副本舊版可依原始位元組核對，缺檔或核對失敗不得取代已發布內容。來源的完成狀態不會使本機任務完成。

[SYS-07](../.dev/specs/system.spec.md) · [來源觀察](../src/Tests/ExternalSources/SourceObservation.Tests/ObservationTests.cs) · [副本發布](../src/Tests/Acceptance/SourceArchive/browser.mjs) · [固定目錄](../src/Tests/ExternalSources/SourceArchive.Tests/FixedCatalogTests.cs)

## 記錄驗收結果

每次記下程式版本、情境編號、操作入口、產品與工作識別、操作前後修訂、看到的回條或拒絕原因，以及尚未核對的步驟。請使用合成資料並遮去憑證與私有內容。[本機驗收對照](../.dev/specs/tests/internal-mvp.md)標出自動測試實際檢查的部分。個別故事可以由多組案例共同驗證，腳本通過仍需由使用者評估操作是否符合工作方式。
