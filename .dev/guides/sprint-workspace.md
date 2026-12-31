# 桌面工作區與 Sprint 看板檢查清單

完整桌面版從左側切換「AI 工作區」及「Sprint 看板」，各自保留分頁、篩選與已開啟的項目。Rust 窄視窗在頂端切換。看板的「資料來源」可切換 Azure DevOps 與本機產品，.NET 另提供唯讀 GitHub。單獨開看板時，Rust 使用 `board-desktop.exe --sprints`，.NET 使用 `WorkflowBoard.Sprints.exe`。獨立入口省去本機工作區與 SQLite。兩版各有自己的設定和模擬資料。完整步驟見 [Rust 隨包指南](../../src/Clients/WorkflowBoard.SprintCli.Rust/README.md)及 [.NET 隨包指南](../../src/Clients/WorkflowBoard.SprintCli/README.md)。

## 已實作，可在模擬環境重驗

每個版本各自選一個全新的本機設定目錄，可用 `--profile` 指定。查看完整工作區則使用該版的獨立資料目錄。測試 Azure DevOps 前確認左側顯示「離線模擬」。測試本機產品時用新建的範例資料。

| 情境 | 操作和預期結果 |
| --- | --- |
| 兩個面板對照 | 本機選取產品及工作流，切換至「Sprint 看板」選 Azure DevOps，依 Area 與指派人找一張單並開啟。切回工作區，再回 Sprint，應保留原本的畫面、條件及選取。 |
| 本機資料 | 建立範例產品，在「Sprint 看板」的「資料來源」選「本機產品」，切換「尚未排期」及「Sprint 01」。拖曳「設計無空位的提示」至進行中的階段，確認後重讀產品。切回 Azure，原有篩選和單據保持不變。 |
| 父子卡片 | 從有子項的 #101 標題旁空白處拖曳，確認游標旁的預覽是 #101。按 Esc 取消。在子項的清單圖示、編號或空白處拖動，確認預覽是 #202。 |
| 取消與按鈕 | 將 #202 拖到另一個狀態欄，按 Esc 或滑鼠上一頁再放開，重讀仍為 Active。右鍵拖動不開始移動。按 #102「快速開 Task」靠近邊緣處會進入開單畫面，不會移動父卡。先核對範本與預覽再決定是否送出。 |
| 本機新增 Task | 在本機 User Story 下新增 Task，先帶入同一個 Sprint。改選其他迭代後才儲存，核對父項及實際排程。 |
| AI 工作面板 | 有多份工作時以名稱或識別碼搜尋，切換清單與狀態欄。篩選隱藏原本選取的工作流後，畫面不應再提供它的儲存或執行動作。 |
| 說明與討論 | #101 顯示說明、驗收條件及留言。#102 顯示 Bug 重現步驟。#202 可以回到 #101。#90 可前往 #91，兩者不提供快速開 Task。 |
| 循原路返回 | 從 #101 開啟 Task 預覽，按滑鼠上一頁返回編輯，再按一次回原單。修改草稿後返回須先確認。也驗證 Alt+←、子項、跨迭代總覽和原清單。 |
| 狀態 | 在「狀態看板」將 #102 由 New 拖至 Active，重新讀取仍為 Active。用「移動…」選單改回 New。 |
| 同欄相對位置 | 在 #102 建立兩張同狀態的 BE Task，將第二張拖至第一張上半部，再從「移動…」調回。不同層或不同迭代不能互相排序。 |
| 父項 | 在「依父項」將 #202 從 #101 拖到 #102。確認它的迭代與 Area 保持不變，原有非階層連結不受影響。 |
| 迭代 | 拖到「移至 Sprint」後選擇目標，取消時不變。確認後只移動這張單。用單號查閱並確認原來的子項仍在原期。 |
| 失敗復原 | 模擬 403、400、缺排序欄位、修訂不符、驗證失敗與結果不明。不可在未確認或驗證失敗後提交，也不可在結果不明時自動重送。 |
| 唯讀與手動替代 | 唯讀連線只允許查閱、測試與預覽。所有移動都有按鈕及下拉選單路徑，不依賴拖曳手勢。 |

## 公司環境驗證進度

使用者已在公司環境確認可以存取 Azure DevOps Server。這項回報涵蓋基本連線，尚未確認兩個桌面版本在各種流程下的寫入結果。請用測試專案逐項核對，模擬傳輸只核對請求、回應和拒絕路徑。

- [ ] 先用唯讀 PAT 核對 Server 版本、集合虛擬路徑、HTTPS 信任鏈、Proxy、專案清單、測試連線和預設迭代。Team 用於選擇迭代來源，Area 是工作項目欄位，兩者分開。
- [ ] 核對至少一張有圖、有格式及多頁留言的單。確認說明與留言安全顯示、略過已刪除留言、無法讀取討論時仍能看說明。記錄版本與 HTTP 狀態碼即可，不貼 PAT、真實內容或整包回覆。
- [ ] 在指定測試專案以最小寫入權限逐次確認四類移動，用 Azure 網頁重讀。核對流程狀態、必要欄位、父子關聯、迭代、同層前後順序及多個 Area 的資料。排序端點沒有欄位更新的修訂測試，避免兩個人或兩個版本同時排序。
- [ ] 在測試 Story 與 Bug 各開一次最小範本，核對 Owner、Area、Iteration、Tag 與判重。請先核對來源再處理任何寫入結果不明的項目。
- [ ] 以公司的較低配備測試大量卡片、長路徑、長中文名稱、系統縮放、實體滑鼠側鍵與長時間閒置。記錄樣本規模與觀察值。

## 後續工作清單

本表供後續工作規劃，未建立或變更線上 Issue。需依公司實際使用的 Azure 流程，與現行 GitHub Issues / Projects 一起排定。

- [ ] 對照公司自訂流程與工作項目類型。確認未出現在當前卡片上的空欄、流程規則與無排序欄位的替代路徑，保留不支援時的明確提示。
- [ ] 補充跨頁拖曳、靠邊自動捲動及從其他迭代指定未載入父項，驗收長清單的鍵盤操作與取消。
- [ ] 評估多選移動、拖曳指派人、泳道及拆分欄。先釐清欄位、權限及部分失敗的處理，再決定支援範圍。
- [ ] 若需要連動子項，另設可逐筆核對的預覽與確認。現行單卡移動不會自動搬動整棵樹。

## 實作與驗收入口

- [桌面操作時序](../design/board-journeys.md#sprint-tasks)與[架構及權限](../design/board-architecture.md#外部-sprint-的連線與權限)說明資料路徑。
- [Rust 視窗測試](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/tests/support/sprints.rs)、[Windows 套件驗收](../../src/Tests/Board/WorkflowBoard.Desktop.Tests.Rust/windows-native.ps1)及 [Avalonia 視窗測試](../../src/Tests/Board/WorkflowBoard.Desktop.Tests/Workspace/ExternalSprintTests.cs)涵蓋操作。來源契約另見 [Rust](../../src/Tests/ExternalSources/ExternalSources.Tests.Rust/support/connector.rs)及 [.NET](../../src/Tests/ExternalSources/SourceObservation.Tests/SprintTransportTests.cs)。
- 版面採一致的分區、間距、文字標籤與狀態標示。參考 [Fluent 2 版面原則](https://fluent2.microsoft.design/layout)及 [WCAG 2.2 拖曳替代操作](https://www.w3.org/WAI/WCAG22/Understanding/dragging-movements.html)。未做完整無障礙認證。
