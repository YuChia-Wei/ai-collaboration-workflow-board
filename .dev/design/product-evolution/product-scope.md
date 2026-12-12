# 產品範圍與責任

初稿 2026-10-22，GitHub 第一版範圍修訂於 2026-11-22。已確認產品方向；以下畫面、PBI 拆分與驗收例是開發設計。可從[離線樣稿](https://github.com/YuChia-Wei/ai-collaboration-workflow-board/blob/8f3549b93b0fdb5950f5a9a58c3f2f6c62c0b1ae/.dev/design/product-evolution/github-v1-demo.html)體驗基本用法。

## 沒有外部來源的使用方式（2026-11-25）

每種原生項目有自己的工作流程。產品可設定允許的轉換與顯示名，也可指定主要追蹤的部署環境和交付政策。卡片的工作狀態、交付給誰的哪些成果，以及各環境的版本分開查閱。登記部署失敗、重試及回復時，較早的紀錄仍可追查。[狀態與交付規格](../../specs/portfolio/backlog/lifecycle-and-delivery.spec.md)

產品可以從空白的 Scrum Board 開始。Board 保存手動建立的 Epic、Feature、User Story、Task 及 Bug，包括同層順序、狀態與版本。使用者可以先回報獨立 Bug，知道受影響的 User Story 時再連結。上述項目都能連到同一產品的 workflow。外部來源若提供 Issues 或規劃欄位，其資料另外標示來源與觀察狀態。[原生待辦設計](native-scrum-backlog.md) · [領域規格與驗收情境](../../specs/portfolio/backlog/native-backlog.spec.md)

## GitHub 第一版的使用方式

打開 Board 先看到自己有哪些產品、哪些 workflow 進行中或受阻、哪件事待決，以及最後一次取得狀態的時間。第一版一個產品對應一個明確的 Board 專案。每個產品都有平行的 Scrum Board（產品待辦看板）與 Workflow Board（執行看板）。前者從 PBI 找到實作，後者從工作流程查看它支援的 PBI。首頁也能直接接手一個產品的 workflow。GitHub 整合階段，有 Project 的產品可沿用欄位與排序，只有 repository Issues 的產品也能開始工作。

| 領域與畫面 | 使用者在此做的事 | 資料與行為的歸屬 |
| --- | --- | --- |
| 產品總覽 | 找產品，看到各產品的工作，直接開啟一筆待接手的調查 | Board 依使用者可見的產品／專案範圍彙總。共享 workflow 按其完整識別只計一次。無關聯工作仍可見；能確認沒有工作才顯示零筆，部分載入或舊副本顯示範圍與時間。 |
| Scrum Board | 建立、編輯、關閉或重開 Issue；查看父子項目，將 Issue 加入選定 Project，排序、更新可用欄位 | GitHub 保存 Issue 及 Project item。Issue 的開關、Project 狀態與 Sprint／迭代各有語意。可用功能隨所選來源及權限顯示；產品內不假造缺少的欄位。 |
| Workflow Board | 從一或多個 PBI 規劃工作、留下任務進度、證據與交接；也可以先開始調查，稍後補連 PBI | Board 保存 workflow 與目前關聯；同一個 PBI 可由多個 workflow 推進。保留建立時的外部引用，後來的補連或解除可追溯，兩側都能讀回。同號 Issue 以來源 repository 與穩定識別區分。 |
| 交付與部署（Scrum Board 的交付檢視） | 選定本次承諾的成果，檢視依賴、缺件與延期原因；追查某版本進入哪個環境 | 交付計畫保存範圍，成果達到要求並能指向確切產物才可交付。部署另記產物、目標環境及實際結果。Sprint 是可選的團隊規劃節奏。 |

原生 workflow 的「進行中」表示 Board 目前記錄的狀態。阻礙和待決事項可同時存在於進行中的工作；Agent 此刻是否在線，須有獨立的 session 觀察。讀到歷史來源副本時保留其版本及觀察時間。即使工作計畫已完成，PBI 結案、成果接受和部署仍需各自的決定或事實。[現行 Workflow 實體契約](../../specs/collaboration/workflow/entity/workflow.spec.md) · [歷史領域地圖](../../specs/domain-map.md)

由 PBI 建立 workflow 時，Board 保存當時實際讀到的標題、來源識別及觀察版本，供接手者查閱。GitHub 上的名稱、成員關係或欄位改變後，Scrum Board 重新讀取現況；原始選取快照仍可辨識。對來源未提供不可變 revision 的資料，使用 Board 自己的快照識別與取得時間，畫面明示其出處。

**交付的預設取捨**：A 已就緒且可以獨立使用與交付，就把 B 移出本次計畫，記下原因。A 需要 B 時，先確認目標環境是否已有相容的 B。若尚缺 B，列出 A 的阻礙；若兩者必須共同生效或產物無法安全拆開，整組延後。共用 workflow、同一個 Epic 或同一個 Sprint 都不足以判定部署相依。部署所需的前置工作和「執行這次部署」的 workflow 分別判定，避免互等。[交付判斷例](github-v1-examples.md#交付判斷表)

**參考專案的用途**：AICF 提供「已有規劃欄位及工作階層」的情境，ArchPrecept 提供「只有 Issues，部分 Feature 可分批交付」的情境。兩者的命名、欄位與 AI 工作慣例均可演進。所有開發展示、整合及 E2E 使用新編的產品、工作與證據；AICF、ArchPrecept 和 Workflow Board 自身的工作資料、程式與 GitHub 資源均不得充當測試資料來源或目標。Board 可照常以自身 Issues 管理開發，連結僅用於規劃對照。[驗收環境與資料邊界](github-v1-examples.md)

## 產品目的與使用者

Workflow Board 的核心價值是讓人類與外部 AI Agent 圍繞同一份工作事實協作：規劃工作、拆分任務、讀取精確文件版本、記錄進度與證據、提出需要決定的事項，以及跨對話接手。Board 原先是線上工作紀錄與工作／專案管理產品；未來桌面包裝與執行整合服務這個目的。

主要使用者包括決定需求與接受成果的專案 owner、執行或接手工作的 Agent，以及需要檢視來源與交付狀態的團隊成員。目前已驗收入口仍是單 owner 的有限情境，團隊身分與權限不能由願景推定存在。

「ADE（Agentic Development Environment）」可作討論中的方向名稱，尚未定為正式產品名，也不等於首版要重建 IDE。能力優先順序如下：

1. **協作與接手**：先讓現有 Agent 工具可靠使用 Board，完成工作、文件、審閱、授權與人類決定的完整旅程。
2. **執行整合**：之後才考慮啟動、停止、觀察與管理 Agent，並定義程序、憑證、工具與工作區的控制邊界。
3. **完整 IDE 體驗**：編輯器、終端、除錯等深度整合是可選遠期方向，沒有承諾必要性或日期。

## 責任分工

| 能力／資料 | 主要 owner | 邊界 |
| --- | --- | --- |
| Workflow、Task、Assignment、文件 revision、operation receipt、可信授權及 UI | Board | 保存其工作事實，提供 API／CLI／MCP／UI；平台通行不等於業務權限 |
| ADR、Lesson、Workflow 的通用紀錄方法與生命周期 | Framework | 沿用各紀錄語意；決策、觀察、接受及規則採納不能混為一談 |
| 記憶選取、摘要、形成、引用、失效與按需召回契約 | Framework 規劃主責 | 對不同專案與工具可用，不把 Board 或雲端設為必要條件 |
| 需求、決策內容、知識適用範圍、來源授權與保留政策 | 各專案 owner | Framework 提供方法，不能代替專案作決定 |
| Session 事件、上下文注入及使用觀察 | 實際 Agent client／runtime adapter | 必須接到該工具真的提供的事件與入口；有 MCP 工具不代表自動載入 |
| 記憶來源查看、版本追溯與人類操作介面 | Board 與 Framework 整合 | Board 可成為來源及介面，沿用所選契約，不建立另一套通用記憶權威 |
| 程序執行、隔離、停止、資源控制 | 未來執行整合能力 | 待明確需求後決定落點，不預設先建立另一個 repository |
| 開發工作狀態、排程與優先順序 | 各自 GitHub Issues／Projects | 本設計不取代現行工作管理，也不擅自搬遷 Framework 的治理資料 |

單一領域核心指的是**同一 bounded context 的業務規則與應用案例可被多種 adapter 使用**，不表示把 Board 與 Framework 合併成一個大型 domain，或讓前端承擔可信授權及交易不變量。

## Board 範圍

### 近期優先順序（2026-11-22）

1. 完成產品首頁、產品內兩種看板及可操作的領域流程。使用合成案例讓 owner 先檢視導航、狀態語意與跨卡接手。
2. 完成 GitHub Issues／Projects 的 UI、讀寫回報及隔離驗收；包含只有 Issues 的使用方式、稍後補連、部分成功與重試。
3. 用明確的交付範圍與環境證據完成交付檢視。地端 Azure DevOps 與 Azure DevOps Services 都排在 GitHub 版 UI 與相關操作完成之後，另行選擇首個場景。

### 既有協作工作（2026-10-22 提出，延續追蹤）

- 保留已交付的可攜核心、線上 MCP／API、Windows CLI 與跨介面接手。
- 補足可靠性及完整退出能力的證據與缺口（#6），沿用既有 CAS／receipt 機制。
- 收斂可信人類入口（#14）與後端提交／審核／成果接受規則（#13），接續 #7 已完成的 UI。
- 按需求安排不同 Agent 的獨立身分（#11）、有來源的 session 觀察（#12）及交付／部署追溯（#8）。

這些工作讓產品能清楚回答「誰基於哪個版本做了什麼、哪些工作完成、哪些成果已接受、哪些資訊仍未知」。任務完成、成果接受與 Agent 程序停止必須分開呈現。

### 後續部署目標

| 情境 | 期望價值 | 資料權威與階段 |
| --- | --- | --- |
| 現有 Sites 網站 | 持續交付與驗證協作流程 | 現行 JavaScript／Worker／D1；近期主線 |
| 團隊自管服務＋網頁或桌面 client | 容器、部署與維護可由團隊掌握 | 線上服務為權威；服務端及 PostgreSQL 遷移需另評估 |
| 桌面 client 連線上服務 | 提供桌面工作入口及日後本機整合 | 桌面包裝本身不構成離線系統 |
| 單機本地離線產品 | 銀行、敏感或外網受限環境可保存及接手工作 | 本機 SQLite 為所選權威；完整本地產品開發依進度延後 |
| 企業內網服務＋clients | 無外網但有內網的多人協作 | 中央內網服務為權威；與單機離線是不同部署情境 |

「前後端分離」先要求契約及責任分離，不強迫第一天就以不同網域、服務或 repository 部署。選定一份 workflow 的可寫權威後，不因斷線默默雙寫、切換 store 或啟動雙向同步。

## 技術方向

- 未來後端語言以 **C#／.NET 優先**，理由是 owner 熟悉、容易 review 與長期維護。Rust 為有興趣學習的次選；Go 為第三順位。這是選型偏好，不是已授權重寫。
- 初期 Sites 保留目前技術。現有 JavaScript 核心能否暫時重用、何時建立 C# 實作，依移出 Sites 的切片決定。
- 遵循 DDD、Clean Architecture／Hexagonal Architecture；要求領域語言、不變量、port 及可觀察行為，不能只以資料夾結構驗收。
- 本機 SQLite 方向已接受。未來離開 Sites 的伺服器資料庫優先評估 PostgreSQL；目前 D1 繼續使用。
- UI 框架與桌面外殼未選定。Tauri、WinUI／WebView2 與 Electron 的比較見 [架構](architecture-and-deployment.md)；macOS／Linux 是否首批支援仍未決。

## 首階段範圍外

首階段不包含全功能 IDE、任意 Agent 的自動啟停、跨裝置雙向同步、跨專案個人記憶、模型訓練或把私人聊天自動匯入工作資料。也沒有因本次規劃而部署新的服務、安裝記憶工具或變更既有資料保留政策。

記憶可以在完整 Agent 執行管理之前提供價值；但必須先確立來源、有效性與取用契約，不能以接上向量資料庫代表「AI 已經學會專案」。
