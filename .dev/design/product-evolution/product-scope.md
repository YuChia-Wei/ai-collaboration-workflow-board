# 產品範圍

產品可以從空白目錄開始，獨立建立原生 Scrum 待辦、Sprint 與各類型的狀態流程。產品登錄保存產品 ID 與名稱，行事曆保存週期和具名 Sprint，待辦保存規劃項目的識別、次序、狀態、排期與關聯。三者各自管理修訂。[目前的本機操作](../../specs/local-board.spec.md)

後續產品總覽依每個可見產品彙整活動工作、阻礙與決策，顯示能確認的範圍及時間。「需求看板」（Scrum Board）由 PBI 找到支援的工作流，「工作流」（Workflow Board）由執行中的任務查看關聯需求、成果及交接。原生卡和外部 Issue 可同時存在；每個外部項目帶來源、穩定識別及觀察版本。GitHub 整合可依所選 repository、Project 與權限呈現可用的欄位及操作。保存來源觀察、執行外部變更與證明變更已生效各有獨立結果。[產品總覽與關聯規格](../../specs/portfolio/product-board.spec.md)

交付與部署各自記錄對象、確切產物、範圍及觀察時間。從一張已完成的卡可以繼續追到交付或部署證據。[工作階段與交付](../../specs/portfolio/backlog/lifecycle-and-delivery.spec.md)


## 已選定的 GitHub 整合範圍

Scrum Board 提供 GitHub Issue 的建立、編輯、關閉、重開、原生父子階層讀取，以及將 Issue 加入選定 Project、更新可寫欄位與排序。Issue 開關、Project 狀態、迭代和 workflow 執行狀態各自有權威來源。Board 保存當時所選 PBI 的識別、標題和觀察版本，之後能向 GitHub 重新讀取實際現況。顯示號碼與正文提及均不足以建立穩定關聯。

建立 Issue 與加入 Project 是獨立外部效果。只有第二步失敗時，保留已建立的 Issue、失敗原因及下一步，只重試 Project 操作。回覆遺失先對帳，無法確認結果時保留查回線索和未送出內容。只有 repository Issues 的產品也能規劃工作並接手。[七個驗收情境](github-work-and-delivery.md)

上述順序適用於完整的 Web 整合規劃。[Windows 桌面與 CLI](../../../src/Clients/WorkflowBoard.SprintCli/README.md)優先支援 Azure DevOps Server 的 Sprint 與子 Task。GitHub Issues 與 Project 在這個入口限唯讀。模擬測試不代表公司伺服器或 GitHub 供應端已驗收。

## 協作與平台待決事項

需要另行決定人類審閱入口、可信身分與有效期、成果接受及豁免條件，以及內容改變後的重新審閱方式。多 Agent 的獨立憑證和最小能力、session 來源與觀察過期時間、交付環境的證據提供者、完整資料退出的範圍及驗證各需相應的產品決定。

目前先在 Web 驗證功能與操作方向。待方向穩定後，另行規劃本機版，使用原生 UI，排除以 WebView 或瀏覽器外殼承載 Web 介面。目標平台、原生框架與本機服務的運行方式留待該階段決定。[Web 介面設計與原生版邊界](web-ui.md)

部署可涵蓋團隊自管的中央服務、無外網的企業內網服務、單機離線資料庫。每個 workflow 選明確可寫權威。離線同步的衝突處置、本地 AI 或受控 runner，取決於後續場景。

專案工作記憶由 Framework、Board 與實際 client 分工，分別提供召回契約、來源紀錄與實際載入或使用證據。[協作記憶需求](framework-memory-proposal.md)
