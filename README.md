# Workflow Board

從 YARP 開啟 Board，可以建立產品與 Sprint、把待辦連到工作流程、認領任務、審閱文件與保存交接。在「交付與環境」可分別追查交付給誰、嘗試部署的產物，以及環境實際讀到的版本。人工工作紀錄、可攜套件及固定版本的來源副本都能在本機使用。

[系統說明書](Docs/system.md) · [七個使用情境](Docs/scenarios.md) · [系統規格](.dev/specs/system.spec.md) · [服務整合驗收](.dev/specs/tests/service-integration.test-spec.md)

本機版以 SQLite 保存資料。從舊版網站轉來時，請先看[相容範圍與備份](Docs/system.md#資料相容範圍)。舊 TypeScript／D1 程式保留在 Git 歷史，本機啟動不會接管舊站資料。

## 本機啟動

### .NET 桌面版

可直接從 [GitHub Actions 的 Desktop test builds](https://github.com/YuChia-Wei/ai-collaboration-workflow-board/actions/workflows/desktop.yml) 選擇執行紀錄，下載 Windows、macOS 或 Linux 的自含式 ZIP。詳見[平台選擇與啟動說明](.dev/design/desktop-publishing.md#從-github-actions-下載測試包)。

使用 .NET 10 SDK 或能建置 net10.0 的新版 SDK 與 .NET 10 執行環境。在專案根目錄執行以下命令。

```sh
dotnet run --project src/Board/Presentation/WorkflowBoard.Desktop
```

第一次可建立產品或選用「建立範例產品」。桌面程式使用獨立 SQLite 工作區，無需啟動 Web 服務。請勿將既有 Web 版資料夾指定給桌面版。[使用方式與資料位置](src/README.md#桌面工作區) · [自含式封裝](.dev/design/desktop-publishing.md) · [效能基準](.dev/design/desktop-performance.md)

Windows 測試包也提供[Sprint 看板與 wb-sprint CLI](src/Clients/WorkflowBoard.SprintCli/README.md)。只需要 Azure DevOps 或 GitHub 時，執行 `WorkflowBoard.Sprints.exe` 即可。完整桌面版左側選「Sprint 看板」，可從「資料來源」切至本機產品。選 Azure DevOps 時，先用模擬的 User Story 和 Bug 預覽、建立後端 Task，再查詢 GitHub Issues 與 Projects。連線設定和本機待辦分開。

### Web 版

需要 .NET 10 SDK、ASP.NET Core 10 runtime 及 Node.js 22.13 以上。從儲存庫根目錄執行：

```powershell
cd src
npm ci
npm --prefix Frontend/Web ci
npm run build
npm test
npm start
```

開啟 <http://127.0.0.1:5180>。按 Ctrl+C 關閉本機服務。[啟動與資料庫設定](src/README.md) · [容器配置](container-compose/README.md)

本機 AI Agent 可使用 MCP Streamable HTTP 連到 `http://127.0.0.1:5180/mcp`，先用 `board_project_list` 找產品。預設匿名可讀寫，請只在信任的單機環境使用。[工具清單、stdio、CLI 與 Agent 身分](src/BC-Contracts/Board/mcp.md)

### Rust 對照版

[Rust 桌面](src/README.md#rust-原生桌面)與 [Rust Web API](src/README.md#rust-web-api) 共用一套 Rust 業務核心。兩者可各自建置及啟動，使用分開的 SQLite 資料。請勿指向既有 .NET 資料檔。準備 rustup 和 C 編譯器後，在儲存庫根目錄執行以下命令。

```sh
cd src
cargo build --locked --release -p board-api
cargo run --locked --release -p board-desktop
```

桌面會直接開啟本機工作區。若只使用 API，可省略第二個 Cargo 命令，依[後端啟動說明](src/README.md#rust-web-api)設定金鑰與權限。也可用 Node 直接執行 `node Tests/Conformance/ProductRegistry/run.mjs --api ./target/release/board-api`，在 Windows 請加 `.exe`。網站整合仍使用既有 YARP 與 React。

要直接操作合成資料或離線查看 Framework 工作，可使用 [Rust 工作區工具](src/Board/Presentation/WorkflowBoard.Desktop.Rust/WORKSPACES.md)。練習區能修改，來源副本只供查閱。[macOS 與 Linux 操作方式](.dev/guides/framework-workspaces.md)使用相同的工作區命令。

Windows x64 的 [Rust Sprint 看板與 CLI](src/Clients/WorkflowBoard.SprintCli.Rust/README.md)預設使用離線模擬。解壓後執行 `.\board-desktop.exe --sprints`，從 #102 Bug 預覽 `[BE] 開發`、`[BE] 測試`，再確認開單。完整桌面版選「Sprint 看板」後，可在 Azure DevOps 與本機產品間切換。需要交給 AI 操作時使用同一份範本的 `wb-sprint.exe`。實際連線支援 Azure DevOps Server，GitHub Issues 與 Projects 的唯讀連線請用 .NET 版。

目前提供未簽章的本機測試封裝。Linux 與 Windows 已分別驗證原生視窗。Windows 的公司連線、人工輸入法與讀屏、macOS 實機等範圍請見 [Windows 驗收紀錄](.dev/design/rust-windows.md)、[平台指令](.dev/guides/rust-development.md#兩個平台的實機清單)與 [Linux 驗證紀錄](.dev/design/rust-board.md)。

## 開發入口

| 需要 | 文件或專案 |
| --- | --- |
| 瞭解領域、服務與依賴 | [離線架構圖](.dev/design/board-architecture.html) · [Markdown 架構圖](.dev/design/board-architecture.md) |
| 開啟 .NET 專案 | [Board.slnx](src/Board.slnx) |
| 操作產品看板 | [操作導覽](Docs/board.md) · [Board HTTP 契約](src/BC-Contracts/Board/README.md) |
| 驗收各領域 | [情境與可執行測試](.dev/specs/tests/internal-mvp.md) · [領域規格](.dev/specs/README.md) · [本機效能量測](src/README.md#本機效能量測) |
| 開發與設定 | [前後端、資料與客戶端](src/README.md) · [Framework 選配](FRAMEWORK-INSTALLATION.md) |
| 比較 .NET 與 Rust | [共同驗收](src/README.md#跨實作驗收) · [Web API 與原生桌面開發交接](.dev/guides/rust-development.md) · [桌面規格](.dev/specs/desktop/rust.spec.md) · [Rust Workspace](src/Cargo.toml) |

## 授權

Workflow Board 自有的程式碼與文件採用 [MIT License](LICENSE)。

第三方套件依各自的授權條款使用。本授權不涵蓋由 [AI Collaboration Framework](FRAMEWORK-INSTALLATION.md) 安裝的 `.ai/core/` 與 `.agents/skills/` 資源。
