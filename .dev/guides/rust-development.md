# Rust Web API 與原生桌面開發交接

以兩組對照回答實作差異。第一組是 .NET Web API 與 Rust Web API，第二組是 .NET 桌面與純 Rust 原生桌面。先核對相同業務結果，再量測成本。從 `origin/main` 的 `9ab0f499420a43cc6f1961621da4e142cbc00a84` 建立 `feat/rust-board`。兩個 Rust 入口已可獨立建置，.NET 基準仍保留。見[建置、啟動及封裝](../../src/README.md#rust-對照版)、[設計和分項結果](../design/rust-board.md)與 [CI](../../.github/workflows/rust.yml)。

後續維護請從 [Rust 開發與審查](../standards/development.md#rust-開發與審查)選擇檢查項目。[開發經驗](../design/rust-lessons.md)列出哪些錯誤曾通過表面檢查，以及要看哪一層才分辨得出來。

## 交付狀態與實機接手

Windows 已從 `feat/rust-board` 的 `e553780c` 接手，完成本機 MSVC 建置、解壓實測和 Azure Sprint 的離線驗證。請先看 [Windows 驗收紀錄](../design/rust-windows.md)和 [Sprint 使用指南](../../src/Clients/WorkflowBoard.SprintCli.Rust/README.md)。下方的 Cloud 與 Linux 數字保留原版本範圍。

### 從 P0 接手

P0 的整合基準是 [`a9b566c`](https://github.com/YuChia-Wei/ai-collaboration-workflow-board/commit/a9b566c9626bfe7e31219bb7e055c07301f1a43f)。它包含 Rust Web API、原生桌面與 Windows Azure Sprint。這個版本的 [Rust CI](https://github.com/YuChia-Wei/ai-collaboration-workflow-board/actions/runs/52898176359) 和 [.NET CI](https://github.com/YuChia-Wei/ai-collaboration-workflow-board/actions/runs/52898176541) 均已通過。macOS 工作涵蓋編譯、測試及套件結構，仍須在實機檢查視窗。Cloud 原分支的本專案知識已整理為 [Rust 開發與審查](../standards/development.md#rust-開發與審查)，[給 AICF 的回饋](../standards/framework-feedback.md#rust-對照實作給-aicf-的建議)保留為提案。

P1 的 [Framework 唯讀副本與可操作練習區](framework-workspaces.md) 已由 #29 合入 main（`7d82f7f`）。接手時從最新的 `origin/main` 建立工作分支並記下 `git rev-parse HEAD`。[Apple Silicon 實機驗收](../design/rust-macos.md)列出 #30 的測試版本、重跑步驟和未驗項目。若只驗證 P0，使用上述基準。下方 Cloud 交付識別與數字僅對應當時版本。

### Cloud 交付範圍

本輪產品內容位於 `356162d4ff473f5dcfb1d1084ff2f8054fb65ef4`。後續提交整理交接資料。保留 .NET 入口、原有預設行為與 CI。Rust 的兩個入口皆以 SQLite 獨立運作，桌面不開 HTTP，API 不需要 GUI。YARP、React、CLI 和 MCP 用戶端仍由現有專案提供。Rust 主機直接處理業務及 MCP 請求。[領域及桌面實測](../design/rust-board.md)列出交易、回條與恢復的判定邊界。

| 功能 | .NET 對照 | Rust 入口與證據 |
| --- | --- | --- |
| 產品建立、同名選取、競爭改名、待確認與重送 | Web API、Avalonia | 直接 HTTP、原生雙窗及工作區讀取同一份 [PR-01～03](../specs/tests/product-registry-conformance.test-spec.md) |
| 待辦、階層、狀態、Sprint、行事曆、歷史 | Web API、React、Avalonia 依各自支援範圍 | 共用核心，Web 及桌面皆可操作。另驗證排程重排、拖曳與鍵盤操作 |
| 來源觀察、固定版本、工作流與任務交接 | API、YARP、CLI 與 MCP | 共用 [SI-01～03](../specs/tests/service-integration.test-spec.md)，桌面由同程序入口確認固定版本與解除關聯 |
| 交付、部署及環境讀回 | API、React | Web 契約與原生表單，含未結案提醒及重試 |
| 人工與可攜工作紀錄、文件 | API、原有客戶端 | API、桌面、授權交接與雙向封裝交換。資料庫本身不互通 |
| 本機安裝 | Avalonia 為基準 | egui 自繪控制項、winit 原生視窗及系統選檔。Linux 測過解壓、排他及復原，兩個目標桌面平台留待實機 |

### Linux 收尾回歸

2026-12-29，Debian 13 x86_64。在 `src/` 執行。各列有重疊，請勿加總為獨立案例。下列計數只列成功探索的案例。所有列均為零失敗，測試框架沒有忽略或跳過案例。未執行的實機及遠端 CI 在表後另外列出。

| 入口 | 通過結果 |
| --- | --- |
| [Cargo 品質指令](../../src/README.md#分開編譯與驗證) | fmt、check、Clippy、workspace 測試 243 項、Release 建置，全功能 Release Clippy 亦通過 |
| `cargo test --locked --workspace --no-default-features` | 153 項，含真實 SQLite、程序中斷、工作區與共用資料 |
| Rust 架構及量測、封裝、啟動工具 | 17 個產品 crate、4 組依賴樹，Node 44 項。actionlint 通過 |
| [直接及跨實作 HTTP](../../src/README.md#跨實作驗收) | PR 3 項、唯讀 1 項、3,047 組 HTTP 回應、交付提醒 25 個檢查點 |
| [兩個資料庫各自驗證](../../src/README.md#兩個資料庫各自驗證) | 4 個交換方向、9 組儲存保護含 32 次雙程序競爭 |
| 指定 `target/release/board-api` | 登錄瀏覽器驗收單獨通過。原始套件 13/13，含 SI 3/3。另跑 Rust 的 MCP HTTP、Gateway 兩支均通過 |
| `npm run build`、`npm test` | .NET 320 項、Node 53 項、原始驗收 15/15，含兩支依賴 .NET 結構的腳本。原有架構規則通過 |
| [原生桌面](../../src/README.md#rust-原生桌面) | Xvfb 4 支範例共 10 項結果。Weston 5 支程式共 47 個視窗。另驗隔離環境的直接 API 及桌面重開，Linux ZIP 以離線模式通過 |

Cargo 驗證期間從 PATH 移除 .NET 與 Node，使用已快取的套件。為節省磁碟，開發和測試設定 `CARGO_PROFILE_DEV_DEBUG=0`、`CARGO_PROFILE_TEST_DEBUG=0`、`CARGO_INCREMENTAL=0`。Release 使用正常設定。Linux 成績只代表該環境。主機上的 `npm test` 仍使用 .NET。機器沒有 Windows 或 macOS 的原生工作階段，兩者各 0 次實機驗收，未執行託管 CI、正式簽章或發佈。

### 兩個平台的實機清單

先安裝[目標平台所需工具](../../src/README.md#rust-對照版)。在 `src/` 以預設原生工具鏈執行下列命令，記錄 `rustc -vV` 的 host。Windows x64 應是 `x86_64-pc-windows-msvc`，Apple Silicon 應是 `aarch64-apple-darwin`。使用新的本機測試目錄，避免同步磁碟。命令中只有 Node 驗收、封裝、瀏覽器及配對量測額外需要 Node，產品執行不使用 Node。

```sh
rustc -vV
cargo fmt --all -- --check
cargo check --locked --workspace
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --workspace --no-default-features
cargo test --locked --workspace
cargo build --locked --workspace --release
cargo run --locked --release -p board-desktop --example window_check
cargo run --locked --release -p board-desktop --example registry_check
cargo run --locked --release -p desktop-tests --features native --example selection_window
cargo run --locked --release -p board-desktop --example usage_check
cargo run --locked --release -p board-desktop --example viewport_lifetime -- --workspace 32
```

**Windows x64**。使用具有 MSVC C++ 桌面工具與 Windows SDK 的原生終端，以下為 PowerShell 7。每次測試建立新目錄，另記下 `$run`，以同一路徑測試重開。

```powershell
$run = Join-Path $env:TEMP ("board-" + [guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $run | Out-Null
$api = (Resolve-Path .\target\release\board-api.exe).Path
node Tests/Conformance/ProductRegistry/run.mjs --api $api
.\target\release\board-desktop.exe --data-dir "$run\work"
node Tooling/Desktop/rust-package.mjs --output "$run\pkg" --with-api
$pkg = "WorkflowBoard-Rust-x86_64-pc-windows-msvc"
Expand-Archive "$run\pkg\$pkg.zip" "$run\unpacked"
$root = Join-Path "$run\unpacked" $pkg
$env:BOARD_TEST_SPRINT_EXE = "$root\wb-sprint.exe"
node --test Tests/ExternalSources/ExternalSources.Tests.Rust/sprint-cli.mjs
node Tests/Conformance/ProductRegistry/run.mjs --api "$root\api\board-api.exe"
.\Tests\Board\WorkflowBoard.Desktop.Tests.Rust\windows-native.ps1 -Package $root -Scratch $run
& "$root\board-desktop.exe" --data-dir "$run\unpacked-work"
```

**macOS Apple Silicon**。在原生 ARM64 終端及 Xcode Command Line Tools 環境執行。確認應用程式結構與權限後，另以 Finder 驗證啟動和結束。

```sh
run="$(mktemp -d)"
api="$PWD/target/release/board-api"
node Tests/Conformance/ProductRegistry/run.mjs --api "$api"
./target/release/board-desktop --data-dir "$run/work"
node Tooling/Desktop/rust-package.mjs --output "$run/pkg"
ditto -x -k "$run/pkg/WorkflowBoard-Rust-aarch64-apple-darwin.zip" "$run/unpacked"
app="$run/unpacked/Workflow Board Rust.app/Contents"
plutil -lint "$app/Info.plist"
lipo "$app/MacOS/board-desktop" -verify_arch arm64
"$app/MacOS/board-desktop" --data-dir "$run/unpacked-work"
```

以上產生的 ZIP 僅供測試。檢查 `LICENSE`、`THIRD-PARTY.txt`、輸出摘要及 `licenseReview`，正式散布另需授權審查、簽章與平台檢查。遇到系統保護擋下時記錄原因及簽章狀態，不關閉保護。

1. 依 [DT-01～11](../specs/tests/desktop.test-spec.md) 分平台記錄版本、顯示縮放、圖形驅動與輸入法。關閉所有後端，在測試工作區建立兩個同名產品，依短識別選取，按 Ctrl 或 ⌘ + Shift + N 另開視窗。驗證第二個程序無法同時開相同工作區。
2. 兩窗操作同一修訂。先儲存一窗，另一窗應保留草稿與衝突。重開只能有一次成功的改名。另檢查未確認重送、休眠返回、交接、檔案選擇、備份復原及舊格式拒絕。
3. 用微軟注音和 macOS 注音分別取消與完成「你好」，確認候選窗跟隨文字欄位，組字 Enter 不得提早提交。Windows 用朗讀程式或 NVDA，macOS 用 VoiceOver。確認第一個焦點、兩窗名稱、按鈕、錯誤只讀一次、關窗後不再接受原按鈕操作。詳見[目前讀屏限制](../design/rust-board.md#windows-與-macos-副窗的讀屏介面)。
4. 在已準備 .NET 及 React 的環境，以 `node Tests/Acceptance/run.mjs --api "$api"` 檢查第一個目標訊息，確認為指定的 Rust 執行檔。啟動、金鑰與資料庫隔離見[直接 HTTP](../../src/README.md#rust-web-api)。再依[比較方式](#比較時保留的證據)在同機量測。

## 如何重跑開發順序

1. 讀 [SYS-01、SYS-08](../specs/system.spec.md)、[登錄契約](../../src/BC-Contracts/Board/product-registry.md)及 [PR-01～03](../specs/tests/product-registry-conformance.test-spec.md)。固定起始提交與[共同資料](../../src/Tests/Conformance/ProductRegistry/rename-recovery.json)，讓 Rust 測試直接載入同一份 JSON。若開發環境沒有 .NET，仍可用 Node 與 Rust 後端執行直接 HTTP 驗收。
2. 先完成 ProductRegistry 的 Rust 業務規則、應用操作及真實本機持久化。從空白資料實際建立、競爭、提交、重開與重送。核對原始回條、錯誤、各產品狀態和修訂。遇到資料或契約疑義時保留失敗和重現步驟，分開處理契約修訂。避免用目前輸出重寫預期，或把整份測試資料讀進產品當成固定答案。
3. 讓 Rust Web API 與桌面直接使用同一套 Rust 業務核心，各自建立資料空間。保留 .NET 作為獨立對照。先前評估的 [.NET 呼叫 Rust](../design/decisions/shared-rust-domain.md)、遠端資料庫與同步可另行比較。在確認這兩組基準前，維持 .NET 既有業務路徑。
4. 各入口通過第一批後，再加入[雙來源選取與復原](../specs/tests/service-integration.test-spec.md)。共用 [selection-recovery.json](../../src/BC-Contracts/Planning/selection-recovery.json)。Web 逐步補齊 HTTP、CLI 與 MCP 路徑，桌面依 [DT-07](../specs/tests/desktop.test-spec.md#第二階段與完整產品)檢查相同業務結果。

## 程式碼位置

沿用 [Board 的領域分工](../specs/domain-map.md)。在各自負責的 `src/` 子目錄以 `.Rust` 後綴區分，以下為目前對應位置。

| 責任 | 路徑範例 |
| --- | --- |
| Rust workspace、共用版本與鎖定檔 | `src/Cargo.toml`、`src/Cargo.lock` |
| 產品登錄與待辦 | `src/ProductPlanning/DomainCore/ProductPlanning.Rust/` |
| 本機資料存取 | `src/ProductPlanning/Infrastructure/ProductPlanning.Sqlite.Rust/` |
| 跨領域交易組裝 | `src/Board/Composition/WorkflowBoard.Composition.Rust/` |
| HTTP 主機及原生桌面入口 | `src/Board/Presentation/WorkflowBoard.WebApi.Rust/`、`src/Board/Presentation/WorkflowBoard.Desktop.Rust/` |
| Windows Sprint、Azure REST 與 CLI | `src/ExternalSources/Infrastructure/SprintSources.Rust/`、`src/Clients/WorkflowBoard.SprintCli.Rust/`。兩個語言版本共用 `src/BC-Contracts/Sprints/templates.json`，各自使用獨立的使用者設定 |
| 其他領域 | `src/{ExternalSources,Delivery,WorkflowCollaboration,WorkRecords}/{DomainCore,Infrastructure}` 各自的 `.Rust` 目錄 |
| 共用支援 | `src/BuildingBlocks/{BoardOperations,BoardWire,SqliteSupport}.Rust`，分別保存共用操作型別、編碼規則及 SQLite 連線／交易 |
| 其他整合與量測 | `src/Tests/<業務範圍>/*.Tests.Rust`、`src/Tests/Board/*.Tests.Rust`、`src/Tests/Performance/Board*.Performance.Rust` |
| Rust 整合測試與共同資料 | `src/Tests/ProductPlanning/ProductPlanning.Tests.Rust/`、[Tests/Conformance](../../src/Tests/Conformance) |

Workspace 有 19 個產品 crate、6 個測試 crate、2 個量測 crate。API 黑箱測試另有 Node 入口。用 `node Tooling/Architecture/rust.mjs` 確認依賴。維持各自的寫入權、修訂與回條。桌面、API、各版本都使用獨立資料位置，不碰既有使用者資料或共用 .NET 資料庫。先用相同儲存引擎與條件比較才容易判讀差異。

## Web API 的測試介面

在 `src/` 執行 `node Tests/Conformance/ProductRegistry/run.mjs --api "/path/to/board-api"`。這是**後端程序**的測試入口，執行器扮演受信任的 Gateway。傳入自行建置的執行檔，無需對外部署。測試只用 Node 內建模組。

| 約定 | 受測程式的行為 |
| --- | --- |
| 啟動 | 直接接收 `--urls http://127.0.0.1:0`，由作業系統分配連接埠。就緒後在 stdout 單獨輸出 `BOARD_TEST_URL=http://127.0.0.1:實際埠號` 並刷新。也接受 .NET 的 `Now listening on: ` 訊息。指定執行檔的啟動上限為 30 秒。程序保持前景執行，勿另起常駐程序。 |
| 儲存 | `Board__Database` 是本次隔離目錄內的絕對資料檔路徑。同次重啟沿用，成功回應前應已保存。不得回退到預設使用者資料夾。執行器停止程序並等候退出，再重開或移除該次目錄。 |
| 存取 | `Board__GatewayKey` 是每次啟動重建的服務間金鑰。依[入口契約](../specs/board-web/adapters/http.spec.md)檢查 `X-Board-Gateway-Key`，未提供或錯誤時拒絕。勿輸出金鑰。遵守 `Board__Access` 的 `Planner` 和 `ReadOnly`，權限檢查涵蓋重送。 |
| 判定 | [直接 HTTP](../../src/Tests/Conformance/ProductRegistry/http.mjs) 使用 `/api/local/products` 下的清單、單筆、建立、改名、操作查詢。查驗 HTTP 狀態與 JSON。逾時、少一段、回條不符或非零退出碼都應調查。 |

此介面只供測試控制。正式主機可採不同參數，必要時由測試啟動程式轉接，仍須由受測程式處理真正的命令及查詢。不要為通過測試增加清庫、任意故障注入或繞過授權的公開 API。

## 桌面與雲端分工

Windows、macOS 的應用程式核心和原生 UI 都用 Rust。依[桌面規格](../specs/desktop/rust.spec.md)在同一程序呼叫應用入口。先讓無圖形環境能以 Rust 原生測試執行 PR-01～03，保留交易和重開的真實行為。分開建置 UI 相依項目，讓核心與 Web API 可各自驗證。目前 eframe 建立原生視窗、egui 自繪元件，rfd 選檔。測試先驗雙視窗、鍵盤操作及 AccessKit 定位。每個目標平台各跑 [DT-01～06](../specs/tests/desktop.test-spec.md#第一階段)，雲端核心結果不能代替安裝、輸入法或讀屏實測。

交接及獨立審閱可用[受託操作模式](desktop-participants.md)在同一工作站輪流進入。先驗無頭身分隔離，再用系統設定、私有憑證檔、原生視窗和持久回條重跑。此模式需由管理者核實人員及限制 OS 存取，不能替代不同帳號的安全隔離。

## 比較時保留的證據

[同機四輪樣本、重現指令及維護成本](../design/rust-performance.md)分列 API、YARP、桌面工作區與視窗。量測紀錄標明執行時的提交，後續修改須重跑。

| 問題 | 對照方法 |
| --- | --- |
| API 本身的差異 | 兩個 Release 執行檔各跑相同的直接 HTTP 驗收。固定硬體、儲存媒體、資料量、權限、並行度、暖身與取樣，冷啟動另列。 |
| 使用者經 Web 操作的差異 | 固定同一版 YARP、React 與瀏覽器，用[指定後端的指令](../../src/README.md#跨實作驗收)比較。此結果包含共用元件的成本。 |
| 桌面成本 | 同一平台比較相同操作從送出到可操作的時間、記憶體與封裝。分開記錄核心與畫面，參考[桌面量測](../design/desktop-performance.md)。 |

每次記錄提交、工具鏈、作業系統與 CPU、建置模式、命令、通過和缺漏的案例。行為吻合後再按[量測規格](../specs/tests/performance.test-spec.md)比較延遲分布、失敗率與記憶體。驗收腳本的總時間包含重啟及準備，無法代表 API 延遲。`npm run test:performance` 仍包含 .NET 專屬探針，Rust 缺少對應觀測時標示未量測。

### 在實機重跑配對量測

完成前述檢查後，先在同一台機器建置兩邊的 Release。安裝 [Web 相依項目](../../src/README.md#web-本機啟動)，使用 Node 24，分開保留每個模式的 JSON。若只跑直接 HTTP，不需啟動 YARP 或瀏覽器。

```sh
dotnet build Board.slnx -c Release
cargo build --locked --release -p board-api
cargo build --locked --release -p desktop-performance --features window
```

沿用上方設定的 `api`、`run`。Windows PowerShell 7 執行下段，若用了其他架構，先核對兩邊都在同一目標下執行。

```powershell
$reference = "$PWD\Board\Presentation\WorkflowBoard.WebApi\bin\Release\net10.0\WorkflowBoard.WebApi.exe"
$desktop = "$PWD\target\release\desktop-performance.exe"
$avalonia = "$PWD\Tests\Performance\Board.Desktop.Performance\bin\Release\net10.0\Board.Desktop.Performance.exe"
```

macOS 終端機設定同名變數。

```sh
reference="$PWD/Board/Presentation/WorkflowBoard.WebApi/bin/Release/net10.0/WorkflowBoard.WebApi"
desktop="$PWD/target/release/desktop-performance"
avalonia="$PWD/Tests/Performance/Board.Desktop.Performance/bin/Release/net10.0/Board.Desktop.Performance"
```

兩平台共用以下參數。確定每次執行成功再讀結果。每輪用新程序，交替兩個版本的順序，視窗測試期間維持相同顯示設定，不操作鍵盤滑鼠。

```sh
node Tests/Performance/compare.mjs --api "$api" --reference "$reference" --scratch "$run" --rounds 4 > "$run/direct.json"
node Tests/Performance/compare-desktop.mjs --desktop "$desktop" --reference "$avalonia" --scratch "$run" --rounds 4 > "$run/core.json"
node Tests/Performance/compare-desktop.mjs --desktop "$desktop" --reference "$avalonia" --scratch "$run" --rounds 4 --window > "$run/window.json"
node Tests/Performance/pairs.mjs "$run/direct.json"
node Tests/Performance/pairs.mjs "$run/core.json"
node Tests/Performance/pairs.mjs "$run/window.json"
```

API 另以 `--gateway`、`--browser` 分別測量，桌面可將 `--window` 改為 `--large-window`，每次另取輸出檔名。API 的 [CPU 與記憶體採樣器](../../src/Tests/Performance/process.mjs)使用 Linux procfs，其他系統不提供這組數值。請在 Windows 用效能監視器或 WPR、macOS 用 Instruments，依程序與同一取樣區間另行保存。未提供的值不可當作零，也不要與 [Cloud 的歷史樣本](../design/rust-performance.md)直接計算速度比。
