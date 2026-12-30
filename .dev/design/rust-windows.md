# Rust 看板的 Windows x64 驗收

2026-12-30 在 Windows 11 Pro 上從原始碼建置並操作解壓版。[Cloud 交付](../guides/rust-development.md#cloud-交付範圍)的 Git 端點是 `feat/rust-board` 的 `e553780c`。歷史合併點 `e26359a`（本機整理前）保留 .NET 參考版與 Rust 兩個入口。以下 Windows 結果只涵蓋本機測試。Linux、Wine 和交叉編譯的結果另見[原始紀錄](rust-board.md)。

以下的套件大小、校驗值與效能數字對應當時的測試包。新版桌面操作和公司環境待驗證項目見[工作區檢查清單](../guides/sprint-workspace.md)。

## 先試外部 Sprint

在解壓目錄執行 `.\board-desktop.exe --sprints`。選「狀態看板」，找到「本期無 Task」的 #102 Bug，預覽兩筆 BE 工作，再按確認。由 `.\wb-sprint.exe show 102` 讀回實際編號與欄位。按相同範本再預覽時，兩筆都應略過。預設範本同時支援 User Story 和 Bug。詳見[使用指南](../../src/Clients/WorkflowBoard.SprintCli.Rust/README.md)。

- `board-desktop.exe` 可獨立開啟外部 Sprint，也可進入既有 Rust 工作區。`wb-sprint.exe` 給 AI 或命令列操作，讀同版設定與範本。兩者不需 .NET、Node、MCP 或 Web API 服務。
- Windows 的連線使用 WinHTTP 與 HTTPS。預設為合成資料，第一次公司測試宜先選唯讀。集合中的虛擬路徑照填，REST `api-version` 預設 `7.0`。PAT 預設留在同一個執行中工作區，回工作區再開看板會沿用，清除或結束程式時失效。跨程序的實際連線須由使用者選擇 Windows 認證管理員。更換主機、專案、版本或權限會重新要求輸入。詳見 [Microsoft 的 API 版本表](https://learn.microsoft.com/en-us/azure/devops/integrate/concepts/rest-api-versioning)及[工作項目建立契約](https://learn.microsoft.com/en-us/rest/api/azure/devops/wit/work-items/create)。
- 預覽會檢查其他迭代與已關閉的直接子項。計畫變更即停止。全批驗證後再核對一次才依序送出，失敗時列出已建立、略過、拒絕、未明及未送出。遠端無跨單交易，不同機器、程式版本或設定資料夾也沒有共同鎖。不可在多處同時送出同一組工作。
- `api\board-api.exe` 是獨立本機 API，供原有產品工作、HTTP 與 Gateway 驗收使用，不取得 Azure PAT。GitHub Issues 及 Projects 的唯讀功能保留在 [.NET 版](../../src/Clients/WorkflowBoard.SprintCli/README.md)。

## 環境與分項結果

本機為 Windows 11 Pro 10.0.26300、AMD Ryzen 9 3950X、NVIDIA GeForce RTX 2060，顯示驅動 32.0.16.1088，視窗 192 DPI（200%）。工具鏈為 Rust 1.101.0、`x86_64-pc-windows-msvc`、.NET SDK 11.0.101、.NET 10.0.16、Node 22.14.0 和 24.12.0、Edge 159.0.4402.78。測試目錄、資料庫、瀏覽器設定、建置與套件快取皆隔離在 RAM disk。沒有使用公司資料。

| 範圍 | 實際執行與判定 |
| --- | --- |
| Rust 原始碼 | `cargo fmt --all -- --check`、`cargo check --workspace --locked`、Clippy 全目標全功能並將警告視為錯誤、Release workspace 與桌面範例建置通過。Cargo 使用離線快取，從該程序 PATH 移除 Node 和 .NET。架構檢查為 19 個產品 crate、五組領域及五條獨立 Cargo 相依路徑。 |
| 核心及桌面 | `cargo test --workspace --locked` 共 260 項。另跑 `--no-default-features` 為 163 項。兩次各自零失敗、零忽略，含重疊案例。 |
| 直接 HTTP | 解壓後的 API 通過 PR-01～03、唯讀、交付提醒、3,047 組 .NET 對照，以及資料歸屬、交易中斷、版本升級和跨程序競爭。DT-09 分別通過兩版 API 及 .NET 與 Rust 桌面的雙向可攜紀錄交換。 |
| Gateway 與瀏覽器 | 直接傳入解壓後的 `board-api.exe`，通過 13 組可交換腳本、Rust 專屬 Gateway 和 MCP 測試。這些是既有看板的介面驗收。Sprint 與 Azure DevOps 全程不使用 MCP。 |
| 原生應用 | [原生範例](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/examples)驗證雙視窗、同名選取、過期修改保留、重開、DT-07 固定版本與解除、DT-11 七種操作。`viewport_lifetime --workspace 32` 完成 32 次循環，結束時回報 `session=1 ui=0 gl=0`。 |
| Windows UI Automation | [解壓版測試](../../src/Tests/Board/WorkflowBoard.Desktop.Tests.Rust/windows-native.ps1)在含中文和空格的獨立資料夾操作控制項。驗證無寫入預覽、#102 的兩筆開單、CLI 核對父項與欄位、重複攔截、PAT 輸入欄的隱碼屬性、取消不存設定、第二程序被鎖定、兩個原生視窗及關窗後重開。 |
| Sprint | [離線配接器](../../src/Tests/ExternalSources/ExternalSources.Tests.Rust/support/connector.rs)共 12 項，含真實 WinHTTP 控制代碼與請求安全選項設定，未送出網路請求。另有 [6 項畫面測試](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/tests/support/sprints.rs)與 [5 項解壓版 CLI 測試](../../src/Tests/ExternalSources/ExternalSources.Tests.Rust/sprint-cli.mjs)，包含[兩版共用案例](../../src/Tests/ExternalSources/sprint-azure.mjs)。 |
| .NET 基準 | 在 `src` 執行 `npm run build` 和 `npm test`，建置零警告、零錯誤。353 項 .NET 測試、59 項 Node 測試及 15 組參考版驗收通過。另用 Node 24 執行 50 項共用與 Rust 工具檢查，部分案例和前述重疊。 |
| 封裝 | [封裝器](../../src/Tooling/Desktop/rust-package.mjs)以 `--with-api` 建置。ZIP 14,276,443 bytes，SHA-256 為 `26a09e39fc737ca1b4b407400de12d29f58d776958c054570c4c3f4125dae6af`。重新解壓比對全部六個檔案。三個 PE 皆為 x64，直接匯入表沒有額外的 MSVC 執行階段。相依清單 239 項，`licenseReview` 無缺件。未簽章，正式散布仍需授權審查。 |

## Windows 上發現的差異

1. Cloud 基線在本機 32 個邏輯處理器的預設並行度下，8 項畫面案例在等待範例資料時逾時。同一測試檔限為四個測試執行緒後 68 項通過。整合後維持 `RUST_TEST_THREADS=4`、`CARGO_BUILD_JOBS=4`，未調高原斷言時限。Rust 開發和測試設定省略偵錯符號，停用增量建置。
2. Node 22 和 24 的原生 `realpath` 對本機 RAM disk 的一般執行檔回傳 `EISDIR`。啟動時改以 [Node 解析路徑及辨認實體檔](../../src/Tests/Conformance/api-target.mjs)。再次驗證不能將同一程式當成兩個比較對象。
3. 重啟後首筆撤權 POST 曾由 YARP 回 502。獨立重現 Windows 在尚有請求位元組時中斷連線。Rust 在核對 Gateway 身分後，對已拒絕且已知大小的小型內容限時丟棄，最多 64 KiB 和 250 ms，不解碼或執行。新[冷啟動測試](../../src/Tests/Board/WorkflowBoard.WebApi.Tests.Rust/gateway.mjs)及原撤權驗收均回 401。
4. 舊版曾在更換團隊後保留 PAT 與寫入勾選。本版連線僅選到專案，更換網址、集合、版本和權限會清空輸入及同意。看板切換迭代來源不改變連線。Win32 12002 逾時以離線替身重現，結果未明時保留待核對標記，後續任務不送出。

## Windows 資源與反應時間

### 單獨執行已封裝的 Sprint

在同一台機器上用 `ed4c471` 交付的解壓版跑三次，每次開新程序並使用不同的空設定目錄。計時從啟動 `board-desktop.exe --sprints` 到 Windows UI Automation 找到 #102 快速開單按鈕，包含控制項查找。各次均通過上列的預覽、開單、重新讀取、重複攔截和重啟操作。欄位中的工作集包含共享頁面，私用位元組為程序的私有認可記憶體，兩者不能相加。

| 第幾次 | 找到控制項 ms | 工作集 MiB | 私用 MiB | 閒置 2 秒後工作集 MiB | 開單後工作集 MiB | Sprint 尖峰工作集 MiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 901 | 99.9 | 120.2 | 99.9 | 108.3 | 108.3 |
| 2 | 793 | 100.0 | 120.8 | 100.0 | 108.1 | 108.2 |
| 3 | 719 | 99.9 | 120.1 | 99.9 | 107.6 | 108.0 |

三次閒置兩秒觀測的程序 CPU 計時器增量皆為 0 ms。這個短時間樣本的解析度有限，未測長時間閒置或電池耗用。另開完整工作區再加第二個視窗，量到同一程序的工作集中位數為 123.0 MiB。只處理外部工作時，可直接啟動 Sprint。

### 與 .NET 交替執行

[同機重跑步驟](../guides/rust-development.md#在實機重跑配對量測)使用 `783078e` 的工具、Node 24.12.0、.NET Release、Cargo 一般 Release 的 `board-api` 和開啟 `window` 功能的 `desktop-performance`。這組對照使用測試入口，與上面直接操作 ZIP 的量測分開。每個模式共四輪，每輪都跑兩個版本，輪流由 .NET 或 Rust 先執行。每輪每個受測操作暖機 5 次，再測 50 次。下表顯示啟動及工作集的四輪中位數，操作時間先算每輪 P95 再取中位數。

| 原生視窗 | 版本 | 啟動 ms | 初始工作集 MiB | 操作後 MiB | 尖峰 MiB | 切換產品 P95 ms | 篩選 P95 ms |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| [12 個產品各 8 項](rust-samples/windows-x64/window.json) | .NET | 1661.34 | 228.02 | 239.96 | 244.24 | 32.72 | 18.75 |
| 同上 | Rust | 352.82 | 97.78 | 109.23 | 109.24 | 6.70 | 1.85 |
| [2 個產品各 1,000 項](rust-samples/windows-x64/large-window.json) | .NET | 1643.26 | 228.36 | 263.05 | 291.34 | 60.08 | 21.74 |
| 同上 | Rust | 380.20 | 101.94 | 111.00 | 111.41 | 11.34 | 2.32 |

[不含畫面的工作區](rust-samples/windows-x64/workspace.json)使用 12 個產品各 8 項資料。.NET 與 Rust 的開啟時間分別為 93.87 和 6.51 ms，連續讀取結束時工作集為 58.84 和 13.41 MiB。本機 Rust 視窗啟動較快、占用記憶體較少，核心讀取、修改、重播三項 P95 則較慢。依上述順序，.NET 為 0.50、1.88、1.07 ms，Rust 為 2.38、7.27、5.39 ms。

| 本機 Web 路徑 | 版本 | 首頁 P95 ms | 搜尋 P95 ms | 更名競爭 P95 ms |
| --- | --- | ---: | ---: | ---: |
| [直接 HTTP](rust-samples/windows-x64/direct-http.json) | .NET | 5.68 | 9.83 | 170.75 |
| 同上 | Rust | 17.09 | 16.57 | 12.51 |
| [Gateway](rust-samples/windows-x64/gateway-http.json) | .NET | 7.15 | 11.92 | 182.45 |
| 同上 | Rust | 16.75 | 20.29 | 11.77 |

[Edge 頁面操作](rust-samples/windows-x64/browser.json)另計單次更名。首度進入首頁為 .NET 408.30、Rust 410.15 ms。往後首頁、搜尋與更名的 P95 分別為 .NET 98.60、68.45、50.60 ms，Rust 110.45、69.95、50.60 ms。Windows 的服務程序沒有 Linux `procfs` 計數，不能據此推斷服務的 CPU 和工作集。另存[目錄](rust-samples/windows-x64/directory.json)及[直接 HTTP](rust-samples/windows-x64/direct-allocations.json)各一輪記憶體配置探針，未混入延遲樣本。

在 `src` 可以重算單一模式，例如執行 `node Tests/Performance/pairs.mjs ../.dev/design/rust-samples/windows-x64/window.json`。每份檔案均已用同一工具重算並核對。測試採合成資料和 RAM disk，無法預測公司電腦、實體磁碟、網路或 Azure DevOps Server 的反應時間。

## 仍須另驗

沒有在無開發工具的全新主機測試、未操作實體 Microsoft 注音候選窗，也沒有人工聆聽 Narrator 或 NVDA。原生 UI Automation 的結果只代表控制項和動作。公司 Proxy、內部 CA、真實 PAT、Windows 認證管理員的實際寫入與刪除、公司流程必填欄位、真實 Azure 開單和遠端競爭尚未驗證。沒有在 macOS 執行，未啟動託管 CI。[Windows 工作流程](../../.github/workflows/rust.yml)以本機 actionlint 1.7.7 檢查通過。
