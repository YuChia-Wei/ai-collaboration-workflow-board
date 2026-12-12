# Workflow Board · 從產品規劃到交付與接手

[離線圖解](board-journeys.html) · [系統架構](board-architecture.md) · [驗收索引](../specs/tests/internal-mvp.md)

用七個情境追蹤 Workflow Board 的操作。先看誰能改變哪份資料，再看衝突、斷線或切換主機時，讀者能從哪些證據判斷結果。

產品、待辦、工作、交付與來源各自管理修訂。下圖的版次只在指定對象內比較。例子與測試入口用來說明可驗證行為，執行結果以該次測試輸出為準。

1. [產品登錄](#registry)
2. [待辦與 Sprint](#backlog)
3. [建立與關聯工作](#links)
4. [一致的審閱快照](#review)
5. [交付與環境讀回](#delivery)
6. [工作紀錄雙主機切換](#cutover)
7. [來源觀察與不可變副本](#sources)

<a id="registry"></a>

## 01　改名後，兩個入口如何認得同一個產品？

**ProductPlanning · ProductRegistry**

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
- **為何保留回條**　稍後即使產品已再次改名，重送原操作仍可查回當次結果。要回答「現在叫什麼」，須重新查詢產品。
- **目錄讀取失敗**　首頁保留失敗產品與錯誤，標明統計只涵蓋成功讀取的產品。無關聯卡的工作也要計入工作總數。

**規格**　[產品登錄](../specs/local-board.spec.md) · [專案範圍](../specs/collaboration/queries/project-registry-and-scope.spec.md) · [產品總覽](../specs/portfolio/product-board.spec.md)

**驗證**　[共用產品修訂](../../src/Tests/WorkflowCollaboration.Tests/SqliteCollaborationTests.cs) · [並行改名與重開資料庫](../../src/Tests/BoardPlanning.Tests/ProductRegistry/ProductRegistrySqliteTests.cs) · [目錄操作](../../src/Tests/ProductRegistry/registry.mjs)

<a id="backlog"></a>

## 02　規劃週末停診，哪張卡要排入本期？

**ProductPlanning · ProductBacklog**

團隊要列出週末邊界，並追蹤「週日顯示為可預約」的錯誤。用父子關係表達工作分解，用 Bug 關聯指出受影響的成果，用 Sprint 表達這次要做哪一張卡。

```mermaid
flowchart TD
    E["Epic · 線上預約"] --> F["Feature · 挑選時段"]
    F --> S["User Story · 看到可約時段"]
    B["根層 Bug · 週日可預約"] -.->|影響| S
    S --> T["Task · 列出週末邊界"]
    T --> Q{"所選 Sprint 屬於本產品且已存在？"}
    Q -->|是| A["只將 Task 排入本期，Story 仍未排期"]
    Q -->|否| R["拒絕寫入，保留原本排期"]
```

根層 Bug「週日可預約」可指向這張 User Story，仍留在根層。預期是週日停診，實際卻能選取週日。

- **日曆邊界**　預設星期一起算兩週，含首尾共 14 天。每期可依產品節奏採 1 至 4 週，結束日為開始日加上 7 × 週數 − 1 天。改節奏只影響之後建立的期間。
- **編輯與排序**　省略 Sprint 保留排期，明確移出才清空。調整同層順序不會排期。直接在 Epic 下建立 Task，或使用舊待辦修訂移動卡片，都應被拒絕。
- **工作狀態**　卡片可以先獨立存在。待辦 Task 與工作流程內的任務各有歷程，關閉父卡也不會連帶關閉子卡、相關 Bug 或工作流程。

**規格**　[階層與節奏](../specs/portfolio/backlog/native-backlog.spec.md) · [階段轉換](../specs/portfolio/backlog/lifecycle-and-delivery.spec.md)

**驗證**　[合法父子型別](../../src/Tests/BoardPlanning.Tests/ProductBacklog/BacklogHierarchyTests.cs) · [跨年與閏年](../../src/Tests/BoardPlanning.Tests/ProductBacklog/BacklogSprintBoundaryTests.cs) · [往返父子卡](../../src/Tests/ProductBacklog/browser.mjs)

<a id="links"></a>

## 03　同時選兩張卡，回應遺失後怎麼辦？

**WorkflowCollaboration × ProductPlanning × Sources**

規劃者要讓同一個工作流程支援原生 Story 與一張外部觀察卡。送出時保留每張卡的完整來源身分與版本，避免兩個儲存庫的同號卡互相取代。

```mermaid
sequenceDiagram
    actor U as 規劃者
    participant W as React
    participant G as YARP
    participant A as 工作應用服務
    participant D as SQLite
    U->>W: 選兩張卡與工作目標
    W->>G: 建立工作，預期修訂 0
    G->>A: 轉送相同的操作與選取
    A->>D: 交易中核對工作及每張卡的版本
    alt 任一張版本已變
        D-->>A: 保存拒絕，沒有新增工作或部分連結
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
        W-->>U: 兩張卡都指向同一個新工作
    end
```

- **新增、補連、解除**　可先建立沒有卡的工作。補連及解除須使用目前工作修訂，選取不可為空。來源卡已被移除時，仍可用當初保存的版本解除，原始選取及關聯歷史繼續可查。
- **已知拒絕**　缺卡、重複連結或選取已過時會整批拒絕。原樣重送仍得到當次拒絕。要採用更新過的卡，先重新讀取，再用新的操作識別提交。外部卡以 Board 當下讀到的觀察為準。
- **結果不明**　回覆遺失、目標不一致或內容無法驗證時，禁止關閉詳情、換卡或另開寫入。保留原網址、識別、版本和請求原文，授權有效才重送。此頁的待確認請求只存在記憶體，重新載入可能遺失。

**規格**　[多卡與解除規則](../specs/portfolio/product-board.spec.md) · [規劃契約](../../src/BC-Contracts/Planning/README.md)

**驗證**　[協作瀏覽器入口](../../src/Tests/WorkflowCollaboration.Tests/browser.mjs) · [截斷回覆與重送比對](../../src/Tests/WorkflowCollaboration.Tests/planning-browser.mjs) · [交易與回條](../../src/Tests/WorkflowCollaboration.Tests/SqliteCollaborationTests.cs)

<a id="review"></a>

## 04　讀取途中有人解除關聯，還能審閱嗎？

**WorkflowCollaboration**

審閱者打開工作詳情時，規劃資料仍帶著舊卡，另一人剛好解除關聯。前端須先確認兩份回覆屬於同一份工作、同一次修訂，才可以把任務、證據和操作放進同一個畫面。

```mermaid
flowchart TD
    P["讀取規劃，第 1 版仍有卡"] --> U["另一人解除關聯，工作升至第 2 版"]
    U --> C["上下文讀到第 2 版"]
    C --> R["兩份資料不一致，重讀一次"]
    R --> Q{"完整 WorkflowRef 與工作修訂都相同？"}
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

**規格**　[工作詳情與草稿](../specs/collaboration/adapters/workflow-review.spec.md) · [上下文與分頁](../specs/collaboration/queries/workflow-context.spec.md)

**驗證**　[工作詳情入口](../../src/Tests/WorkflowCollaboration.Tests/browser.mjs) · [兩次競爭後停止](../../src/Tests/WorkflowCollaboration.Tests/planning-browser.mjs) · [跨修訂游標失效](../../src/Tests/WorkflowCollaboration.Tests/SqliteCollaborationTests.cs)

<a id="delivery"></a>

## 05　Story 已完成，客戶的環境是哪一版？

**Delivery × ProductPlanning**

同一張 Story 有三個獨立問題。團隊完成了什麼？指定對象確實收到什麼？某個環境最後讀到什麼？其中任一筆資料都不足以回答另外兩題。

```mermaid
flowchart TD
    P["同一張 Story"] --> W["待辦狀態與歷程"]
    W --> C["完成，只改待辦修訂"]
    P --> D["交付草案，列出範圍、產物及受領對象"]
    D --> E["核對政策和證據後，記錄實際交付"]
    P --> A["指定環境，記錄部署嘗試與範圍"]
    A -->|成功| T["待讀回"]
    T --> Q{"同環境讀回同一產物，成功嘗試包含這張卡？"}
    Q -->|是| Y["此環境已部署該成果"]
    Q -->|缺少對應讀回| N["保留最後確認版本與時間，標明目前未知"]
    A -->|失敗| F["留下失敗證據，重試另開一筆"]
```

- **交付範圍**　草案至少包含一項成果。逐項說明納入內容或延期原因。對某受領人顯示整張卡已交付，需要直接列入全項，不能從部分成果或子項推算。
- **獨立修訂**　環境、嘗試、讀回與交付共用交付修訂。測試另驗證草案提交後遺失回應，重載並恢復只出現一筆。此情境與從卡片建立工作時保留當頁請求分開驗證。
- **判讀時間**　較晚送達的舊讀回按觀察時間解讀。重試與回復各自保留識別和前次嘗試。Board 保存證據，實際執行部署和向外部環境取證仍在範圍外。

**規格**　[交付與讀回條件](../specs/portfolio/backlog/lifecycle-and-delivery.spec.md) · [規劃契約](../../src/BC-Contracts/Planning/README.md)

**驗證**　[產物、範圍與時間](../../src/Tests/Delivery.Tests/DeliveryEvidenceTests.cs) · [重載後恢復草案](../../src/Tests/Delivery.Tests/browser.mjs) · [三種狀態分開呈現](../../src/Tests/Board.Browser/core.mjs)

<a id="cutover"></a>

## 06　來源停用後，新主機能獨立續寫嗎？

**WorkRecords · FT-X05**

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

- **內容等價**　核對工作、快照、事件、回條、角色與附件位元組。瀏覽器表單另以整數 9007199254740993 驗證匯出和還原不丟失精度。歷史角色與新主機當前綁定分開。
- **競爭與失敗**　FT-X06 驗證兩個請求爭用同一個空目標，結果為 200 與 409。FT-X07 驗證交易中斷。篡改測試另確認拒絕後仍能使用原套件還原。
- **測試邊界**　移除來源資料庫只用於一次性測試，目的是排除暗中讀回原庫。這個情境沒有驗證全產品備份、雙向同步或匯出後新增事件的自動追補。

**規格**　[匯出與還原](../specs/local-records/portability/export-restore.spec.md) · [FT-X05 至 FT-X07](../specs/tests/local-records/portability.test-spec.md#ft-x05)

**驗證**　[雙主機與交易中斷](../../src/Tests/WorkRecords.Tests/gateway.mjs) · [原文與大整數](../../src/Tests/WorkRecords.Tests/record-forms.mjs) · [篡改與續寫](../../src/Tests/WorkRecords.Tests/WorkRecordScenarios.cs)

<a id="sources"></a>

## 07　看到外部卡，是否已保存當時的原文？

**Sources · SourceCatalog × SourceReplica**

目錄記錄 Board 看過什麼，副本保存某一來源版本的原始位元組。前者可以讓使用者選卡或找到下一步，後者需要另行接收、驗證與發布。更新觀察不會自動建立副本。

```mermaid
flowchart TD
    O["有版本的產品觀察"] --> C["目錄顯示來源、涵蓋範圍及項目"]
    C --> P["選卡時保存身分及來源版本"]
    M["replica.begin · 核對清單與雜湊"] --> K["replica.chunk.put · 暫存已驗證的原始分塊"]
    K --> A["replica.activate · 依清單重組檔案"]
    A --> Q{"大小、雜湊及預期 head 修訂都符合？"}
    Q -->|是| H["一次發布，推進 head 並保存回條"]
    Q -->|否| R["拒絕，現有已發布內容不變"]
    H --> V["可指定舊來源版本讀回當時內容"]
```

- **目錄的判讀**　外部卡以儲存庫和 Issue 的識別組合區分。只有完整觀察且清單為空才確認零筆。固定來源的下一步優先選交接，再依序選進行中任務、文件、其他任務。未解析的任務保留原始資料。
- **分開兩種版本**　來源版本指定不可變內容。head 修訂控制同一產品、來源與工作目前指向哪一版。同一修訂的兩次競爭發布最多一個成功。唯讀身分無法開始發布。
- **回覆遺失**　先用 replica.operation.get 查原回條，必要時按原操作識別和預期修訂重送。重用同一識別又改內容會衝突。讀者應取回全部分塊，再驗證檔案大小、雜湊與清單。

**規格**　[觀察與選卡](../specs/portfolio/product-board.spec.md) · [目錄查詢](../specs/source-catalog/queries/catalog.spec.md) · [副本發布](../specs/source-catalog/replica.spec.md)

**驗證**　[下一步優先序](../../src/Tests/SourceCatalog.Tests/FixedCatalogTests.cs) · [競爭與舊版原文](../../src/Tests/SourceReplica.Tests/ReplicaRoundTripTests.cs) · [發布與回條](../../src/Tests/SourceReplica.Tests/client.mjs) · [瀏覽器讀回](../../src/Tests/SourceReplica.Tests/browser.mjs)

## 如何重跑

從 `src` 目錄依序執行 `npm run build` 與 `npm test`。前者建置前後端，後者包含 .NET、架構檢查與瀏覽器等驗收。每節連結指向規格或測試原始碼，輔助函式由對應的主腳本帶入。

這些情境以本機服務為範圍，未驗證 GitHub 即時同步、OAuth2 登入、可信的人類簽核或實際外部部署。

[本機指南](../../src/README.md) · [情境與個別執行方式](../specs/tests/internal-mvp.md)
