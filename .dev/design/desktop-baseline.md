# Workflow Board 的 .NET 桌面基礎版

[離線圖解](desktop-baseline.html) · [建置與使用](../../src/README.md#桌面工作區) · [封裝與驗收](desktop-publishing.md) · [效能基準](desktop-performance.md) · [技術選型圖集](decisions/desktop-atlas.html)

這一版要讓一個人可以離線把需求排入 Sprint、在工作流執行任務、留下交接紀錄並追蹤交付。桌面和 Web 共用現有 .NET 業務實作，各自持有資料。先用可重跑的工作量記錄桌面版的回應時間與記憶體，再決定後續要調整哪一段。

## N01 桌面程序如何執行既有業務

本頁保留原生工作區的邊界。[Sprint 看板](board-architecture.md#外部-sprint-的連線與權限)可使用目前產品或切換資料來源。獨立入口省略本機產品。Azure 與 GitHub 保持和本機手動觀察分離，另見[開單與回覆中斷](board-journeys.md#sprint-tasks)。

跨平台交付優先，先採 .NET 10 與 [Avalonia.Desktop 12.2.2](https://www.nuget.org/packages/Avalonia.Desktop/12.2.2)。同一份 C# 介面可針對 Windows、macOS 與 Linux 建置。各平台的視窗、輸入法、縮放及輔助技術仍需分別驗證，詳見 [Avalonia 平台說明](https://docs.avaloniaui.net/docs/overview/supported-platforms)。

```mermaid
flowchart TB
  subgraph D["一個桌面程序 · .NET 10"]
    direction TB
    A["Avalonia 視窗甲"] --> W["DesktopWorkspace<br/>依工作區排隊執行"]
    B["Avalonia 視窗乙"] --> W
    W --> P["產品、待辦與 Sprint"]
    W --> E["來源觀察、工作流<br/>工作紀錄與交付"]
    P --> Q["既有應用服務與領域規則"]
    E --> Q
    W --> C["BoardStorage.OpenDesktop"]
    C -. 建立儲存介面實作 .-> I["各模組 SQLite 配接器"]
    Q -->|透過儲存介面| I
  end
  W -->|鎖定與核對| M["desktop.json"]
  W -->|提交前保存原請求| J["pending 目錄"]
  I --> DB[("workflow-board.sqlite")]
```

[桌面入口](../../src/Board/Presentation/WorkflowBoard.Desktop)直接呼叫應用服務。[組裝層](../../src/Board/Composition/WorkflowBoard.Composition/BoardStorage.cs)開啟各模組的 SQLite 實作。桌面程式無須啟動 YARP、Kestrel、Node、WebView 或另一個後台程序。現有 [Web 架構](board-architecture.html)照常運作。架構檢查限制桌面對 Web 主機和 SQLite 實作的編譯相依。

| 方案 | 適用條件 | 本階段取捨 |
| --- | --- | --- |
| Avalonia 共用桌面介面 | 先交付三個平台的 .NET 基礎版 | 共用視窗和互動程式，另負擔自繪控制項及圖形函式庫。與 React 共用業務詞彙和操作結果，兩套畫面分別維護。 |
| WinForms、WPF 或逐平台原生介面 | 僅限 Windows，或願意各自維護 Windows、macOS 與 Linux 介面 | 保留給有證據的輸入法、輔助功能或平台整合需求。 |
| WebView 與 React | 既有網頁元件的重用價值高於桌面體驗差異 | 需要將瀏覽器引擎、橋接和子程序記憶體一同計入。 |
| Rust 桌面或共用 Rust Domain | 量測顯示特定瓶頸值得承擔額外的介面與發行成本 | 保留[歷史候選方案](decisions/desktop-options.md)與[共用規則分析](decisions/shared-rust-domain.md)。本版保留 .NET Application 和 Domain，不加入跨語言呼叫。 |

### 可用範圍

| 位置 | 可以完成的工作 |
| --- | --- |
| 產品目錄 | 建立、改名、搜尋、以短識別碼辨認同名產品，另開視窗。空工作區可選擇建立七張卡片的範例。 |
| 需求待辦、狀態看板 | 建立和編輯 Epic、Feature、User Story、Task、Bug。可收合、篩選、同層排序、指定 Sprint、切換合法階段、查看歷史及處理 Bug。看板依起始、進行、已關閉歸欄，點卡片回詳情。 |
| Sprint | 建立一期或連續多期、調整日期與預設週期、檢視期間內的卡片。 |
| 工作流與來源 | 以本機待辦或手動記錄的外部觀察建立工作流，建立初始計畫、認領任務、記錄進度、暫停、繼續及完成。 |
| 交付追蹤 | 管理交付草案、政策與環境，記錄交付、部署嘗試和環境觀察。登錄結果不會向外部部署。 |
| 工作紀錄 | 記錄人工任務、工作內容、交接與文件版本，與工作流及待辦維持獨立修訂。 |

限單一本機使用者。遠端工作區、離線同步、Web 資料庫搬移、計畫改版、跨身分審閱及完整的來源封存與可攜工具仍在此版範圍外。外部觀察由人輸入。範例是多個個別提交的操作，中斷時保留已完成的部分。

## N02 兩個視窗如何處理衝突與中斷

每個視窗保留自己的產品、選取與草稿。產品改名、待辦與 Sprint 使用各自所屬的修訂。背景讀取完成時核對視窗與請求序號，避免較晚回來的舊產品覆蓋目前畫面。切換時若有未儲存的表單，可以取消並繼續編輯。

```mermaid
sequenceDiagram
    participant A as 視窗甲
    participant B as 視窗乙
    participant W as 桌面工作區
    participant J as 待核對檔案
    participant S as 應用服務與 SQLite
    A->>W: 產品改名，預期修訂 1
    W->>J: 先存操作識別與完整請求
    W->>S: 使用原識別提交
    S-->>W: 已保存修訂 2 與回條
    alt 收到結果
        W->>J: 核對並移除原請求
        W-->>A: 顯示新名稱
        B->>W: 用另一識別從修訂 1 改名
        W->>J: 保存乙的原請求
        W->>S: 檢查乙的預期修訂
        S-->>W: 拒絕過期寫入
        W->>J: 核對並移除乙的請求
        W-->>B: 保留輸入，重讀供比較
    else 收到結果前中斷
        W->>J: 重開後列出未核對請求
        W->>S: 依原產品與操作查回條
        S-->>W: 查回已保存的結果
        W->>J: 核對並移除原請求
        W-->>A: 顯示原結果
    end
```

若中斷發生在提交前，查無回條時會詢問是否以原識別和原內容重送。保留待核對項目時，桌面會提示先處理再進行一般寫入。未送出的表單只在記憶體內，程序異常退出會失去草稿。重開時不自動提交草稿。

[工作區](../../src/Board/Presentation/WorkflowBoard.Desktop/Workspace)使用獨占識別檔、擁有者、格式版本與 SQLite application_id，避免誤開不相容的資料庫。這些檢查不提供加密。待核對檔案可能含完整文字，請使用個人專屬的本機資料夾並在全部視窗關閉後備份整個目錄。沒有跨程序或網路共享資料夾的多寫入者協定。

### 驗證與重審

- [桌面測試](../../src/Tests/Board/WorkflowBoard.Desktop.Tests)用真實 SQLite 和 Avalonia Headless 測試表單、改名與編輯衝突、改動後重開、排程、工作流、交付、人工紀錄及原請求復原。這些案例涵蓋[桌面驗收設計](../specs/tests/desktop.test-spec.md)的部分行為。乾淨機器、簽章、實體鍵盤、讀屏及斷電仍需分開驗收。
- [封裝與平台證據](desktop-publishing.md)區分能建置、能啟動和已在目標機器驗收。[基準與樣本](desktop-performance.md)區分單純執行服務和含畫面更新的操作。
- 若大型待辦的切換或搜尋變慢，先分開量測查詢、資料投影與畫面配置。若工作集過大，核對受控保留量、原生繪圖及資料庫快取。只有同一硬體、資料、功能與量測邊界的結果才能用於語言或 UI 選型。
