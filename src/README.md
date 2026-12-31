# 本機開發與執行

[.NET 桌面](#桌面工作區) · [.NET 網站](#web-本機啟動) · [Rust 對照版](#rust-對照版) · [跨實作驗收](#跨實作驗收)

## 桌面工作區

在 `src/` 執行。開發環境需可建置 net10.0 的 SDK 及 .NET 10 執行環境。使用封裝後的自含式版本時，直接啟動應用程式。

```sh
dotnet run --project Board/Presentation/WorkflowBoard.Desktop
dotnet test --project Tests/Board/WorkflowBoard.Desktop.Tests/WorkflowBoard.Desktop.Tests.csproj
```

桌面使用每位使用者的 `LocalApplicationData/WorkflowBoard/Desktop`。Windows 一般在 `%LOCALAPPDATA%\WorkflowBoard\Desktop`。要使用另一個獨立工作區，可在啟動命令末尾加 `-- --data-dir "<新空目錄或既有桌面資料夾>"`。封裝後的主程式直接接 `--data-dir` 即可。初次使用請選本機磁碟上可長期保存、只有自己能存取的位置。不要放在安裝目錄、暫存磁碟或會自動同步檔案的資料夾。

一個程序持有工作區。使用「另開視窗」分開瀏覽不同產品，或核對同產品的變更。先確認產品名稱及短識別碼。F5 重讀資料。Ctrl／Command + N 建立產品，Ctrl／Command + F 搜尋，編輯對話框支援 Ctrl／Command + Enter 送出。改名遇到舊修訂時保留輸入，重讀名稱後再決定。若先前操作結果不明，開啟「核對操作」，確認原回條或在查無時選擇重送原請求。

1. 首次進入可直接建立產品，或選擇建立含七張卡片的「預約服務」範例。編輯和排序都會寫入本機庫。搜尋只篩選目前畫面。
2. 「需求待辦」從 Epic 開始建立，依序加入 Feature、User Story、Task。Bug 可以獨立建立，另填預期、實際行為與關聯 Story。「變更階段」顯示該狀態允許的目標。「狀態看板」選取卡片可回到待辦詳情。
3. 在「Sprint」安排週期，在待辦編輯視窗指定 Sprint。建立工作流、追蹤交付或記下人工工作時，先切換到對應產品及頁籤。
4. 停止所有視窗後才備份**整份工作區**，包括資料庫、識別檔及待核對資料夾。待確認內容可能含原始輸入。不要只替換單一檔案。桌面不接管 Web SQLite 或 D1，原生待辦不會同步到遠端。

### Sprint 看板

Windows 可直接執行 `WorkflowBoard.Sprints.exe`。開發時可執行 `dotnet run --project Board/Presentation/WorkflowBoard.Desktop -- --sprints`。兩者均略過本機產品工作區與 SQLite。需要隔離時，可在末尾加 `--profile <本機資料夾>`，CLI 也使用相同參數。

完整桌面版從左側切換「AI 工作區」及「Sprint 看板」，各自保留分頁、篩選與已開啟的項目。Rust 窄視窗在頂端切換。看板的「資料來源」可切換 Azure DevOps 與本機產品，.NET 另提供唯讀 GitHub。選「本機產品」會使用 AI 工作區目前選取的產品。可依 Sprint、未排期、類型與關鍵字篩選，在狀態欄拖曳後確認轉換。從本機 User Story 新增 Task，先帶入父項的 Sprint，儲存前能改選。本機 Bug 維持獨立項目。

使用 Azure DevOps 時不必建立本機產品。可直接查單、篩選 Azure DevOps 迭代內的 Area、指派人和類型、跨迭代查閱 Epic 與 Feature、查看說明與討論、移動卡片或在 Story／Bug 下預覽和建立子 Task。另可唯讀查詢 GitHub Issues 與 Project。Azure DevOps 與 GitHub 各自預設使用模擬資料。Windows 封裝提供獨立的 `wb-sprint.exe`，使用方式及公司環境驗證順序見[隨包指南](Clients/WorkflowBoard.SprintCli/README.md)。開發時也能從 `src` 執行 `dotnet run --project Clients/WorkflowBoard.SprintCli -- preview 101`。此入口不經 Web API 或 MCP。

[桌面設計與驗證範圍](../.dev/design/desktop-baseline.md) · [封裝](../.dev/design/desktop-publishing.md) · [量測](../.dev/design/desktop-performance.md)

## Web 本機啟動

在儲存庫的 `src/` 執行以下命令。需要 .NET 10 SDK 或可建置 net10.0 的較新 SDK、ASP.NET Core 10 runtime、Node.js 22.13 以上，以及 npm。

```powershell
npm ci
npm --prefix Frontend/Web ci
npm run build
npm test
npm start
```

開啟 <http://127.0.0.1:5180>。本機啟動器管理三個程序，Ctrl+C 可一起停止。YARP 將 `/api/` 和 `/mcp` 轉送到 Board API，頁面與靜態資源轉送到獨立的 React 前端。每次啟動會產生服務間金鑰。

## 使用工作首頁

有規劃權限時，選「建立私人產品」，再選「規劃需求」或「直接建立工作流」。已有產品時，從工作首頁開啟執行中的工作流，或選擇產品的「需求看板」或「工作流」。Ctrl+K 可搜尋產品、工作流、原生需求及外部觀察。窄螢幕從左上角開啟導覽。

「需求看板」提供待辦階層、同層拖曳排序與狀態看板。從「設定」安排 Sprint 或編輯狀態流程。「工作流」提供執行任務、決策、交接和審閱草稿。在「交付追蹤」的「交付清單」新增草案、確認交付。「環境部署」記錄部署結果與查核版本。「設定」管理環境和交付規則。登錄只保存證據，不會執行部署。產品改名、工作紀錄、來源觀察、副本及固定來源目錄都在「管理與資料」。工作紀錄另行保存步驟、文件與證據，與工作流的任務各自獨立。詳見[操作設計](../.dev/design/product-evolution/web-ui.md)。

## 專案與契約

從方案或磁碟開啟同一個業務範圍，`DomainCore` 放領域與應用專案，`Infrastructure` 放該範圍的 adapter。兩個同組模組各有子目錄和名稱空間。產品登錄與待辦在 ProductPlanning 內，來源觀察及來源存檔在 ExternalSources 內。測試對應到 `Tests/<業務範圍>/`，跨入口驗收在 [Tests/Acceptance](Tests/Acceptance)。[方案](Board.slnx)也把 `Tests/` 下的 Web 單元測試、驗收和[效能腳本](Tests/Performance)列在相同子目錄，執行入口見[驗證](#驗證)。

| 路徑 | 內容 |
| --- | --- |
| [Board.slnx](Board.slnx) | Gateway、Web API、各領域、工作紀錄客戶端及 .NET 測試專案 |
| [Frontend/Web](Frontend/Web) | React 產品總覽、Scrum Board、Workflow Board、交付、工作紀錄與來源閱讀 |
| [ProductRegistry](ProductPlanning/DomainCore/ProductPlanning.Domains/ProductRegistry) | 產品身分、目錄、建立與改名 |
| [ProductBacklog](ProductPlanning/DomainCore/ProductPlanning.Domains/ProductBacklog/Backlog.cs) | 待辦階層與排序、Bug、每張卡的 Sprint 指派、狀態轉換與歷史 |
| [SprintCalendar](ProductPlanning/DomainCore/ProductPlanning.Domains/ProductBacklog/SprintCalendar.cs) | 同一規劃模組內的獨立聚合，管理每個產品的預設週期、具名期間與重疊檢查 |
| [WorkflowCollaboration](WorkflowCollaboration) | 協作計畫、執行任務、版本文件、審閱、交接與 PBI 關聯 |
| [Delivery](Delivery) | 政策、交付對象與產物、嘗試與環境觀察 |
| [WorkRecords](WorkRecords/README.md) | 人工紀錄、本機可攜工作、匯出與完整性檢查 |
| [ExternalSources](../.dev/design/decisions/external-sources.md) · [SourceObservation](ExternalSources/DomainCore/ExternalSources.Domains/SourceObservation) | 依產品替換外部需求觀察，供[來源觀察](Frontend/Web/src/external-sources/observation)與工作關聯核對版本 |
| ExternalSources · [SourceArchive](ExternalSources/DomainCore/ExternalSources.Domains/SourceArchive) | [固定來源目錄與來源副本](Frontend/Web/src/external-sources/archive)依固定版本閱讀工作、原始文件與任務卡 |
| [Clients](Clients) | CLI、Windows 憑證 profile 及協作、來源副本、待辦、Sprint、PBI 關聯與交付的 stdio MCP |
| [SprintSources.Http](ExternalSources/Infrastructure/SprintSources.Http) | 桌面版及 [Sprint CLI](Clients/WorkflowBoard.SprintCli) 的獨立連線、模擬、認證與可選診斷紀錄 |
| [ProductPlanning.Sqlite](ProductPlanning/Infrastructure/ProductPlanning.Sqlite) · [ExternalSources.Sqlite](ExternalSources/Infrastructure/ExternalSources.Sqlite) | 產品登錄、待辦與行事曆，另由外部來源管理觀察和不可變副本 |
| [WorkflowCollaboration.Sqlite](WorkflowCollaboration/Infrastructure/WorkflowCollaboration.Sqlite) · [Delivery.Sqlite](Delivery/Infrastructure/Delivery.Sqlite) · [WorkRecords.Sqlite](WorkRecords/Infrastructure/WorkRecords.Sqlite) | 工作協作、交付、工作紀錄各自保存狀態與操作結果 |
| [Board/Composition](Board/Composition/WorkflowBoard.Composition) · [SqliteSupport](BuildingBlocks/SqliteSupport) | 組裝跨範圍操作所需的讀寫方法，共用連線與交易輔助程式 |
| [Board/Presentation](Board/Presentation) | Board Web API 的 HTTP 入口與組裝 |
| [Gateway](Gateway) · [BuildingBlocks](BuildingBlocks) | YARP 入口、服務轉送及內部憑證 |
| [Board HTTP 契約](BC-Contracts/Board/README.md) | 路由、命令、查詢與拒絕結果 |
| [架構圖](../.dev/design/board-architecture.md) · [離線 HTML](../.dev/design/board-architecture.html) | 執行路徑與程式依賴 |

## 存取與資料

每個部署提供一個本機單人資料空間。預設 `Board__Access=Planner` 可讀寫；設為 `ReadOnly` 後重啟即可唯讀瀏覽。API 依伺服器設定執行權限檢查。瀏覽器以 `GET /api/local/access` 讀取可用操作。使用者切換產品時，每個產品各自維護登錄修訂、待辦修訂與操作回條。

.NET Web API 的 SQLite 預設位置為 `Board/Presentation/WorkflowBoard.WebApi/App_Data/workflow-board.sqlite`。`Board__Database` 可指定資料檔絕對路徑。容器設定與持久化空間見[Compose 使用方式](../container-compose/README.md)。

首次升級時，.NET Board 在一筆交易中將舊待辦的期間與預設移入 `sprint_calendars`。兩個聚合沿用原修訂為起點，之後各自遞增。既有回條仍以產品與操作識別查詢。升級前應保存一致的資料庫備份。同步更新 Web 與 Board，重新載入舊分頁。舊版 Board 無法讀取拆分後的期間，資料庫會拒絕將行事曆寫回待辦。若需降版，應先處理升級後的新增資料，再搭配升級前的備份還原。

在本機啟動 Board 後，另開終端機，在 `src/` 列出產品。將輸出的產品 ID 與畫面上的 workflow ID 帶入下一個命令。

```powershell
node Clients/WorkflowBoard.Cli/main.mjs projects --json
node Clients/WorkflowBoard.Cli/main.mjs context --project <product-id> --workflow <workflow-id> --all --json
```

支援 MCP Streamable HTTP 的本機 Agent 可直接連到 `http://127.0.0.1:5180/mcp`。只使用部分功能時，可指定群組，例如 `/mcp?group=delivery`。服務預設匿名可讀寫，請勿對外公開。HTTP client 可選配 bearer 標頭。[首次連線、工具輸入及回條範例](BC-Contracts/Board/mcp.md)

stdio 主機可用 `node` 執行 `Clients/WorkflowBoard.Mcp/main.mjs`，工作目錄設為 `src/`，以 `BOARD_PROJECT_ID` 選產品、`BOARD_ENDPOINT` 指定 YARP 根網址。CLI 及 stdio 接受程序環境的 `WORKFLOW_BOARD_TOKEN`。伺服器依 token 綁定的操作者與能力決定可用命令。[協作契約與身分設定](BC-Contracts/Collaboration/README.md) · [工作紀錄 CLI 與 MCP](WorkRecords/README.md)

固定來源目錄可用 `Board__SourceCatalog` 指定目錄。根目錄的 `active.json` 提供 40 碼的 dataset 識別及 `sha256:` 開頭的 manifest_hash，對應 `datasets/<dataset>/catalog.json` 的原始檔案位元組。原檔放在 `datasets/<dataset>/blobs/<sha256-hex>`。未提供資料集時，畫面顯示來源不可用。產品中的「來源觀察」可另外載入一份已有的 PBI 觀察。[固定來源讀取規格](../.dev/specs/source-catalog/queries/catalog.spec.md)

## Rust 對照版

下列命令均在 `src/` 執行。入口為 [Cargo Workspace](Cargo.toml)，使用 [Rust 1.101.0](rust-toolchain.toml)、Edition 2024 及已提交的 Cargo.lock。rustup 會選擇指定工具鏈。第一次還原從 crates.io 取得相依套件。SQLite 由 rusqlite 內建，編譯需要 C 工具鏈。建置與執行 Rust 產品不需 .NET、npm、Node.js 或 SQLite CLI。

| 平台 | 準備 | 驗證界線 |
| --- | --- | --- |
| Windows x64 | rustup，MSVC 工具鏈，Visual Studio Build Tools 的 C++ 桌面工作負載與 Windows SDK。於 x64 Native Tools 命令列執行。 | 目標 `x86_64-pc-windows-msvc`。Linux 另以 GNU 交叉建置，兩者不可互代。 |
| macOS Apple Silicon | Xcode Command Line Tools、rustup，於原生 ARM64 終端機建置。 | 目標 `aarch64-apple-darwin`。Finder 測試包為獨立 .app。 |
| Debian 13／Ubuntu | 核心與 API 可用 build-essential、pkg-config 和 rustup。GUI 另備 X11 或 Wayland、libxkbcommon、OpenGL 驅動與繁中字型。 | X11 驗收套件清單見 [Rust CI](../.github/workflows/rust.yml)，含 Xvfb、xauth、xdotool 和 fonts-noto-cjk。檔案選擇可用 XDG Desktop Portal，也能直接輸入路徑。 |

可依照 [Windows 與 macOS 實機清單](../.dev/guides/rust-development.md#兩個平台的實機清單)分別建置、解壓及操作，或查閱 [Linux 收尾回歸](../.dev/guides/rust-development.md#linux-收尾回歸)。

### 分開編譯與驗證

```sh
cargo build --locked -p product-planning -p external-sources -p delivery -p collaboration -p work-records
cargo build --locked -p sqlite-support -p planning-sqlite -p sources-sqlite -p archive-files -p delivery-sqlite -p collaboration-sqlite -p records-sqlite
cargo test --locked --workspace --no-default-features
cargo build --locked --release -p board-api
cargo build --locked --release -p board-desktop
```

前兩個命令各自建置業務模組與儲存實作。無預設功能的測試涵蓋五組領域、真實 SQLite、組裝、API 和桌面工作區，無須建置 GUI。預設測試另含 egui 表單和互動，仍可在沒有顯示器的環境執行。

```sh
cargo fmt --all -- --check
cargo check --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --workspace --release
node Tooling/Architecture/rust.mjs
```

最後一個指令另需 Node.js。它檢查正式 crate 的依賴及四組 Cargo 相依樹。共用 PR、SI 測試可單獨重跑。

```sh
cargo test --locked -p planning-tests --test registry
cargo test --locked -p board-desktop --no-default-features --lib pr_01_to_03
cargo test --locked -p collaboration-tests --test selection
cargo test --locked -p desktop-tests --test selection
cargo test --locked -p desktop-tests --test interruption
```

### Linux 獨立性驗收

選用的[隔離工具](Tooling/Architecture/standalone-linux.mjs)適用於具有一般 Debian 13 x64 目錄配置、允許使用者命名空間的主機。外層測試需要 Git、tar、官方 Node.js 24、bubblewrap、Xvfb、xauth、xdotool、unzip。只測自己建置的執行檔。主機若禁止命名空間，請在支援的環境執行，保留原有系統安全設定。

```sh
cargo fetch --locked
node Tooling/Architecture/standalone-linux.mjs --build
```

`--build` 會列出並固定啟動當時的 Git HEAD，取出該次提交的 Rust 原始碼、字型、Cargo 設定、鎖檔、共用 JSON 及對應的直接驗收。從本機 Cargo 快取斷網建置兩個 Release 產品及 `registry_check`。請先還原相依並提交要驗證的版本。未提交的修改不包含在此建置。編譯時可用 Rust、C 工具及系統標頭，不掛入 .NET 或 Node。接著在另一個檔案系統環境執行 PR-01～03、ReadOnly 與獨立原生視窗測試，結束即清除本次產物。已有 Release 版本時也可單獨驗證。

```sh
cargo build --locked --release -p board-desktop --example registry_check
node Tooling/Architecture/standalone-linux.mjs --api target/release/board-api --desktop target/release/examples/registry_check
```

同一環境可單獨驗證[儲存空間耗盡與復原](../.dev/design/rust-board.md#dt-10-限額檔案系統)。需支援 `bwrap --size`。測試在自己建立的 8 MiB tmpfs 中操作，只掛入執行檔、必要系統函式庫與測試程式。桌面測試使用 Workspace，沒有啟動視窗。

```sh
cargo build --locked --release -p board-api
cargo build --locked --release -p desktop-tests --example quota
node Tests/Board/WorkflowBoard.Desktop.Tests.Rust/quota-linux.mjs --api target/release/board-api --desktop target/release/examples/quota
```

### Rust Web API

直接啟動使用本機環回位址，預設 `127.0.0.1:5181`。下例用系統的 OpenSSL 產生一次性金鑰。也可由安全設定工具提供 64 位十六進位字串。測試埠 `0` 會由作業系統分配，等待 `BOARD_TEST_URL=http://127.0.0.1:<port>`。程序收到 Ctrl+C 後停止。

```sh
export Board__GatewayKey="$(openssl rand -hex 32)"
export Board__Access=Planner
./target/release/board-api --urls http://127.0.0.1:0
```

Windows 使用 `target\release\board-api.exe --urls http://127.0.0.1:0`，事先在目前終端機設定相同的環境變數。用戶端需帶 `X-Board-Gateway-Key`，未帶或錯誤回 403。只把這個服務間金鑰交給可信任的本機呼叫端，不要傳給 React、寫入版本庫或一般日誌。權限可將 `Board__Access` 改為 `ReadOnly` 再重啟，原成功請求也不能重送寫入。固定目錄、協作及工作紀錄綁定見[存取與資料](#存取與資料)。

直接執行時預設使用目前目錄的 `App_Data/workflow-board-rust.sqlite`。用 `Board__Database` 指定另一個完整檔案路徑時先建立父目錄。請選本人專用的本機磁碟。不可使用 .NET、D1 或桌面資料檔。

若要用現有 React 和 YARP，依[網站建置說明](#web-本機啟動)完成 npm 與 .NET 準備後，在 `src` 執行下列命令。不必另啟 API 或設定服務間金鑰。工具會啟動三個程序，按 Ctrl+C 一起關閉。未指定後端的 `npm start` 沿用 .NET。

```sh
node Tooling/Local/run.mjs --api ./target/release/board-api --database ./App_Data/workflow-board-rust.sqlite
```

Windows 將執行檔加 `.exe`。預設入口為 <http://127.0.0.1:5180>，可加 `--port 0` 取得動態埠。確認 `API target` 是指定執行檔。`--api` 及 `--database` 須成對指定。切換實作時請指定另一個資料檔。

兩個 Rust 入口開啟舊版 Rust 檔案時，會在同一筆交易執行必要的[版本遷移](../.dev/design/rust-board.md#原地覆寫與版本遷移)。目前為 Web 10、桌面 12。工作紀錄依範圍、協作事件依產品，各自搭配操作識別建立唯一索引，若舊檔有重複事件，升級會回滾並停止開啟。測試新版前先關閉所有存取者並備份整個資料夾，升級後舊版程式無法開啟。若出現未知格式、識別遺失或檔案被替換的錯誤，請先關閉程式並保留原始目錄與日誌。

### Rust 原生桌面

Windows 單獨使用 Sprint 看板時，可在 `src` 下執行以下命令。首次為離線模擬，CLI 與桌面預設共用 `%LOCALAPPDATA%\WorkflowBoard\RustSprints`，不需啟動後端。詳見[開單、連線及診斷指南](Clients/WorkflowBoard.SprintCli.Rust/README.md)與 [Windows 測試範圍](../.dev/design/rust-windows.md)。

~~~powershell
cargo build --release --locked -p board-desktop -p wb-sprint
.\target\release\board-desktop.exe --sprints
.\target\release\wb-sprint.exe preview 102
~~~

啟動完整產品工作區請省略 `--sprints`。從左側切換「AI 工作區」與「Sprint 看板」，兩個面板各自保留位置。選「本機產品」就能使用目前產品的待辦和 Sprint。使用 `--data-dir <本機資料夾>` 啟動隔離工作區時，外部設定放在該資料夾下的 `sprints`。

從 [Windows 解壓套件](Board/Presentation/WorkflowBoard.Desktop.Rust/WORKSPACES.md)或 [macOS 和 Linux 原始碼](../.dev/guides/framework-workspaces.md)執行 `wb-workspace demo --output <新的絕對路徑>`，即可在同一產品操作需求、Sprint 和四種狀態的協作任務。以 `board-desktop --local-sprint --data-dir <練習區>` 啟動，第一次切換看板即顯示本機產品。若要查閱 Framework 的本機 SQLite，先用 `wb-workspace framework` 預覽，再以指紋建立另一份唯讀副本。勿把原本的 SQLite 檔交給桌面開啟。

```sh
cargo run --locked --release -p board-desktop
```

可另執行 `./target/release/board-desktop --data-dir "<全新或已建立的 Rust 桌面工作區>"`。Windows 執行 `target\release\board-desktop.exe`。桌面使用原生視窗和 Rust 自繪控制項，直接使用同程序業務核心，不開啟 Web 服務。首次可選「建立範例產品」體驗 7 張卡和 1 期 Sprint。以 Ctrl／⌘ + N 建立產品，Ctrl／⌘ + Enter 儲存名稱，Ctrl／⌘ + F 尋找名稱或識別碼，Ctrl／⌘ + Shift + N 另開視窗，F5 更新。搜尋產品後按向下鍵移到第一筆，Home、End 跳到首尾，Page Up、Page Down 翻頁，Enter 選取，F2 改名，Esc 取消。窄視窗由「產品清單」往返工作區。按「高對比」或 Ctrl／⌘ + Shift + H 可切換所有視窗的配色。Ctrl／⌘ 搭配 +、− 或 0 分別放大、縮小和重設。競爭改名會保留輸入與新修訂。「核對操作」先查回條，無結果才重送原請求。

在「產品清單」開啟「工作總覽」可查看各產品的工作流數量，以及進行中工作的關聯、受阻任務與待決問題。讀取失敗時，統計會標明涵蓋的產品數。按 F5 重讀，或按 Esc 返回目前產品。

在「需求待辦」選取卡片，按「從此卡建立工作流」。表單會帶入看到的卡片與版本，可再選來源。確認前核對標題、來源和版本。若卡片已變更，先清除舊選取，確認新版再建立。成功後可開啟工作流，展開「技術資訊」查看操作識別，或返回原卡檢視目前關聯。若重新開啟後看見待確認操作，先查原回條，避免重建工作。

受管理的工作站可在關閉擁有者視窗後用 `./target/release/board-desktop --participant --data-dir "<原工作區>"` 交接一件協作任務或核准可攜文件。可[逐項引用交接前的證據](../.dev/guides/desktop-participants.md#交接進度與證據)。先依[受託操作指南](../.dev/guides/desktop-participants.md)核實身分、安裝系統設定及分發私有憑證。參與者無法在視窗內指定角色。此模式需要可信的本機環境及現場監督，無法防止能直接修改工作區的人繞過程式。

桌面優先載入系統繁中字型。沒有可用的系統字型時，內附的 [Board TC](Board/Presentation/WorkflowBoard.Desktop.Rust/assets/OFL.txt) 支援介面、Big5 第一字集及注音。罕用字、更多語言或特殊符號仍需完整字型，建議安裝微軟正黑體、蘋方或 Noto Sans CJK TC。

預設資料夾為 Windows 的 `%LOCALAPPDATA%\WorkflowBoard\RustDesktop`、macOS 的 `~/Library/Application Support/WorkflowBoard/RustDesktop`、Linux 的 `$XDG_DATA_HOME/WorkflowBoard/RustDesktop`（預設 `~/.local/share/WorkflowBoard/RustDesktop`）。工作區由 `workflow-rust.lock` 排他開啟，`desktop-rust.sqlite` 同時保存業務狀態、回條及待確認操作。關閉全部視窗並等待程序退出後再備份整個目錄。不要搬動使用中的檔案、刪除鎖定檔或讓同步軟體合併兩份資料。

Linux 與 macOS 開啟本人工作區時會限制目錄權限，驗明 Rust 桌面格式後移除主檔和鎖檔上群組與其他人的 Unix 權限。請另行檢查備份位置、繼承的 ACL 和共用設定。Windows 使用目前使用者資料夾的存取控制。

以下測試需要真實圖形環境。第一項確認兩窗皆可載入，第二項由 AccessKit 及鍵盤事件驅動同名切換、競爭改名及重開。第三項以兩個原生程序處理雙來源工作流回條、解除及版本歷史。第四項逐一開窗測試 Sprint 改排、部署重試與環境讀回、部分觀察下的同號議題、切換來源版本、另存原檔、由卡片建立工作流和同名工作流的暫停、取消與恢復。各自建立暫存的工作區，不會開啟預設資料庫。

```sh
cargo run --locked --release -p board-desktop --example window_check
cargo run --locked --release -p board-desktop --example registry_check
cargo run --locked --release -p desktop-tests --features native --example selection_window
cargo run --locked --release -p board-desktop --example usage_check
```

另以 `cargo run --release --locked -p board-desktop --example viewport_lifetime -- --workspace 32` 連續開關副視窗，退出事件迴圈後測試重開工作區。改用 `--control 32` 只開相同圖形環境的空白視窗。`--early-worker 32` 保留早期測試在視窗初始化前啟動工作執行緒的順序。另可用 `--workspace 2 --sessions 96` 在同一程序內重開主窗，或用 `viewport_allocations` 量測配置。參閱[原生資源檢查與非零結果](../.dev/design/rust-board.md#dt-06-資源診斷)。

Linux 的 Wayland 測試需要 Node 24、Weston、libwayland-client、Mesa 及對應字型。以下命令在私有目錄建立無頭合成器，不連接使用者的 X11 或 Wayland 工作階段。它會另外查核每扇原生視窗的繪製與關閉，並執行 32 次開關次窗。這項[檢驗](../.dev/design/rust-board.md#wayland-視窗驗證)使用程式內事件驅動，滑鼠、輸入法與讀屏另行測試。

```sh
cargo build --release --locked -p board-desktop --examples
cargo build --release --locked -p desktop-tests --features native --example selection_window
node Tests/Board/WorkflowBoard.Desktop.Tests.Rust/wayland-linux.mjs target/release/examples
```

Linux 可另用 Node 24、Xvfb、xauth、xdotool、xfwm4、dbus-run-session、dbus-monitor、busctl、at-spi2-core 與繁中字型，透過獨立顯示器與工作階段檢查原生無障礙介面。第二行另需 Fcitx 5（建議 5.1.25，5.1.12 曾在切換視窗時等待 XIM 回應）、新酷音（Debian 的 `fcitx5`、`fcitx5-chewing`）、XIM 及 `classicui` 候選視窗模組。第一、二行可在末尾加 `--cycles 68` 連續開關 68 次副窗（預設 2，可用 2 至 1000）。第三行在 Debian 13 以 Orca 48.1、Speech Dispatcher 0.12、eSpeak NG 1.52 與 xfwm4 驗證，需啟用 `zh_TW.UTF-8` 語系。英文與注音驗收都會移動、關閉和重開副窗，核對讀屏的動作和實際焦點。第四行需先建置上列範例，測試三個視窗開啟後才啟用讀屏服務，重新連線後再操作，並在同程序啟動 32 次後[逐次檢查系統物件](../.dev/design/rust-board.md#linux-多視窗讀屏)。每一項都使用新建的暫存工作區。

```sh
node Tests/Board/WorkflowBoard.Desktop.Tests.Rust/accessibility-linux.mjs target/release/board-desktop
node Tests/Board/WorkflowBoard.Desktop.Tests.Rust/accessibility-linux.mjs target/release/board-desktop --chewing
node Tests/Board/WorkflowBoard.Desktop.Tests.Rust/accessibility-linux.mjs target/release/board-desktop --orca
node Tests/Board/WorkflowBoard.Desktop.Tests.Rust/accessibility-linux.mjs target/release/board-desktop --reactivate target/release/examples/viewport_lifetime
```

`--orca` 請在專用的測試帳號或暫時容器執行，勿與日常使用的讀屏工具同時執行。Debian 套件包含 `orca xfwm4 speech-dispatcher speech-dispatcher-espeak-ng speech-dispatcher-audio-plugins espeak-ng-data locales-all`。驗收使用獨立的語音服務，音訊送至 ALSA 的 null 裝置。若模組不在 `/usr/lib/speech-dispatcher-modules`，可用 `BOARD_SPEECH_MODULES` 指定。只在合成資料上比對[讀屏及合成器輸出](../.dev/design/rust-board.md#orca-產品名稱與提示)。不保存語音與逐字紀錄。

Linux 另可重現[系統選檔與附件回復](../.dev/design/rust-board.md#linux-系統檔案選擇器)。從上方建置的 `usage_check` 啟動，另需 xfwm4、xprop、xsel 及 GTK 選檔器。第一行要求 D-Bus 服務 `xdg-desktop-portal` 和 `xdg-desktop-portal-gtk`，逐次查驗父視窗。第二行允許在缺少 Portal 時由 rfd 呼叫 `zenity`。每次都使用新的 Xvfb、D-Bus 工作階段和暫存目錄。

```sh
node Tests/Board/WorkflowBoard.Desktop.Tests.Rust/picker-linux.mjs target/release/examples/usage_check --portal
node Tests/Board/WorkflowBoard.Desktop.Tests.Rust/picker-linux.mjs target/release/examples/usage_check
```

另可用 Node 24 建立主機的測試 ZIP。請用新輸出目錄，避免覆蓋前次產物。

```sh
node Tooling/Desktop/rust-package.mjs --output target/packages
```

封裝會檢查實際編譯的相依套件，將授權文字與字型聲明放在 `THIRD-PARTY.txt`。上游只在工作區根目錄提供的文字依[名稱、版本及來源修訂](Tooling/Desktop/notices/sources.json)比對，封裝時檢查 Git blob 編號，無法比對的項目保留在輸出的 `licenseReview`。升級時請重新核對來源和權利聲明。清單為空仍需在正式散布前人工審核。

Windows ZIP 包含 `board-desktop.exe`、`wb-sprint.exe`、`wb-workspace.exe`、`SPRINT-README.md`、`WORKSPACES.md` 與授權文件。需要一併驗證獨立 Web API 時，在上述封裝命令加上 `--with-api`，產物另有 `api\board-api.exe`。MSVC 版本靜態連結 C 執行階段。工作區與 Sprint 看板都不會啟動這個 API。

Linux 可用 `node Tests/Board/WorkflowBoard.Desktop.Tests.Rust/package-linux.mjs target/packages/WorkflowBoard-Rust-x86_64-unknown-linux-gnu.zip` 於獨立 Xvfb 操作解壓後的程式。在符合[獨立性驗收](#linux-獨立性驗收)的主機可加 `--offline`。每次啟動只給桌面程序指定的系統檔案、X11 通道與暫存工作區，另外檢查網路及程序隔離。要驗證版本替換，另加 `--upgrade-from "<較舊結構版本的本機 ZIP>"`，使用[預先建立的兩份測試包](../.dev/design/rust-board.md#dt-10-linux-安裝升級與移除)。

macOS ZIP 包含 `Workflow Board Rust.app`。在 macOS 上封裝時，系統的 `codesign` 會對完整測試包做 ad hoc 簽章。解壓後可用 `codesign --verify --strict "Workflow Board Rust.app"` 核對完整性。這不提供開發者身分驗證或公證，正式授權審查尚未完成，請保留系統保護設定。另見[實測範圍與技術選型](../.dev/design/rust-board.md)及[跨實作驗收](#跨實作驗收)。

## 驗證

整合變更時，從 `src/` 依序執行 `npm run build` 和 `npm test`。前者建置前端和完整方案，後者依 [package.json](package.json) 執行下列四步。單獨執行時只回報該步的結果。

| 步驟 | 驗證範圍 |
| --- | --- |
| `dotnet test --solution Board.slnx` | 由 [global.json](global.json) 選用 Microsoft.Testing.Platform（MTP），執行含桌面版的七個 xUnit v3 測試專案 |
| `npm run check:architecture` | 專案參考、寫入權、還原版本及本次建置的 SARIF。依[架構驗收](../.dev/specs/tests/architecture/dependencies.test-spec.md#編譯與機械檢查)判讀預期角色與方法檢查證據。 |
| `node --test` 加上右列測試檔路徑 | [API 測試目標](Tests/Conformance/api-target.test.mjs)、[桌面 ZIP](Tooling/Desktop/zip.test.mjs)、[Git 訊息](Tooling/Git/commits.test.mjs)、[架構規則](Tooling/Architecture/rules.test.mjs)、[協作契約必填欄位](Tests/WorkflowCollaboration/Contracts/required-fields.test.mjs)、[交付結案提醒](Tests/Delivery/Web/closure-reminders.test.mjs)、[來源副本用戶端](Tests/ExternalSources/Web/source-replica-client.test.mjs)與[效能統計](Tests/Performance/measurements.test.mjs) |
| `npm run test:acceptance` | 先跑[直接 API 驗收](#跨實作驗收)，再跑實際 YARP、HTTP、瀏覽器、CLI 與 MCP 的[驗收情境](../.dev/specs/tests/internal-mvp.md) |

要單獨核對兩個同名產品的關聯、重啟與回條，在建置後執行 `npm run test:integration`。這會啟動獨立的本機服務與資料庫，經 HTTP 建立工作，再由 CLI 經 MCP 重送及解除。見[案例與失敗判定](../.dev/specs/tests/service-integration.test-spec.md)。上述 `test:acceptance` 已包含這組案例。

[NuGet.Config](NuGet.Config) 將還原來源限定為 nuget.org。[Directory.Packages.props](Directory.Packages.props) 統一管理 `ArchPrecept.Analyzers.Core` 和 `ArchPrecept.Contracts.Domain` 的版本。每個 C# 專案依[編譯設定](Directory.Build.props)載入分析器，將警告視為錯誤，並在 `obj/` 輸出 SARIF。規則與範例的適用範圍見 [.NET 開發與審查](../.dev/standards/development.md#net-開發與審查)。

[CI](../.github/workflows/ci.yml) 在 `npm test` 之後另跑 `node Tooling/Architecture/probe.mjs <既有暫存目錄>`。本機還原後也可單獨執行這項隔離的 `APDDD1031` 正反例。

驗收使用自己的資料庫並關閉本機服務。Windows 預設使用 Edge，其他平台使用 Chrome。可設定 `BOARD_BROWSER_PATH` 指定 Chromium 系瀏覽器、`BOARD_BROWSER_SCRATCH` 指定測試資料目錄。

## 跨實作驗收

在 `src/` 執行。[PR-01～03](../.dev/specs/tests/product-registry-conformance.test-spec.md) 用[同一份資料](Tests/Conformance/ProductRegistry/rename-recovery.json)檢查產品隔離、改名競爭及重開後的回條。若只驗 .NET 核心入口，可省略 React 和瀏覽器安裝。

```sh
dotnet build Board/Presentation/WorkflowBoard.WebApi
npm run test:conformance
dotnet test --project Tests/Board/WorkflowBoard.Desktop.Tests/WorkflowBoard.Desktop.Tests.csproj --filter-method "*Product_registry_conformance*"
```

對另一個已建置的後端（例如 Rust），直接傳入**受信任的本機執行檔**。下列第一個命令只需要 Node.js 22.13 以上與受測程式，無須 npm 套件、.NET 或瀏覽器。路徑請換成實際產物，Windows 請包含 `.exe`。

```sh
node Tests/Conformance/ProductRegistry/run.mjs --api "/path/to/board-api"
```

以下各項另需完成上方 Web 版的安裝與建置，保留 YARP、React、CLI 及 MCP 客戶端，只替換後端。瀏覽器案例還需要規劃及工作流等 API，SI-01～03 則需要 [MCP 與跨領域行為](../.dev/specs/tests/service-integration.test-spec.md)。最後一行執行全部可替換後端的腳本。

```sh
node Tests/Acceptance/ProductRegistry/registry.mjs --api "/path/to/board-api"
node Tests/Acceptance/Board/service-integration.mjs --api "/path/to/board-api"
node Tests/Acceptance/run.mjs --api "/path/to/board-api"
```

省略 `--api` 時，前三支腳本依序對應 `npm run test:conformance`、`npm run test:registry:web`、`npm run test:integration` 的 .NET Debug 基準。[整批入口](Tests/Acceptance/run.mjs)預設執行 15 支，指定執行檔時執行其中 13 支。[驗收對照](../.dev/specs/tests/internal-mvp.md#後端替換範圍)列出差異。比較兩種後端時，兩邊都傳 `--api`，核對輸出的 `API target`、各段 PASS、腳本數及退出碼。請直接用 `node` 傳參數，避免 npm 吸收 `--api`。選定執行檔後啟動失敗會終止測試。`npm test` 仍驗證整套 .NET 專案。啟動介面及開發順序見 [Rust 開發交接](../.dev/guides/rust-development.md)。

### 完整交付後的未關單提醒

[共用資料](Tests/Conformance/Delivery/closure-reminders.json)依序操作待辦與交付，涵蓋先讀回後簽收、重試、復原、其他收件人的新嘗試及自訂階段關單與重開。HTTP 入口用既有 Web 的判定函式讀取指定後端，另以 Rust 測試檢查桌面使用的查詢。兩者都重送每筆操作，再從同一檔案重開。HTTP 測試不需 YARP 或瀏覽器。

```sh
node Tests/Conformance/Delivery/run.mjs --api "/path/to/board-api"
node Tests/Conformance/Delivery/run.mjs --api "/path/to/WorkflowBoard.WebApi"
cargo test --locked -p delivery-tests --test reminders
```

### 兩個資料庫各自驗證

`Tests/Acceptance/Board/mcp-http.mjs` 和 `Tests/Acceptance/WorkRecords/gateway.mjs` 仍只對 .NET 執行。Rust 對應入口重用其 HTTP、CLI、MCP 與瀏覽器斷言，由另一套 SQLite 測試程式製造中斷並核對資料。兩支都必須明示 `--api`，不計入前述 13 支。

```sh
node Tests/Board/WorkflowBoard.WebApi.Tests.Rust/mcp-http.mjs --api ./target/release/board-api
node Tests/Board/WorkflowBoard.WebApi.Tests.Rust/gateway.mjs --api ./target/release/board-api
```

要對照 HTTP 邊界，或驗證單一 namespace 的可攜資料交換，另建置參考主機及桌面測試入口。指令使用 Unix 路徑，Windows 三個執行檔都要加 `.exe`。

```sh
dotnet build Board/Presentation/WorkflowBoard.WebApi -c Release
cargo build --release --locked -p desktop-tests --example desktop-transfer
ref=./Board/Presentation/WorkflowBoard.WebApi/bin/Release/net10.0/WorkflowBoard.WebApi
node Tests/Board/WorkflowBoard.WebApi.Tests.Rust/storage.mjs --api ./target/release/board-api --reference "$ref"
node Tests/Conformance/Board/http-boundaries.mjs --api ./target/release/board-api --reference "$ref"
node Tests/Conformance/LocalRecords/run.mjs --api ./target/release/board-api --reference "$ref" --desktop ./target/release/examples/desktop-transfer
```

兩個主機使用獨立的暫存資料檔。`http-boundaries.mjs` 需要在 `src/` 執行過 `npm ci`。它會逐頁查完整產品目錄、核對 HTTP 欄位與錯誤、比對 69 個工具定義，並以專案的 MCP SDK 固定 `2026-07-28` 測試探索和讀取。請參照[路徑與 MCP 驗收範圍](../.dev/design/rust-board.md#http-路徑與-mcp)。

隔離測試會在子程序的合成資料庫製造寫入中斷，逐檔比對拒絕前後的主檔和回滾日誌，再交由原應用程式復原。[DT-09](../.dev/design/rust-board.md#dt-09-單一-namespace-交換) 的範例工具只在驗收中操作本機 Workspace。正式桌面程式沒有搬移整庫的命令。

## 本機效能量測

對照兩個 Release 實作時，依[配對重跑與實際樣本](../.dev/design/rust-performance.md)分開執行直接 HTTP、YARP、Chromium 操作、桌面工作區和原生視窗。`node Tests/Performance/compare.mjs --reference "$ref" --api ./target/release/board-api --rounds 4 --browser` 啟動相同 React 與 YARP，驗證實際首頁、搜尋和改名操作。用 `node Tests/Performance/pairs.mjs ../.dev/design/rust-samples/direct-http.json` 核對已保存的直接 HTTP 樣本。另以 `cargo build --locked --release -p desktop-performance --example desktop-allocations` 建置桌面配置量測程式。搭配 `compare-desktop.mjs --allocations` 量各自的配置與留存，詳見[適用範圍和結果](../.dev/design/rust-performance.md#桌面工作區的配置與留存)。Rust API 的配置量測另由測試主機呼叫正式路由。從 `src/` 執行以下命令，只需 Rust、C 編譯器與 Node，不需 .NET。執行時不會提供額外的 HTTP 診斷端點。

```bash
cargo build --locked --release -p board-performance --example api-allocations
node Tests/Performance/compare-memory.mjs --api ./target/release/examples/api-allocations
```

加 `--retention` 會在每次配置測量結束後重新啟動程序，使用另一份空白資料庫建立相同資料，完成 2,000 次唯讀操作及 14,000 個 HTTP 回覆。檢查 `runs[].retention` 的基準與十個檢查點。已有 .NET Release 建置時加 `--dotnet --rounds 4` 交錯比較。另加 `--gateway` 使用已建置的 React 和 YARP，分程序保留計數。將配對輸出的 JSON 交給 `node Tests/Performance/pairs.mjs <file>`。這項觀測會改變執行成本，不取其延遲數字。

同步的名稱與清單配置檢查直接呼叫 Rust 核心。在 `src/` 執行 `cargo build --locked --release -p board-performance --example directory-allocations`，再執行 `node Tests/Performance/compare-directory.mjs --core ./target/release/examples/directory-allocations`。已建置 .NET Release 時可加 `--dotnet --rounds 4`，將輸出交給 `pairs.mjs` 檢查各次中位數與提案值。

下方為原有 .NET 探針量測。

完成 `npm run build` 與 `npm test` 後，在 `src/` 選一個模式執行。npm 先建置 Release，再以獨立的服務與空白資料庫各跑一次計時與記憶體量測，最後另開程序檢查裝箱、名稱驗證及兩種清單查詢。結束後停止服務並移除測試資料。可用 `BOARD_TEST_SCRATCH` 指定暫存根目錄，省略時依序使用 `BOARD_BROWSER_SCRATCH` 與系統暫存目錄。

| 指令 | 判讀 |
| --- | --- |
| `npm run test:performance` | 回報七個操作的延遲、回覆量、每秒操作數、受控配置量、GC 與工作集。超過[提案上限](../.dev/specs/performance.spec.md)的項目列在 `exceeded`。 |
| `npm run --silent test:performance -- --enforce` | 標準輸出僅列 JSON 報告，任何項目超標也會回傳非零退出碼。 |
| `npm run --silent test:performance -- --enforce --retention` | 另起服務執行 2,000 次固定資料的唯讀操作。從 `retention.baseline` 與 `retention.checkpoints` 比較回收後的存活量與工作集。 |

結果或回條不符、取樣缺失、逾時、服務失敗時，兩個模式都會失敗。一般 `npm test` 檢查功能、統計與超標判定。實際[量測](Tests/Performance/run.mjs)經 YARP 呼叫 HTTP，排除資料準備、畫面繪製與暖身。同一個 Release 建置可直接用 `node Tests/Performance/run.mjs --enforce` 重跑。

查看 `results.<情境>.memory` 中的 `api` 與 `gateway`，可分辨每次操作平均配置量、三代 GC 次數、暫停時間、回收後存活量及工作集。`allocations` 列出同步檢查的 B/op 與指定組件的 IL 位置。計數器僅在記憶體輪透過 `DOTNET_STARTUP_HOOKS` 載入測試子程序，不需自行設定環境變數或開放診斷連接埠。判讀限制見[效能測試](../.dev/specs/tests/performance.test-spec.md)。

## 選用的變異測試

在 `src/` 執行 `npm run test:mutation`。這個指令依序驗證 ProductBacklog 與 WorkflowCollaboration。若只改一個領域，選用下表的單項指令。一般 `npm test` 與 CI 保持原有範圍。

兩個 Stryker 設定都指定 `test-runner` 為 `mtp`。搭配 xUnit v3 時，VSTest 曾將一般測試能偵測的變異判為存活。Stryker 的 MTP 執行器仍在預覽階段。升級測試工具後，請用已知會讓測試失敗的變異確認報告列為 `Killed`。

兩個指令都明確指定 `stryker-config.json`，缺檔時會停止，避免自動改讀 YAML。Stryker.NET 5.2.0 內附的 YamlDotNet 18.1.0 在 [GHSA-r5w3-c3gf-w53h](https://github.com/advisories/GHSA-r5w3-c3gf-w53h) 的影響範圍內。方案的集中套件版本不會更新工具內附的 DLL。升級工具時請另查 `Stryker.CLI.deps.json`。

| 指令 | 測試專案 | 實際變異的產品程式 |
| --- | --- | --- |
| `npm run test:mutation:backlog` | [ProductPlanning.Tests](Tests/ProductPlanning/ProductPlanning.Tests/stryker-config.json) | [Sprint.cs](ProductPlanning/DomainCore/ProductPlanning.Domains/ProductBacklog/Sprint.cs)、[SprintCalendar.cs](ProductPlanning/DomainCore/ProductPlanning.Domains/ProductBacklog/SprintCalendar.cs) |
| `npm run test:mutation:workflow` | [WorkflowCollaboration.Tests](Tests/WorkflowCollaboration/WorkflowCollaboration.Tests/stryker-config.json) | [CollaborationWorkflow.Rules.cs](WorkflowCollaboration/DomainCore/WorkflowCollaboration.Domains/CollaborationWorkflow.Rules.cs) |

每個指令會還原[本機工具清單](dotnet-tools.json)，先建置測試專案，再由 Stryker.NET 跑原始測試及變異版本。必須有 .NET 10 執行環境。共用同一份工作目錄時，請等建置、一般測試或另一輪 Stryker 結束再開始。並行分析可能清掉彼此正在使用的參考組件。

依終端機列出的路徑開啟 `mutation-report.html`，用同目錄的 `mutation-report.json` 查驗變異位置、狀態和偵測到該錯誤的測試。若要自行指定報告目錄，PowerShell 可在 `src/` 執行 `npm.cmd run test:mutation:backlog '--' '--output' <絕對目錄>`，協作則改用 `test:mutation:workflow`。請在不同輪次使用不同目錄。報告含原始碼及本機路徑，限本機檢視。

本次試行以具體變異的判別力為準，沒有最低分數門檻。原始測試失敗時停止。工具結束後請確認目標檔確實有變異執行，分別核對存活、未覆蓋、逾時與編譯失敗。[試行紀錄與判讀](../.dev/design/mutation-testing.md)
