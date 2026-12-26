# Board 對 AICF 與 ArchPrecept 的實作回饋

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
