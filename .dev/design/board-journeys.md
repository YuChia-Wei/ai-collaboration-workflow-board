# Workflow Board · 從產品規劃到交付與接手

[離線圖解](board-journeys.html) · [系統架構](board-architecture.md) · [驗收索引](../specs/tests/internal-mvp.md)

桌面版請另看[多視窗、草稿與回條核對](desktop-baseline.md)及[離線時序圖](desktop-baseline.html#N02)。下列 Web、CLI、MCP 路徑不代表桌面 UI 已涵蓋全部動作。

用九個情境追蹤 Workflow Board 的操作。先看誰能改變哪份資料，再看衝突、斷線或切換主機時，讀者能從哪些證據判斷結果。

產品、行事曆、待辦、工作流、交付與來源各自管理修訂。下圖的版次只在指定對象內比較。例子與測試入口用來說明可驗證行為，執行結果以該次測試輸出為準。

1. [產品登錄](#registry) · [Rust 雙視窗復原](#rust-recovery)
2. [待辦與 Sprint](#backlog)
3. [建立與關聯工作流](#links)
4. [一致的審閱快照](#review)
5. [交付追蹤與環境版本](#delivery)
6. [工作紀錄雙主機切換](#cutover)
7. [來源觀察與不可變副本](#sources)
8. [Sprint 看板查單、移動與開 Task](#sprint-tasks)
9. [離線查閱 Framework 和練習任務交接](#framework-workspaces)

<a id="registry"></a>

## 01　改名後，兩個入口如何認得同一個產品？

**ProductPlanning · ProductRegistry**

在「工作首頁」建立私人產品後，可選「規劃需求」或「直接建立工作流」。後者先開啟工作流草稿表單，允許零張關聯卡。回訪時可從首頁過濾受阻與待決工作流，或用 Ctrl+K 依名稱和識別搜尋。目錄中的同名產品可用識別碼分辨。選好產品後，從「管理與資料」變更產品名稱。

以下沿用規格的虛構產品「稻禾預約」。先從協作入口建立產品，接著在產品目錄改名。兩端持有同一個產品識別，各自保留各自的操作回條。

```mermaid
sequenceDiagram
    actor U as 規劃者
    participant W as React
    participant G as YARP
    participant A as Board API 與應用服務
    participant D as SQLite
    U->>W: 從目錄開啟已建立的產品
    W->>G: 讀取產品
    G->>A: 轉送登錄查詢
    A->>D: 依產品識別查詢
    D-->>A: 名稱與產品修訂 1
    A-->>G: 回傳產品
    G-->>W: 顯示第 1 版
    U->>W: 提交新名稱
    W->>G: 產品、預期修訂 1 與操作識別
    G->>A: 轉送改名請求
    A->>D: 核對操作與目前產品修訂
    alt 首次提交且仍在第 1 版
        D-->>A: 寫入成功，產品升至第 2 版
        A-->>G: 接受
        G-->>W: 顯示新名稱
    else 另一個改名已先提交
        D-->>A: 拒絕過時的改名
        A-->>G: 衝突
        G-->>W: 提示重新讀取
    end
    W-->>U: 查回目前名稱與修訂
```

- **競爭條件**　YARP 將 API 請求轉送給 Board API，應用服務透過 SQLite 儲存。若協作端用第 1 版送出 project.rename，登錄端已先改名，則協作端收到拒絕。兩個連線競爭同一版時，至多一個改名生效。
- **交易中斷**　協作入口改名時，ProductRegistry 沿用協作交易。若新名稱已寫入而回條未能保存，名稱與產品修訂一起回復，查詢該操作為未知。恢復寫入後可用同一操作重試。
- **為何保留回條**　稍後即使產品已再次改名，重送原操作仍可查回當次結果。要回答「現在叫什麼」，須重新查詢產品。
- **目錄讀取失敗**　首頁保留失敗產品與錯誤，標明統計只涵蓋成功讀取的產品。沒有關聯卡的工作流也要計入總數。

**規格**　[產品登錄](../specs/local-board.spec.md) · [專案範圍](../specs/collaboration/queries/project-registry-and-scope.spec.md) · [產品總覽](../specs/portfolio/product-board.spec.md)

**驗證**　[共用產品修訂](../../src/Tests/WorkflowCollaboration/WorkflowCollaboration.Tests/SqliteCollaborationTests.Projects.cs) · [並行改名與重開資料庫](../../src/Tests/ProductPlanning/ProductPlanning.Tests/ProductRegistry/ProductRegistrySqliteTests.cs) · [目錄操作](../../src/Tests/Acceptance/ProductRegistry/registry.mjs)

<a id="backlog"></a>

## 02　規劃週末停診，哪張卡要排入本期？

**ProductPlanning · SprintCalendar、ProductBacklog**

團隊要列出週末邊界，並追蹤「週日顯示為可預約」的錯誤。用父子關係表達工作分解，用 Bug 關聯指出受影響的成果，用 Sprint 表達這次要做哪一張卡。

空白的「需求看板」可從 Epic、User Story 或 Bug 開始。先選 User Story「看到可約時段」時，可選既有 Feature。若缺上層，就在同一張表單補上 Feature「挑選時段」，再選擇或一併建立 Epic「線上預約」。按一次「建立需求」保存整組，若任一項無效，這次不會建立任何卡。表單指定的 Sprint 只套用在 Story 上。

在「待辦階層」展開 Epic「線上預約」，直接開啟 Feature「挑選時段」，也可按父項列上的 ＋ 新增直屬子項。選取 Epic 後，詳情列出直屬 Feature 的總數與已關閉數。每一列都有類型、標題、階段及 Sprint。開啟 Feature 可回到上層 Epic，也可繼續查看直屬 Story。

進入「需求看板 → 設定 → Sprint 排程」。選日期會帶出起始星期，改星期會從選定日期起找最近符合的日期。輸入名稱、週數與建立期數，可預覽連續 1 至 52 期。核對各期名稱和日期後一次送出。若往後也要沿用這次的週期，勾選「將週數與起始星期設為產品預設」。

```mermaid
flowchart TD
    C["建立 1 至 52 期，可同步更新預設"] --> V{"行事曆修訂有效且所有期間合法？"}
    A["調整週期"] -->|只改本期| B["保留其他期與預設"]
    A -->|本期及之後| F["從本期連續重排，更新預設"]
    B --> V
    F --> V
    V -->|是| P["整批儲存，行事曆修訂加一"]
    V -->|否| X["整批拒絕，保留期間與預設"]
```

調整既有 Sprint 時，「只改本期」不能跨入前後期。「本期及之後」會消除這些期間之間的空檔，送出前先確認預覽及影響期數。兩種調整都保留各期名稱、識別和已排入的需求。若只要換一張卡的 Sprint，選該卡的「調整排期」。

```mermaid
flowchart TD
    E["Epic · 線上預約"] -->|展開直屬 Feature| F["Feature · 挑選時段"]
    F -->|開啟直屬 Story| S["User Story · 看到可約時段"]
    B["根層 Bug · 週日可預約"] -.->|影響| S
    S -->|新增直屬 Task| T["Task · 列出週末邊界"]
    T --> Q{"所選 Sprint 屬於本產品且已存在？"}
    Q -->|是| A["Task 排入本期，僅推進待辦修訂"]
    Q -->|否| R["拒絕寫入，保留原本排期"]
```

根層 Bug「週日可預約」可指向這張 User Story，仍留在根層。預期是週日停診，實際卻能選取週日。

- **日曆邊界**　新產品預設從星期一起算兩週，含首尾共 14 天。每期可選 1 至 4 週，結束日為開始日加上 7 × 週數 − 1 天。若期間重疊，這次建立和勾選的預設變更會一起被拒絕。既有期間維持原日期。
- **同時規劃**　兩個人都讀到待辦第 8 版、行事曆第 2 版。一人改 Task 說明，另一人建立不重疊的 Sprint，兩人都能提交。讀回待辦第 9 版、行事曆第 3 版。Task 換期只改自己的引用，父項 Story 仍未排期。
- **編輯與排序**　同一父項下可以拖曳排序，也可在詳情用「調整同層順序」。排序保留原父項、階段及 Sprint。編輯時省略 Sprint 保留排期，明確移出才清空。直接在 Epic 下建立 Task，或使用舊待辦修訂移動卡片，都應被拒絕。
- **轉換階段**　在「設定 → 狀態流程設定」查看各類型的允許轉換。「狀態看板」中，拖至合法的一般階段會直接送出。特殊 Bug 結案先填處置與原因，選「重複」還須指定原始 Bug。鍵盤可用卡片的「移動」選擇目標並確認。取消或被拒時原階段不變。下方的交付與部署另需[實際證據](#delivery)。
- **狀態獨立**　卡片可以先獨立存在。待辦 Task 與工作流內的任務各有歷程，關閉父卡也不會連帶關閉子卡、相關 Bug 或工作流。

**規格**　[階層與節奏](../specs/portfolio/backlog/native-backlog.spec.md) · [階段轉換](../specs/portfolio/backlog/lifecycle-and-delivery.spec.md)

**驗證**　[合法父子型別](../../src/Tests/ProductPlanning/ProductPlanning.Tests/ProductBacklog/BacklogHierarchyTests.cs) · [整組建立 Story](../../src/Tests/ProductPlanning/ProductPlanning.Tests/ProductBacklog/StoryCreationTests.cs) · [跨年與閏年](../../src/Tests/ProductPlanning/ProductPlanning.Tests/ProductBacklog/BacklogSprintBoundaryTests.cs) · [連續多期](../../src/Tests/ProductPlanning/ProductPlanning.Tests/ProductBacklog/SprintSeriesTests.cs) · [往返父子卡](../../src/Tests/Acceptance/ProductBacklog/browser.mjs) · [階層操作與排序](../../src/Tests/Acceptance/ProductBacklog/hierarchy.mjs) · [狀態看板](../../src/Tests/Acceptance/ProductBacklog/status-board.mjs)

<a id="links"></a>

## 03　同時選兩張卡，回應遺失後怎麼辦？

**WorkflowCollaboration × ProductPlanning × ExternalSources（SourceObservation）**

規劃者要讓同一個工作流支援原生 Story 與一張外部觀察卡。送出時保留每張卡的完整來源身分與版本，避免兩個儲存庫的同號卡互相取代。

```mermaid
sequenceDiagram
    actor U as 規劃者
    participant W as React
    participant G as YARP
    participant A as 工作流應用服務
    participant D as SQLite
    U->>W: 選兩張卡與工作流目標
    W->>G: 建立工作流，預期修訂 0
    G->>A: 轉送相同的操作與選取
    A->>D: 交易中核對工作流及每張卡的版本
    alt 任一張版本已變
        D-->>A: 保存拒絕，沒有新增工作流或部分連結
        A-->>G: pbi_version_conflict
        G-->>W: 重新讀取及選取
    else 全部符合
        A->>D: 一起提交事件、快照、關聯歷史、修訂及回條
        D-->>A: 已提交
        A-->>G: 接受回條
        G--xW: 例子中回覆中斷
        W-->>U: 鎖住切換與其他寫入，提示重送
        U->>W: 重送原請求
        W->>G: 相同目標、操作識別、版本及原文
        G->>A: 轉送重送請求
        A->>D: 核對原操作與回條
        D-->>A: 原接受結果
        A-->>G: 相同回條
        G-->>W: 確認後解鎖
        W-->>U: 兩張卡都指向同一個新工作流
    end
```

- **辨認新工作流**　建立後先看工作流名稱和關聯結果。一般回饋收起 GUID，若送出結果仍待確認，可展開「操作識別資訊」核對。同名工作流仍依完整識別分開讀寫。
- **新增、補連、解除**　可先建立沒有卡的工作流。補連及解除須使用目前工作流修訂，選取不可為空。來源卡已被移除時，仍可用當初保存的版本解除，原始選取及關聯歷史繼續可查。
- **已知拒絕**　缺卡、重複連結或選取已過時會整批拒絕。原樣重送仍得到當次拒絕。要採用更新過的卡，先重新讀取，再用新的操作識別提交。外部卡以 Board 當下讀到的觀察為準。
- **結果不明**　回覆遺失、目標不一致或內容無法驗證時，禁止關閉詳情、換卡或另開寫入。保留原網址、識別、版本和請求原文，授權有效才重送。此頁的待確認請求只存在記憶體，重新載入可能遺失。

**Agent 查回條**　從 `/mcp` 呼叫 `board_workflow_create_with_pbis` 或 `board_workflow_link` 後若回覆中斷，用 `board_operation_get` 核對原工作流及操作識別。需要重送時保留原身分、目標、修訂與完整內容。過期選取被拒後重新確認版本，以新操作送出。[MCP 驗收](../../src/Tests/Acceptance/Board/mcp-http.mjs)

**規格**　[多卡與解除規則](../specs/portfolio/product-board.spec.md) · [規劃契約](../../src/BC-Contracts/Planning/README.md)

**驗證**　[協作瀏覽器入口](../../src/Tests/Acceptance/WorkflowCollaboration/browser.mjs) · [截斷回覆與重送比對](../../src/Tests/Acceptance/WorkflowCollaboration/planning-browser.mjs) · [交易與回條](../../src/Tests/WorkflowCollaboration/WorkflowCollaboration.Tests/SqliteCollaborationTests.cs)

<a id="review"></a>

## 04　讀取途中有人解除關聯，還能審閱嗎？

**WorkflowCollaboration**

開啟工作流後，先看最近交接與目前阻礙。若有未決問題，從「檢視待決事項」查看依據。從「關聯需求」進入需求詳情後，可沿關聯工作流返回。窄版提供任務狀態跳轉。看板外的產品切換與搜尋也受待確認操作保護。

工作計畫說明整個工作流的做法與順序。任務卡保存各自的說明、完成條件與進度。在「執行任務」按「待開始」旁的 ＋，可先記下任務，ID 留空會自動編號。只新增任務會推進工作流修訂，已有計畫時沿用原版，沒有計畫時也不會建立空白文件。

```mermaid
flowchart TD
    D["工作流草稿"] -->|先記任務| T["任務等待工作計畫"]
    T -->|儲存第一版計畫| P["未結束任務取得計畫依據"]
    D -->|先寫計畫| C["可同時或稍後新增任務"]
    P --> R{"已有工作計畫和可承接的任務？"}
    C --> R
    R -->|是| S["從頁首開始工作流，再認領任務"]
    R -->|否| N["保留草稿，提示尚缺的條件"]
```

開始工作流後，將可承接的卡片從「待開始」拖到「進行中」即可認領。

從「進行中」拖回「待開始」需填交接，拖到「受阻」需填原因與交接，拖到「已完成」需逐項填寫成果。從「受阻」拖回「待開始」需說明如何解除阻礙。表單送出且儲存成功後卡片才會移動，取消或遭拒時保留在原欄。

也可點卡片開啟任務詳情，依狀態認領、回報進度或處理任務。工作流詳情與任務詳情都有「返回工作流」，可直接回到同一產品的工作流清單。若只想回到原工作流的任務看板，按右上角 ×、按 Esc 或點暗色背景即可。在「交接紀錄」留下交接或檢查點，在「決策與依據」處理決策和文件。

**兩個 Agent 如何交接同一張任務卡**　給 A、B 不同的[本機 bearer 綁定](../../src/BC-Contracts/Board/mcp.md)，都具備 read、execute。兩者經 YARP 的 `/mcp` 使用同一工作流。若都匿名，服務只會看到同一個本機操作者。

```mermaid
flowchart TD
    Claim["A 認領任務"] --> Check{"誰拿這筆指派回報？"}
    Check -->|"B"| Reject["拒絕代報 · 仍由 A 承接"]
    Check -->|"A"| Report["保存 A 的進度"]
    Report --> Release["A 釋出任務"]
    Release --> Read["B 讀取進度 · 作者仍為 A"]
    Read --> Take["B 依最新修訂重新認領"]
```

[驗證交接、重送與唯讀重啟](../../src/Tests/Acceptance/Board/mcp-http.mjs)

審閱者打開工作流詳情時，規劃資料仍帶著舊卡，另一人剛好解除關聯。前端須先確認兩份回覆屬於同一個工作流、同一次修訂，才可以把任務、證據和操作放進同一個畫面。

```mermaid
flowchart TD
    P["讀取規劃，第 1 版仍有卡"] --> U["另一人解除關聯，工作流升至第 2 版"]
    U --> C["上下文讀到第 2 版"]
    C --> R["兩份資料不一致，重讀一次"]
    R --> Q{"完整 WorkflowRef 與工作流修訂都相同？"}
    Q -->|是| S["只顯示該版關聯與證據，按權限開放操作"]
    Q -->|否| L["停止自動重試，隱藏寫入與審閱"]
    L -->|手動重新讀取| Q
    S --> D{"指定文件版本與原文雜湊符合？"}
    D -->|是| W["檢視原文，準備未送出草稿"]
    D -->|否| E["顯示文件讀取失敗，禁止下載錯版"]
```

- **文件依據**　讀指定版文件，核對 UTF-8 原文的 SHA-256 才顯示或下載。快照、版本或摘要不符時顯示失敗。找不到、沒有權限與無資料各自呈現。
- **草稿邊界**　確認前檢查決策或任務成果的目標、版次、依據及意見。意見必須有非空白內容，最多 4,000 字。改意見後須重新確認。下載保留 status=unsent，不產生正式命令、回條或審核歷史。
- **驗收觀察**　一次競爭後應看見第 2 版，舊卡已無法解除。連續兩次競爭必須停下，測試再手動讀到一致的第 4 版。完成任務不代表人類已接受成果。

**規格**　[工作流詳情與草稿](../specs/collaboration/adapters/workflow-review.spec.md) · [上下文與分頁](../specs/collaboration/queries/workflow-context.spec.md)

**驗證**　[工作流詳情入口](../../src/Tests/Acceptance/WorkflowCollaboration/browser.mjs) · [兩次競爭後停止](../../src/Tests/Acceptance/WorkflowCollaboration/planning-browser.mjs) · [跨修訂游標失效](../../src/Tests/WorkflowCollaboration/WorkflowCollaboration.Tests/SqliteCollaborationTests.Queries.cs)

<a id="delivery"></a>

## 05　Story 已完成，客戶的環境是哪一版？

**Delivery × ProductPlanning**

查詢功能已完成，匯出仍待驗收。從產品或指定需求進入「交付追蹤」。在「交付清單」新增一份給客戶的 V3 草案，納入查詢功能整項，寫下匯出的延期原因。完成 Story 只推進待辦修訂。

```mermaid
flowchart TD
    D["交付清單 · 儲存 V3 草案"]
    D -->|取得收件證據| C["確認交付對象、時間與證據"]
    D -->|已有確切版本| A["從交付卡記錄部署"]
    A --> T["測試環境成功，核對到 V3"]
    A --> F["正式環境失敗，核對到 V2"]
    F --> R["重試成功，保留失敗原因"]
    R --> Q{"正式環境核對到哪一版？"}
    Q -->|V3| Y["查詢功能整項已部署"]
    Q -->|仍是 V2| B["V3 尚未生效"]
    Q -->|尚未核對| N["待確認，保留 V2 與時間"]
```

- **交付與部署**　草案至少包含一項成果。只有指定對象收到整項成果，才能標示整張卡已交付。從交付卡記錄部署時，無論交付是否已確認，都要有確切版本，並保存與這份交付的關聯。重試及回復引用前次嘗試。獨立紀錄不依版本補連。
- **核對版本**　在「環境部署」記錄實際觀察時間、版本與證據。以觀察時間判讀，測試環境不能替代正式環境。要標示整項已部署，須有同環境、同產物且包含全項的成功部署，並在該次部署後核對到相符版本。若又有新嘗試，需重新核對。
- **未關單提醒**　若需求仍開啟且適用部署，須由同一份已確認交付及其明確關聯的成功部署直接列入整項。一般部署重試成功也算，回復不計。該環境最新核對的版本相符且之後沒有新嘗試時，「交付清單」與「環境部署」會列出目前階段、環境、版本與需求連結。核對版本與確認交付的先後不限。提醒只針對該需求，不延伸到父子項或工作流，也不強制關單。
- **其他入口**　「設定」管理環境、交付政策與部署適用性。在需求的「狀態看板」拖到「已交付」或「已部署」只開啟對應流程。缺少環境時先引導新增，交付本身無須先設環境。Board 只保存紀錄，不執行部署。
- **獨立修訂**　環境、嘗試、讀回與交付共用交付修訂。測試另驗證草案提交後遺失回應，重載並恢復只出現一筆。此情境與從卡片建立工作流時保留當頁請求分開驗證。

**設計與規格**　[試用情境與人工判斷](product-evolution/pbi-lifecycle-and-delivery.md) · [交付與讀回條件](../specs/portfolio/backlog/lifecycle-and-delivery.spec.md) · [規劃契約](../../src/BC-Contracts/Planning/README.md)

**驗證**　[產物、範圍與時間](../../src/Tests/Delivery/Delivery.Tests/DeliveryEvidenceTests.cs) · [重載後恢復草案](../../src/Tests/Acceptance/Delivery/browser.mjs) · [三種狀態分開呈現](../../src/Tests/Acceptance/Board/core.mjs)

<a id="cutover"></a>

## 06　來源停用後，新主機能獨立續寫嗎？

**WorkRecords · FT-X05**

「管理與資料 → 工作紀錄」用來保存一件工作的步驟、文件、證據與交接。人工紀錄與本機可攜紀錄分開保存。可攜紀錄另支援附件、審閱、匯出與還原。這裡的步驟不會同步成「工作流」的任務。

本圖重現 FT-X05 的雙主機驗收。A、B 是兩個獨立的本機服務與資料庫，移轉範圍是一個工作紀錄的 namespace。先在兩端比對內容，再隔離來源，才能觀察 B 是否仍依賴 A。

```mermaid
sequenceDiagram
    participant A as 主機 A 與來源庫
    actor U as 移轉操作者
    participant B as 主機 B 與獨立庫
    U->>A: 匯出指定 namespace
    A-->>U: 原始套件與雜湊
    U->>B: 為已登錄產品準備新綁定與空目標
    U->>B: 預檢原始套件
    alt 歷史、內容、角色或雜湊不符
        B-->>U: 拒絕，目標沒有部分資料
    else 預檢通過
        U->>B: 在 A 在線時提交還原
        B->>B: 同一交易寫入、讀回核對並發布
        B-->>U: 從 B 再匯出
        U->>U: 核對 A 與 B 的 payload
        U->>A: 測試隔離來源，關閉 A 並移除測試原庫
        U->>B: 使用舊憑證
        B-->>U: 401
        U->>B: 使用新綁定續寫
        B-->>U: 第 56 版，原事件不變
    end
```

- **內容等價**　核對工作紀錄、快照、事件、回條、角色與附件位元組。瀏覽器表單另以整數 9007199254740993 驗證匯出和還原不丟失精度。歷史角色與新主機當前綁定分開。
- **競爭與失敗**　FT-X06 驗證兩個請求爭用同一個空目標，結果為 200 與 409。FT-X07 驗證交易中斷。篡改測試另確認拒絕後仍能使用原套件還原。
- **測試邊界**　移除來源資料庫只用於一次性測試，目的是排除暗中讀回原庫。這個情境沒有驗證全產品備份、雙向同步或匯出後新增事件的自動追補。

**規格**　[匯出與還原](../specs/local-records/portability/export-restore.spec.md) · [FT-X05 至 FT-X07](../specs/tests/local-records/portability.test-spec.md#ft-x05)

**驗證**　[雙主機與交易中斷](../../src/Tests/Acceptance/WorkRecords/gateway.mjs) · [原文與大整數](../../src/Tests/Acceptance/WorkRecords/record-forms.mjs) · [篡改與續寫](../../src/Tests/WorkRecords/WorkRecords.Tests/WorkRecordScenarios.Archive.cs)

<a id="sources"></a>

## 07　看到外部卡，是否已保存當時的原文？

**ExternalSources · SourceObservation × SourceArchive**

來源觀察只說明這批外部需求取得多少、何時取得。來源存檔另依固定資料集查閱工作，或由維護者獨立發布指定版本的副本。更新觀察不會自動保存原文。

```mermaid
flowchart TD
    O["SourceObservation · 有版本的產品觀察"] --> C["目錄顯示來源、涵蓋範圍及項目"]
    C --> P["工作流連結成功才保存選取快照"]
    F["SourceArchive · 唯讀固定目錄"] --> D["按資料集版本閱讀工作與文件"]
    M["replica.begin · 核對清單與雜湊"] --> K["replica.chunk.put · 暫存已驗證的原始分塊"]
    K --> A["replica.activate · 依清單重組檔案"]
    A --> Q{"大小、雜湊及預期 head 修訂都符合？"}
    Q -->|是| H["一次發布，推進 head 並保存回條"]
    Q -->|否| R["拒絕，現有已發布內容不變"]
    H --> V["可指定舊來源版本讀回當時內容"]
    V --> T["原文已核對，另顯示任務辨識是否完整"]
```

- **目錄的判讀**　外部卡以儲存庫和 Issue 的識別組合區分。只有完整觀察且清單為空才確認零筆。固定來源的下一步優先選交接，再依序選進行中任務、文件、其他任務。未解析的任務保留原始資料。
- **分開兩種版本**　來源版本指定不可變內容。head 修訂控制同一產品、來源與工作目前指向哪一版。同一修訂的兩次競爭發布最多一個成功。唯讀身分無法開始發布。
- **回覆遺失**　先用 replica.operation.get 查原回條，必要時按原操作識別和預期修訂重送。重用同一識別又改內容會衝突。讀者應取回全部分塊，再驗證檔案大小、雜湊與清單。

**規格**　[觀察與選卡](../specs/portfolio/product-board.spec.md) · [目錄查詢](../specs/source-catalog/queries/catalog.spec.md) · [副本發布](../specs/source-catalog/replica.spec.md)

**驗證**　[下一步優先序](../../src/Tests/ExternalSources/SourceArchive.Tests/FixedCatalogTests.cs) · [競爭與舊版原文](../../src/Tests/ExternalSources/SourceArchive.Tests/ReplicaRoundTripTests.cs) · [發布與回條](../../src/Tests/ExternalSources/Web/source-replica-client.test.mjs) · [瀏覽器讀回](../../src/Tests/Acceptance/SourceArchive/browser.mjs)

<a id="sprint-tasks"></a>

## 08　查閱 Sprint 看板、移動卡片與快速開 Task

預設以模擬資料試用。使用者另行啟用 Azure DevOps Server 後，才會走下圖的 HTTPS 呼叫。兩版桌面都能從「依父項」或「狀態看板」開啟同一張單。「本期無 Task」只涵蓋所選迭代。開始預覽後，兩個語言版本都必須核對其他迭代及已關閉的直接子項。GitHub Issues 與 Projects 是 .NET 版的唯讀功能。

完整桌面版從左側切換「AI 工作區」及「Sprint 看板」，各自保留分頁、篩選與已開啟的項目。Rust 窄視窗在頂端切換。看板的「資料來源」可切換 Azure DevOps 與本機產品，.NET 另提供唯讀 GitHub。選「本機產品」會使用 AI 工作區目前選取的產品。可依 Sprint、未排期、類型與關鍵字篩選，在狀態欄拖曳後確認轉換。從本機 User Story 新增 Task，先帶入父項的 Sprint，儲存前能改選。本機 Bug 維持獨立項目。AI 工作流可依清單或狀態查閱。篩選隱藏目前工作時也會隱藏它的提交操作。本機工作流仍由自己的命令推進，不會透過拖曳寫入外部系統。

按 Ctrl+F 搜尋清單，Ctrl+G 查單，F5 重新讀取。Area、指派人與類型使用下拉選單。點標題或編號讀取說明、重現步驟、驗收條件及分頁討論，再前往父項或直接子項。滑鼠上一頁、Alt+← 和瀏覽器返回鍵可循原路返回。快速開單預覽可以回編輯，未送出的修改經確認後才捨棄。

按住卡片的標題、握把或空白處就能拖曳。有 Task 的父卡也能整張拖，按住子卡則只移動那張 Task。浮動卡片跟著游標顯示類型、單號和標題，放開前可按 Esc 取消。Azure DevOps 另有「移動…」選單，可變更狀態、調整同層順序、變更父項或選擇另一個 Sprint。唯讀連線不能移動，實際寫入需逐次確認。排序沒有修訂鎖，無法確認排序欄位時不送出。結果不明時先到來源核對，勿直接重送。

「編輯範本」的表單與進階 JSON 共用一份草稿，儲存後才更新同版 CLI 使用的檔案。一次性的欄位調整留在開單畫面。使用者可從預覽返回編輯，修改後必須重新預覽。只有明確確認才送出，完成後逐列呈現結果。

```mermaid
sequenceDiagram
    participant U as 桌面或 wb-sprint
    participant Q as 開單用例
    participant L as 同版桌面與 CLI 的設定資料夾
    participant A as Azure DevOps Server
    opt 完整桌面選擇本機產品
        U->>U: 依目前產品及迭代篩選，預覽單張卡片
        alt 可轉換且確認
            U->>U: 透過原工作區提交，核對修訂與回條
        else 取消或不可轉換
            U->>U: 保留原卡片，不送出變更
        end
    end
    opt 桌面設定實際連線
        U->>A: 以集合網址和輸入的 PAT 列出可見專案
        U->>A: 選專案後測試讀取預設迭代
        A-->>U: 顯示可讀數量或錯誤，尚未儲存設定
    end
    opt 查看看板
        U->>U: 同一工作區可重用本次 PAT，清除或結束程序時失效
        opt 切換迭代來源
            U->>A: 以專案名稱解析 GUID 並列出團隊
        end
        U->>A: 查指定迭代或跨迭代的 Epic 和 Feature
        A-->>U: 批次回傳有權讀取的項目
        U->>U: 依 Area、指派人和類型篩選，可用單號查詳情
    end
    opt 桌面開啟工作項目
        U->>A: 讀工作項目與關聯，在本機轉成純文字
        U->>A: 另讀該單討論，每頁最多 20 則
        alt 讀取成功
            A-->>U: 留言與下一頁識別
        else 不支援或讀取失敗
            U->>U: 保留說明與關聯，可只重試討論
        end
    end
    opt 桌面移動單張卡片
        U->>U: 按住父卡或子卡拖曳，也可用選單，唯讀或取消即停止
        U->>L: 確認實際目標後取得本版寫入鎖
        U->>A: 重查工作項目與目標
        alt 改狀態、父項或迭代
            U->>A: validateOnly 驗證，通過後帶相同修訂測試更新
        else 調整同層順序
            U->>A: 重查迭代完整順序，確認前後項才送出排序
        end
        alt 寫入成功
            U->>A: 重新讀取看板
        else 過期、拒絕或結果不明
            U->>U: 停止，不自動重送，提示核對來源
        end
    end
    U->>Q: 預覽 Story 或 Bug 與範本欄位
    Q->>A: 查父項、直接子項與修訂
    Q-->>U: 列出新增、同名略過及待核對項
    U->>Q: 確認同一份內容
    Q->>L: 取得寫入鎖
    Q->>A: 重讀父項和子項
    alt 唯讀、過期或仍待核對
        Q-->>U: 拒絕開單
    else 比對相符
        Q->>A: 逐筆 validateOnly
        Q->>A: 再次核對父項修訂與所有直接子項
        loop 全部驗證通過才依序執行
            Q->>L: 標記待核對
            Q->>A: 建立子 Task
            alt 確認成功或明確拒絕
                Q->>L: 移除標記
            else 結果不明
                Q-->>U: 保留標記，停止後續開單
            end
        end
        Q-->>U: 已建立編號、略過、拒絕、未明與未送出項
    end
```

[桌面操作與待驗證清單](../guides/sprint-workspace.md)另列公司環境的核對步驟。建立 Task 時，任何一張遭拒也會停止後續寫入。讀回同名子項會略過，只有人工核對未建立後才解除未明限制。不同機器或其他工具的併發仍可能造成重複。詳見 [Rust 指南](../../src/Clients/WorkflowBoard.SprintCli.Rust/README.md)、[.NET 指南](../../src/Clients/WorkflowBoard.SprintCli/README.md)、[跨語言 CLI 案例](../../src/Tests/ExternalSources/sprint-azure.mjs)與 [Rust 失敗案例](../../src/Tests/ExternalSources/ExternalSources.Tests.Rust/support/connector.rs)。

<a id="framework-workspaces"></a>

## 09　離線看原始工作，另開練習區接手

使用者需要在來源不在線時查閱原文，也想親手試一次任務交接。兩個目的使用不同路徑，只有合成工作能在練習區改動。

```mermaid
sequenceDiagram
    participant U as 使用者
    participant W as wb-workspace
    participant F as Framework 本機來源
    participant S as 暫存工作區
    participant D as Rust 桌面
    U->>W: 選取來源與新目錄
    W->>F: 唯讀列舉原生工作與封存快照
    W-->>U: 各類數量與批次指紋
    U->>W: 指定已檢查的指紋
    W->>F: 核對範圍、修訂及文件分塊
    W->>S: 依工作保存完整清單、原檔與回條
    W->>F: 再次比對清單
    W->>S: 關閉寫入連線，以唯讀模式核對
    alt 來源有異動或副本驗證未通過
        W-->>U: 回報失敗，不公布目的地
    else 整批一致
        W-->>U: 公布獨立副本及檔案、解讀統計
        U->>D: 可離線依版本搜尋與開啟文件
        D-->>U: 顯示成果與不完整解讀，原始位元組可核對
    end
    U->>W: demo 選取另一個新目錄
    W-->>U: 合成產品、Sprint 與四項協作任務
    U->>D: 在練習區認領，關閉後重開
    D-->>U: 讀回新修訂，唯讀副本維持原樣
```

[批次核對與重驗](../guides/framework-workspaces.md) · [副本契約](../specs/source-catalog/replica.spec.md) · [可直接執行的 Windows 範例](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/WORKSPACES.md)

<a id="rust-recovery"></a>

## 同一桌面工作區，兩個視窗如何核對改名

兩窗看到同一產品的登錄修訂 1。以產品 ID 區分同名產品。甲輸入早診，乙保留晚診草稿。Web 操作由服務間金鑰及伺服器權限保護。下圖的桌面程序持有工作區排他鎖，在本機核對操作，無 HTTP 跳轉。

```mermaid
sequenceDiagram
  participant A as 甲窗
  participant B as 乙窗
  participant W as 桌面背景佇列
  participant R as ProductRegistry
  participant S as 桌面 SQLite
  A->>W: 改名早診，操作甲，預期 1
  W->>S: 先提交原意圖
  W->>R: 依原範圍送出
  R->>S: 同一交易保存早診、修訂 2 和成功回條
  alt 甲窗收到結果
    W-->>A: 顯示早診與修訂 2
    A->>W: 核對後清除待確認標記
    B->>W: 操作乙仍持修訂 1，改名晚診
    W->>S: 提交乙的原意圖
    W->>R: 依原範圍送出
    R->>S: 保存拒絕，產品仍為早診修訂 2
    W-->>B: 顯示最新值，保留晚診輸入
    B->>W: 核對拒絕，清除待確認標記
  else 甲窗未取得結果就關閉
    A->>W: 重開後以原識別查回
    W->>S: 比對範圍、請求及回條
    S-->>W: 原成功回條
    W-->>A: 確認原決定，不再推進修訂
    A->>W: 核對後清除待確認標記
  end
```

意圖若寫入失敗，業務操作不會開始。若提交業務前就中斷，重開查無回條時可選擇原樣重試。資料無法讀取時保留待確認狀態。已拒絕的原操作不能改內容重試，接受新修訂後再送是另一筆操作。切換產品時捨棄舊讀取，關窗不代表取消已排入的寫入。見 [DT 分項結果](rust-board.md#桌面分項證據)及[可執行視窗驗收](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/examples/registry_check.rs)。

在[受託模式](../guides/desktop-participants.md)下，關閉原視窗後須重新驗證身分。工作區只查回同一身分、工作與指派範圍內的意圖。授權到期或撤回後停止顯示內容，保留已送出的待確認請求，不能讓下一位接手者替上一位確認。

## 如何重跑

從 `src` 目錄依序執行 `npm run build` 與 `npm test`。前者建置前後端，後者包含 .NET、架構檢查與瀏覽器等驗收。每節連結指向規格或測試原始碼，輔助函式由對應的主腳本帶入。

這些情境以本機服務為範圍，未驗證 GitHub 即時同步、OAuth2 登入、可信的人類簽核或實際外部部署。

[Rust 兩個入口與驗收指令](../guides/rust-development.md) · [本機指南](../../src/README.md) · [情境與個別執行方式](../specs/tests/internal-mvp.md)
