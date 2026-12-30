# Board 對 AICF 與 ArchPrecept 的實作回饋

## Rust 對照實作給 AICF 的建議

**2026-12-30，待討論，尚未送件。** 建議先補跨實作驗收指引，另提可選用的 Rust 知識包。已把[本專案的失敗案例與重驗指令](../design/rust-lessons.md)和可獨立傳遞的內容分開。下表每份草案都能單獨閱讀。

| 優先順序與草案 | 可從 Board 帶走什麼 | 建議歸屬及採用條件 |
| --- | --- | --- |
| 先提 [可替換實作的驗收](../design/aicf/conformance.md) | [指定後端](../../src/Tests/Conformance/api-target.test.mjs)、[不同游標引起的誤報](../design/rust-board.md#http-路徑與-mcp)、[歷史選取不能隨最新版改變](../specs/tests/service-integration.test-spec.md#si-02) | 在 `engineering-common` 既有測試交接補上條件，限於可選擇受測實作、主張等價或承諾復原的情境。先用借閱案例試讀，不要求新增測試平台 |
| 另提 [Rust 語言規則與工具建議](../design/aicf/rust.md) | [交易與閉包](../../src/ProductPlanning/DomainCore/ProductPlanning.Rust/src/product_registry/application.rs)、[查無與讀取失敗](../../src/ProductPlanning/Infrastructure/ProductPlanning.Sqlite.Rust/src/decision.rs)、[重複鍵與整數限制](../../src/BuildingBlocks/BoardWire.Rust/src/strict.rs)、[舊回呼](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/src/platform/reader.rs)、[平台呼叫的安全前提](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/src/platform/peer/windows.rs)及[功能相依](../../src/Tooling/Architecture/rust.mjs) | 建議選配 `rust`。依條件審查型別、所有權與安全前提。Cargo 指令是工具例子，專案決定功能矩陣及警告政策。先驗證最小範例與雙入口專案 |
| 按需引用 [驗證方法與證據限制](../design/aicf/evidence.md) | [中斷與復原](../design/rust-board.md#確認時的交易邊界)、[系統讀屏看到的視窗](../design/rust-board.md#linux-多視窗讀屏)、[配對量測](../design/rust-performance.md#樣本與判定)及[整理歷程後重現樣本](../design/rust-performance.md#交付版規模與樣本版本) | 共通知識的可選案例。只在相關題目引用對應小節。方法依儲存模型、平台或可觀測指標而定，無須升為所有專案的必經步驟 |

### 哪些內容已有歸屬

- **Board 保留。** [本地審查規範](development.md#rust-開發與審查)、領域修訂、回條鍵、權限、三段持久化、SQLite 結構、`.Rust` 路徑、`--api` 參數與 GUI 選型皆有產品前提。實際效能、已知差異及未驗平台保留在專案紀錄，不據此選定通用框架或效能門檻。
- **AICF 沿用。** [測試交接](../../.ai/core/knowledge/engineering-common/references/TEST-DESIGN-HANDOFF-CONTRACT.md)和[自動化指引](../../.ai/core/knowledge/engineering-common/bdd/automation.md)已要求獨立預期、真實入口及執行證據，並處理零測試。[#646](https://github.com/YuChia-Wei/ai-collaboration-framework/issues/646) 已區分終點與操作序列。[#687](https://github.com/YuChia-Wei/ai-collaboration-framework/issues/687) 和[變異指引](../../.ai/core/knowledge/engineering-common/references/mutation-testing.md)已示範用一個錯誤檢驗斷言。這次建議補上如何在切換實作後核實受測對象、判斷容許差異，並在 Rust 展示可編譯但行為錯誤的改寫。
- **暫不升格。** 共用核心不意味每個領域都要拆 crate。`clone` 有時用來保留提交當下的輸入，未量測前不全面禁止。跨平台編譯、Linux 視窗或相容層測試都不能決定目標 OS 的驗收結果。單次 Cloud 失敗與特定工具版本問題不列成語言規則。

### 比對依據與限制

Board [安裝版](../../FRAMEWORK-INSTALLATION.md)為 v0.25.3，選配 `engineering-common@0.4.6` 與 `dotnet@0.3.15`，沒有設定 bindings。對照 [AICF 來源快照](https://github.com/YuChia-Wei/ai-collaboration-framework/tree/618ad8e43a9dd2e119e997df6ddd115e1bb5a686)的[套件清單](https://github.com/YuChia-Wei/ai-collaboration-framework/blob/618ad8e43a9dd2e119e997df6ddd115e1bb5a686/docs/knowledge-packages.md)，另列 `problem-frames`，未列 Rust。核對共通知識的 README、上述三份指引、[資源歸屬](../../.ai/core/knowledge/engineering-common/references/CONTEXT-RESOURCE-OWNERSHIP.md)和[規則識別](../../.ai/core/knowledge/engineering-common/references/ENGINEERING-IDENTITY-CONTRACT.md)，六份的 Git blob 均與本地安裝版一致。比對範圍限於這些文件與相關議題，未涵蓋所有分支或尚未發布的設計。

在 `.dev/design/aicf/` 使用 Rust 1.101.0 執行 `rustdoc --edition 2024 --test rust.md`，三例通過。在三份暫存副本各改一處，三次都只有原定案例失敗。查詢錯誤被轉成 `RetryOriginal`、文字被算為 7 而非 3、額外的強引用使舊回呼仍可取得物件。原稿重跑三例通過。

另以三個暫存函式庫重現 [Cargo 功能合併](../design/aicf/rust.md#可重現的-feature-合併反例)對獨立建置的影響。工作區兩個測試都通過，缺少宣告的成員單獨檢查得到 E0425，補入宣告後兩種方式均通過。這些例子驗證 Rust 行為，未驗證上游安裝、規則採用或平台回呼。借閱案例供說明驗收判準，沒有另行開發借閱服務。

### 建議傳遞方式

1. **先以需求討論。** 送件前重查上游套件與未結議題。若已有同一需求，補具體反例及驗收差異。若沒有，建議將前兩份草案分別作為 GitHub Issue 的標題與本文。共通驗收可先討論，Rust 套件可以獨立評估，不必綁在一起交付。
2. **控制傳遞內容。** 依[上游公開內容政策](https://github.com/YuChia-Wei/ai-collaboration-framework/blob/618ad8e43a9dd2e119e997df6ddd115e1bb5a686/.dev/standards/PUBLIC-REQUIREMENT-CONTENT-POLICY.md)只帶問題、使用情境、預期、反例、限制及必要的公開來源。第三份按需摘錄。無需傳整份 Board 工作紀錄、對話、授權過程、環境路徑或測試資料庫。
3. **保留選擇權。** 若尚不適合開公開議題，可先交付三份 Markdown 供離線審閱。待上游決定範圍，才評估在 AICF `src/knowledge/` 補資源、相依、選配說明與驗收。由上游分配規則識別，不手改下游安裝產物。後續分開記錄討論結果、上游版本與 Board 實際回驗。

從已包含草案的 Board 提交匯出時，在 repository 根目錄執行下列指令。輸出位置可自行指定，請使用新檔名。壓縮檔只含三份草案。

```sh
git archive --format=zip --output=../aicf-review.zip HEAD:.dev/design/aicf
```

## AICF 0.24.2 下游 Git 政策

發行標籤 v0.24.2 的來源為 `f9fe9f5a1ae39e7f0192f98f2b38394737b7e129`。Framework 自身的 [.dev/standards/GIT-COMMIT-POLICY.yaml](https://github.com/YuChia-Wei/ai-collaboration-framework/blob/v0.24.2/.dev/standards/GIT-COMMIT-POLICY.yaml) 及 `tools/maintenance/validate-git-commits.py` 定義了完整訊息及驗證。下游 [初始化範本](../../.ai/core/skills/ai-context-init/templates/public-root/AGENTS.md) 只要求遵循既有政策。[.NET 工具指引](../../.ai/core/knowledge/dotnet/tooling/development-tools.md) 也把政策歸給目標端。未設定政策的新專案無法從選用的技能得知預設格式、執行者署名或驗證方式。

建議讓下游能選用有版本的 Git policy 與同版驗證器。初始化、升級及提交前都應說明政策來自專案、套件或未設定，並讓既有專案自行決定採用起點。驗收應包含全新安裝、已有政策、選擇不採用、非預設分支、部分紀錄缺少模型資訊及採用前舊歷程。Board 的[規範](git.md)與[檢查程式](../../src/Tooling/Git/commits.mjs) 可作為下游案例。

## 協調、測試設計與交付

- 從業務事實與修訂開始，再決定編譯邊界。要求說明同一程序集內如何限制交叉依賴，以及維持分開的成本。以實際寫入點核對領域地圖。
- 多代理工作先指定共享 solution、套件、組裝入口與驗收腳本的整合者。每個提交都要檢查所引用路徑確實存在於該提交內。只看最後一個 checkout 會漏掉遺失的專案及未加入 Git 的測試檔。
- 測試設計應指出真實入口及先後順序。直接送出 HTTP 命令無法證明表單能建立相同資料。先停機再匯入也無法證明先還原再切換。保留失敗條件、拒絕後狀態及重送的獨立判定依據。見[驗收對照](../specs/tests/internal-mvp.md)。
- 變更可攜性驗收時應分開處理原子發布的保證與檔案機制。共享儲存下 FT-X06、FT-X07 驗證 namespace 首次發布的競爭與交易中斷。FT-X05 仍需不同實體庫與真正的來源停機。全站資料搬遷另有範圍。

## AICF 0.25.x 的 Web 設計與審查

[0.25.0 加入的設計與審查技能](https://github.com/YuChia-Wei/ai-collaboration-framework/pull/695)需要明確選用。Board 首次升級保留既有選配，之後才以 [0.25.1 同版加裝](../../FRAMEWORK-INSTALLATION.md)取得入口。若找不到技能，先比對專案選配、lock 與執行環境的入口。此例沒有發現安裝器漏裝。

依[在地審查方式](development.md#web-介面設計與審查)重看 [FT-U06](../specs/tests/board-web/browser.test-spec.md#ft-u06)，原測試已有取消捨棄與改名復原，仍缺搜尋關閉後的焦點及選字跨界的證據。[產品登錄案例](../../src/Tests/Acceptance/ProductRegistry/registry.mjs)從瀏覽器操作，服務接受改名後才替換第一次回覆。核對原操作時觀察到一次寫入和一次查回，重開後修訂只增加一次。

在隔離副本分別讓搜尋關閉後失焦、遮罩只判斷放開位置、改名略過回條查詢直接重送。從 `src/` 執行 `node Tests/Acceptance/ProductRegistry/registry.mjs`，三次都在對應檢查失敗，還原後通過。只看最終修訂會漏掉已被服務去重的多餘寫入。此例沿用[既有測試設計與實作分工](https://github.com/YuChia-Wei/ai-collaboration-framework/pull/696)，未驗證真實觸控裝置、讀屏提示或使用者是否理解提示。

## ArchPrecept 0.2.0

將兩個獨立儲存介面各自宣告為同一專案的 `Role name="repository"` 可重現 APDDD0001 Duplicate entry。Board 當時使用單一明確標記介面，並保留每個具體介面的 Expected。建議文件示範此模式，或支援同角色多個明確識別型別及重複映射檢查，以避免因分析工具需要而引入純標記。

APDDD0002 可用於檢查載入狀態及辨識數量。建議分列已載入、已辨識、規則已評估、規則無適用對象四種訊息，顯示各條規則所涵蓋的型別及跳過原因。Board 的[架構檢查](../../src/Tooling/Architecture/check.mjs) 另檢查實際參考與明文寫入，無法涵蓋動態 SQL 或所有生成碼。[獨立樣本](../../src/Tooling/Architecture/probe.mjs) 用 DateTimeOffset 成功、TimeProvider 觸發 APDDD1031 的對照確認單一規則有效。沒有角色的入口、工具或測試需分別判讀。

## ArchPrecept 0.3.0 回驗

先只更新版本，保留原映射建置，再依[架構驗收](../specs/tests/architecture/dependencies.test-spec.md#編譯與機械檢查)移除兩個標記並直接映射四個介面。ProductPlanning 與當時的 Sources（現為 [ExternalSources](../design/decisions/external-sources.md)）兩個 Applications 專案的 `repository` 辨識數各從 3 回到 2，四個預期契約都保留，未再出現 APDDD0001。方案以外若有程式引用已移除的公開標記，需改用所屬模組的介面。

用同一版報告工具比對兩版編譯的 SARIF。0.2.0 的 APDDD1031 只見 9 個適用型別，執行情形未知。0.3.0 在 7 個型別上記錄 87 次方法檢查，Item 和 Sprint 沒有適用方法。這是本次建置的觀察值。Board [檢查程式](../../src/Tooling/Architecture/rules.mjs)依每個預期型別的證據判定，不固定方法總數，也不將其他規則的 `unknown` 計為通過。
