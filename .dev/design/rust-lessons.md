# 從 Rust 與 .NET 對照留下的開發經驗

維護時先看[應做的檢查](../standards/development.md#rust-開發與審查)。這裡說明哪些錯誤曾經看似合理、靠什麼證據才發現，以及換個專案後哪些前提可能失效。取材範圍為 Board 的 `9ab0f49` 至 [`e553780`](https://github.com/YuChia-Wei/ai-collaboration-workflow-board/commit/e553780c3ae3010cdeb6a8684765dda3c9b8ccde)。各次實驗的版本與結果見[原始紀錄](rust-board.md)和[量測樣本](rust-performance.md)。

## 哪些決定留在 Board

| 取捨 | 本次判斷 | 重新檢視的時機 |
| --- | --- | --- |
| 寫成開發規範 | 會反覆遇到、有明確觸發條件、能指出錯誤結果的檢查。例如替換後端、變更工作區的寫入流程、整理有量測引用的歷程 | 修改建置或驗收工具時，一併確認反例仍會因預期原因失敗 |
| 留作產品契約與決策 | [五組領域的寫入權](../specs/domain-map.md)、[登錄與待辦各自的修訂](../../src/BC-Contracts/Board/product-registry.md)、[來源觀察與固定版本](../design/decisions/external-sources.md)、Planner 與 ReadOnly、YARP、各庫識別及遷移順序 | 權限、交易邊界、資料交換方式或部署模式改變時，回原契約修訂 |
| 留作知識與案例 | 下面的反例、診斷方法、效能取捨。可重用的是排除錯誤的方法 | 換 GUI、資料庫、驅動、輸入法或工具鏈後，重做能區分兩種解釋的觀察 |
| 只保留歷史證據 | 某次的耗時、記憶體、crate 數、測試總數、提交筆數及平台缺口 | 既有交付數字不當成預算、覆蓋門檻或下個專案的目標。新結論附新樣本 |

抽掉產品前提後，建議回饋的[通用驗收條件、工程知識與 Rust 規則](../standards/framework-feedback.md#rust-對照實作給-aicf-的建議)另列，供上游討論。

## 先驗證測的是誰，再比較結果

**選擇後端。** npm 可能先取走 `--api`。若測試器把這次執行當作「未指定」，整輪綠燈仍可能只驗到參考版。[選擇器反例](../../src/Tests/Conformance/api-target.test.mjs)涵蓋參數被消耗、空白、重複、拼錯與含空白的路徑。直接用 Node 執行，確認輸出指向指定執行檔，[重啟](../../src/Tests/Conformance/ProductRegistry/run.mjs)也要沿用選擇和當次資料庫。未指定時保留原有 .NET 預設。

**決定要比什麼。** [PR-02](../specs/tests/product-registry-conformance.test-spec.md)允許任一方勝出，但勝者名稱必須來自那筆輸入。兩邊不必剛好由同一方贏。[分頁測試](../../src/Tests/Conformance/Board/route-values.mjs)曾因比較兩庫各自產生的游標而誤報。各自走到末頁，按已建立的資料核對順序、完整性、終點和錯誤頁長，才能同時排除漏頁與誤報。回條中的歷史版本則必須保留。[SI-02](../specs/tests/service-integration.test-spec.md#si-02)即使已看到 v3，仍應讀回當初選取的 v2。

**驗證測試有判別力。** 在隔離副本只把 PR-03 的預期修訂從 3 改成 4。[實測](rust-board.md#第一批實測)在讀回得到 3 時失敗。這能證明該欄位受到檢查，不能證明所有實作錯誤都會被發現。若情境需要阻斷資料庫寫入，沿用[各庫注入故障的轉接層](../../src/Tests/Conformance/Board/sqlite.mjs)，共用的是可觀察的失敗效果。

**差異要留下理由。** 固定回歸有 3,047 組相符的回應，另一批 [MCP 探索](rust-board.md#http-路徑與-mcp)仍有 8 項差異。7 項錯誤細節不同，1 項與直接向後端送外部 Origin 有關。後者須分開看直接 API 和經過 Gateway 的行為。不能只為讓比對歸零就放寬來源檢查或公開內部解析細節。

## 先問哪一步已經生效

產品登錄的相同名稱、操作範圍與原始請求分屬三件事。存入產品前會去除名稱首尾空白，但同一操作改送不同空白仍可能構成內容衝突。依[原請求與回條](../../src/Tests/ProductPlanning/ProductPlanning.Tests.Rust/tests/registry.rs)核對，不能用顯示文字當作身分或重送依據。

| 復原時的觀察 | 下一步 | 要排除的錯誤 |
| --- | --- | --- |
| 已保存意圖，查詢成功且沒有決定 | 核實當前權限與範圍，按契約原樣重送 | 換操作識別，或把畫面上的新值套回舊操作 |
| 有完整的原接受或業務拒絕 | 使用當時結果。改用新修訂另提請求時才是新操作 | 用最新狀態重算，讓原拒絕變成功 |
| 讀取失敗、回條與原命令矛盾，或依契約應有的事件遺失 | 保留待確認內容，回報無法核實 | 把錯誤當查無、內容衝突或確認完成 |
| 已取得決定，但清理意圖或更新畫面失敗 | 分開呈現寫入結果與尚未完成的步驟，重新核對 | 把讀回失敗當成寫入失敗，再做一次寫入 |

[桌面交付中斷測試](../../src/Tests/Board/WorkflowBoard.Desktop.Tests.Rust/tests/interruption.rs)分別在意圖落盤後、業務交易中、提交後終止程序。前兩種重開時都沒有已生效的交付，第三種先查到原回條。最後都只留下單次效果。這涵蓋程序中止，未驗證硬體斷電。

另一個容易漏掉的時點在**確認本身**。[移除意圖時讓回條消失](rust-board.md#確認時的交易邊界)曾使分兩次交易的流程誤報成功。現在[確認程式](../../src/Board/Composition/WorkflowBoard.Composition.Rust/src/desktop/decision.rs)在同一寫入交易內試刪並重新核對，失敗整筆回滾。這裡的三段持久化與 SQLite 實作屬於 Board。跨服務的產品須另外定義可恢復的一致性保證。

## 同一路徑或同一編號，可能已換了對象

- **資料庫。** 檔名與檔案編號都相同，仍可能發生[原地覆寫](rust-board.md#原地覆寫與版本遷移)。舊程序曾對替換的資料庫回覆 200。加入資料空間識別後，在真正交易內再核對，原程序回覆 503 並保留原檔。這只能攔下一部分意外替換，不能驗證整庫真偽。別把唯讀預檢當作交易快照，也別在執行期間還原。
- **編輯及拖曳。** 同名產品、相同卡片 ID、相同修訂，最容易讓錯誤操作通過一般檢查。曾經可以在另一個產品用 Ctrl+Z 取回前一份草稿，[跨窗放開拖曳](rust-board.md#dt-02-跨視窗拖曳)也讓第二產品修訂從 2 變 3。現在分窗保存[編輯歷史](rust-board.md#dt-02-編輯紀錄隔離)，拖曳綁定[窗格實例、產品、頁籤、修訂](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/src/planning/drag.rs)。同窗成功與跨窗拒絕都要驗。
- **關窗。** [背景工作](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/src/windows.rs)即使失去接收者也可能已寫入。[舊讀屏回呼](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/src/platform/reader.rs)則必須隨原視窗失效。前者靠保存意圖與查回決定復原，後者只持有原佇列的弱引用。兩者都叫「關窗」，需要的生命週期相反。

## 從使用者能觀察的地方驗證

| 看起來已通過 | 仍可能漏掉 | 再看哪裡 |
| --- | --- | --- |
| Cargo workspace 整體建置 | 單獨選 API 或停用 GUI 時，功能及相依不同 | [架構工具](../../src/Tooling/Architecture/rust.mjs)核對宣告及四組一般相依樹。[隔離建置](rust-board.md#dt-01-隔離建置與執行)另驗建置和啟動所需工具。內建 SQLite 仍要 C 建置工具 |
| 程序內已有兩份介面樹，X11 也有兩扇窗 | [AT-SPI 曾只能找到一個 frame](rust-board.md#linux-多視窗讀屏) | 在程序外操作副窗、核對焦點及關窗後的舊按鈕。Windows UI Automation 與 macOS VoiceOver 仍需各自實測 |
| 修改後讀到的名稱正確 | 組字 Enter 提早儲存，或按鍵在焦點轉換時被吃掉 | [輸入法與焦點](rust-board.md#dt-05-桌面輸入及無障礙介面)分開測取消、確定組字與提交，核對實際修訂和焦點 |

## 用反例限制效能結論

- [100 筆協作清單](rust-performance.md#名稱驗證與協作清單)將已有的列移入回覆，Rust 配置量由 264,847 降到 117,047 B/op，SQLite 峰值同為 174,888 bytes。值得保留的做法是先量出重複投影，再改所有權移交。不能由此要求移除所有 `clone` 或保證延遲同步下降。
- [重開副窗](rust-board.md#結束副窗後不保留舊編輯資料)曾每輪多留一筆配置，修正後 X11 工作區第 200～1,000 次在 681～682 筆之間。重啟整個應用的工作集仍有成長，Memcheck 仍有非零退出。空白視窗、實際工作區、配置器和 OS 資源要分開看。
- [配對樣本](rust-performance.md#樣本與判定)每輪 50 筆，最近秩 P99 就是最大值。分列直接 HTTP、Gateway、瀏覽器、工作區和視窗。整理提交時保留原始樣本及[同檔案樹對照](rust-performance.md#交付版規模與樣本版本)，避免把早期樣本報成交付版的效能。

## 重驗這些案例

以下從 `src/` 執行。2026-12-30 在 Linux x86_64，以 `e553780` 的產品程式、Rust 1.101.0 和 Node 24.22.3 複核。前三組合計 41 個 Rust 測試。最後一組有 20 個 Node 測試、4 組相依樹及直接 HTTP 的 4 項結果。這些是選定案例，沒有重跑[完整交付回歸](../guides/rust-development.md#linux-收尾回歸)、原生視窗或效能量測。

```sh
# 領域規則、傳輸格式及共用操作歷史
cargo test --locked -p product-planning --lib product_registry
cargo test --locked -p board-wire
cargo test --locked -p planning-tests --test registry
cargo test --locked -p collaboration-tests --test selection

# 實際 SQLite、工作區與程序中止
cargo test --locked -p desktop-tests --no-default-features --test selection --test receipts --test lifetime --test interruption
cargo test --locked -p board-desktop --no-default-features --lib pr_01_to_03

# 程序內事件，需要 GUI 功能，無需開啟 OS 視窗
cargo test --locked -p board-desktop --test interaction undo
cargo test --locked -p board-desktop --test navigation a_drag_released_in_another_products_window
cargo test --locked -p board-desktop --lib another_window_and_a_reopened_slot
cargo test --locked -p board-desktop --lib a_drag_cannot_follow

# 驗收工具與直接 HTTP。最後一行沿用已建置的 Linux Release API
node --test --test-isolation=none --test-reporter=spec Tests/Conformance/api-target.test.mjs Tooling/Architecture/rust.test.mjs Tests/Performance/pairs.test.mjs
node Tooling/Architecture/rust.mjs
node Tests/Conformance/ProductRegistry/run.mjs --api "$PWD/target/release/board-api"
```
