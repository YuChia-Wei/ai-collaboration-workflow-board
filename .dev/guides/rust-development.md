# Rust Web API 與原生桌面開發交接

以兩組對照回答實作差異。第一組是 .NET Web API 與 Rust Web API，第二組是 .NET 桌面與純 Rust 原生桌面。先核對相同業務結果，再量測成本。從 `origin/main` 的 `9ab0f499420a43cc6f1961621da4e142cbc00a84` 建立 `feat/rust-board`。兩個 Rust 入口已可獨立建置，.NET 基準仍保留。見[建置、啟動及封裝](../../src/README.md#rust-對照版)、[設計和分項結果](../design/rust-board.md)與 [CI](../../.github/workflows/rust.yml)。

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
| 其他領域 | `src/{ExternalSources,Delivery,WorkflowCollaboration,WorkRecords}/{DomainCore,Infrastructure}` 各自的 `.Rust` 目錄 |
| 共用支援 | `src/BuildingBlocks/{BoardOperations,BoardWire,SqliteSupport}.Rust`，分別保存共用操作型別、編碼規則及 SQLite 連線／交易 |
| 其他整合與量測 | `src/Tests/<業務範圍>/*.Tests.Rust`、`src/Tests/Board/*.Tests.Rust`、`src/Tests/Performance/Board.Desktop.Performance.Rust` |
| Rust 整合測試與共同資料 | `src/Tests/ProductPlanning/ProductPlanning.Tests.Rust/`、[Tests/Conformance](../../src/Tests/Conformance) |

Workspace 有 17 個產品 crate、6 個測試 crate、1 個量測 crate。API 黑箱測試另有 Node 入口。用 `node Tooling/Architecture/rust.mjs` 確認依賴。維持各自的寫入權、修訂與回條。桌面、API、各版本都使用獨立資料位置，不碰既有使用者資料或共用 .NET 資料庫。先用相同儲存引擎與條件比較才容易判讀差異。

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
