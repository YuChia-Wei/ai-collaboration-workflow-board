# 產品登錄的跨實作驗收

目的在確認桌面與 Web API 對同一段操作歷史作出相同決定。依據為 [SYS-01、SYS-08](../system.spec.md)、[產品登錄契約](../../../src/BC-Contracts/Board/product-registry.md)與 [DT-02～04](desktop.test-spec.md)。這組案例只驗其中列明的行為。Rust 的執行證據須由該版另行取得。

## 共用資料與操作順序

各執行器直接讀 [rename-recovery.json](../../../src/Tests/Conformance/ProductRegistry/rename-recovery.json) 的 `product-registry/rename-recovery/v1`。每次使用新的私人資料空間、可規劃身分及真實儲存。每個版本各用自己的空間，重開時沿用該次資料。以公開操作建立歷史，不匯入另一版本的資料庫。

### PR-01　同名產品與操作範圍

**Given**　空目錄、目標產品 `target` 和另外兩個產品 `peers`，三者 ID 不同。

**When**　以 `create` 建立目標，原樣重送，再只將名稱換成 `changedName` 並沿用操作 ID。另兩個產品先查同一操作，再分別用同一份 `create` 建立。

**Then**　建立回條的名稱與修訂符合 `expected.created`。重送取得原回條，換內容得到 `expected.payloadConflict`，不能改寫原決定。另兩個產品最初查無回條，建立後目錄恰有三個同名產品，各為修訂 1。後續每一步都要保留兩個同名產品的 ID、名稱與修訂。

### PR-02　競爭改名

**Given**　兩個不同操作各持目標的修訂 1，名稱與操作 ID 取自 `race`。

**When**　不等待第一個結果就送出第二個改名，等兩者都完成。

**Then**　兩者之一成功，另一個得到 `expected.race.conflict`。兩張回條各自對應原產品與原操作，修訂都符合 `expected.race.revision`（2）。成功者的產品名稱必須等於**該操作送出的名稱**，拒絕者無產品快照。讀回只見成功名稱。允許任一方勝出，不指定排程或以回條自證名稱。

### PR-03　丟失確認、重開與原樣重送

**Given**　保留 PR-01 的建立請求、PR-02 兩筆請求及其已核對的完整回條。

**When**　使用 `unconfirmed` 從修訂 2 再改名一次。提交後用戶端沒有可用的確認。重開同一份資料，先查原操作，再查回並重送上述建立和改名請求，包括原拒絕。

**Then**　首次查回就能確認 `expected.recovered`（週末門診，修訂 3）。三個產品共用操作 ID 的建立回條仍各屬原產品，維持修訂 1。原競爭的成功及拒絕仍是修訂 2。逐一核對產品、操作、接受與否、修訂、名稱或錯誤。每次重送後讀回三個產品，最新名稱與修訂均不再變動。桌面核對後應清空本次待確認項目。

## 入口與證據範圍

| 入口 | 額外觀察與限制 |
| --- | --- |
| [直接 HTTP](../../../src/Tests/Conformance/ProductRegistry/run.mjs) | [HTTP 案例](../../../src/Tests/Conformance/ProductRegistry/http.mjs)只透過產品登錄路徑操作。另核對無服務間金鑰時拒絕、空白或過長名稱、查無產品、分頁順序及無效游標。接受後放棄回條本文，停止並重啟後端。再以唯讀模式重開，重送已接受的改名和提出新改名都須為 403，原回條不變，新操作查無回條。 |
| [YARP 與 React](../../../src/Tests/Acceptance/ProductRegistry/registry.mjs) | 經 Gateway 執行 PR-01～03，再由 Playwright 操作 [FT-U05、FT-U06](board-web/browser.test-spec.md#ft-u05)。另驗收到錯誤目標的回覆時鎖定輸入、查回後不再寫入。 |
| [.NET 桌面工作區](../../../src/Tests/Board/WorkflowBoard.Desktop.Tests/Workspace/DesktopWorkspaceTests.Conformance.cs) | 從 DesktopWorkspace 執行，重開工作區。沿用[未確認狀態的準備方法](../../../src/Tests/Board/WorkflowBoard.Desktop.Tests/Workspace/DesktopWorkspaceTests.cs)，以故障留下原意圖，再由登錄服務提交相同命令。這只重現提交後待確認的狀態，程序斷電及交易中終止仍要另驗。 |
| [桌面視窗](../../../src/Tests/Board/WorkflowBoard.Desktop.Tests/DesktopJourneyTests.cs)與[工作區](../../../src/Tests/Board/WorkflowBoard.Desktop.Tests/Workspace/DesktopWorkspaceTests.cs) | Avalonia Headless 建立同名產品、切換後看不同待辦，另驗雙視窗衝突保留輸入。工作區以非空待辦與 Sprint 檢查改名未推進其他修訂，啟動另一個測試程序驗證排他開啟。實體鍵盤、讀屏、安裝包與完整 DT 驗收另計。 |
| [Rust 核心與 SQLite](../../../src/Tests/ProductPlanning/ProductPlanning.Tests.Rust/tests/registry.rs) | `cargo test -p planning-tests --test registry` 讀取同一份歷史，實際競爭、重新開庫、查回及重送。 |
| [Rust 桌面工作區](../../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/src/workspace.rs) | `cargo test -p board-desktop --no-default-features --lib pr_01_to_03` 驗證相同三段，經工作區先存意圖後提交，重開才確認。 |
| [Rust 桌面視窗](../../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/examples/registry_check.rs) | `cargo run -p board-desktop --example registry_check` 使用真實平台視窗及共用名稱與修訂。畫面建立的產品及操作使用新識別，依序送出兩筆持相同修訂的改名，檢查保留草稿、同名資料及重開。這一項另補 UI 行為，PR-02 的同時競爭由核心和工作區驗證。 |

## 核對執行器

在隔離副本中只把 `expected.recovered.revision` 從 3 改為 4，重新建置有嵌入資料的測試。PR-01、PR-02 應可完成，PR-03 必須在查回修訂處指出實際為 3。若整套通過，或只因找不到檔案、編譯失敗、未啟動服務、零個測試而結束，該反例沒有驗證判定能力。復原後用相同入口重跑。指令見[本機驗證](../../../src/README.md#跨實作驗收)。
