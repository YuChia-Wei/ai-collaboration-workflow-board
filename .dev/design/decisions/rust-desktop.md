# Windows 與 macOS 原生桌面版可行性評估

初稿 2026-12-28 · 架構評估與開發提案 · [離線圖集](desktop-atlas.html)

## 目前優先驗證的方向

**兩組獨立對照。** 已在 .NET 桌面基礎版旁建立 Rust 原生桌面（核心與 UI）及 Web API。用[同一批業務案例](../../specs/tests/product-registry-conformance.test-spec.md)核對兩個版本，再依[開發交接](../../guides/rust-development.md)比較。初次比較保留 .NET 核心，避免先把兩端都換成 Rust 規則而無法區分實作差異。

本輪採用同一組 Rust 領域與應用模組，透過組裝層搭配兩個入口。桌面用 eframe／winit 建立視窗，egui 自繪階層、表單與看板，rfd 提供平台檔案選擇。兩平台共用操作程式碼。Web API 用 Axum／Tokio。兩者各有獨立 SQLite 空間。這一輪不走 FFI、跨程序桌面服務或遠端同步。選型理由、重審條件及平台缺口見[實作紀錄](../rust-board.md#桌面選型與實測)。保留 .NET 的原始碼、測試與啟動方式。

本機擁有者的權限不能從畫面切換為另一位審閱者。若要輪流交接，採用[另一個受託啟動模式](../../guides/desktop-participants.md)，管理者在工作區外預先核發限定範圍，重開需重新驗證。兩個模式共用同一把工作區排他鎖及同一組業務規則，不能同時寫入。

## 先前評估與保留選項

**2026-12-29 更新**　開發順序改為先完成跨平台 .NET 與 SQLite 桌面基礎版，取得可以重跑的效能基準，後續再評估 Rust 及共用領域。下列技術方案均保留供比較，並收錄[操作、跨語言與部署補圖](desktop-supplement.md)。

**本機效能與記憶體效率優先。** 以 Rust 實作原生桌面、同程序業務核心與獨立本機庫，先評估 SQLite。桌面也評估連到遠端 .NET Web API，與 React 共用服務。斷網時本機資料仍可操作。遠端連線與雙向同步分開決策。自行維護的應用程式碼盡量限於 Rust、.NET 和 React 前端，macOS 先驗 Rust 直接呼叫 AppKit。原先的 Swift 適配方案保留作比較。

**共用業務規則。** 優先評估同一份 Rust Domain 與純決策函式。本機直接使用，伺服器由 .NET Application 經 FFI 呼叫。遠端資料庫優先 PostgreSQL，桌面保留 SQLite。自管 Linux 站台先驗 Caddy，其他部署先用合適的現有入口，新部署避開 Nginx。

| 要回答的問題 | 原稿與取捨 | 離線閱讀 |
| --- | --- | --- |
| 如何共用領域決策，如何選資料庫與 macOS 介面 | [Rust 規則與 FFI](shared-rust-domain.md) · [合成量測](ffi-probe.md) | [S01–S04](desktop-atlas.html#S01) |
| 本機與遠端如何選擇，兩端如何操作與驗證 | [資料位置、UX、規則與復原](desktop-modes.md) | [D01–D04](desktop-atlas.html#D01) |
| 不同部署環境是否需要同一個 Gateway | [現況、產品選擇與替換條件](gateway-deployment.md) | [G01–G02](desktop-atlas.html#G01) |
| 前期比較了哪些技術和效能資料 | [桌面四案與 Rust Web API](desktop-options.md) | [A01–A04](desktop-atlas.html#A01) · [C01–C03](desktop-atlas.html#C01) |
| 如何在單一程序沿用 .NET 核心 | [跨語言呼叫、交易與外部工具](desktop-interop.md) | [B01–B12](desktop-atlas.html#B01) |

下文記載選型前的評估與當時的交付順序，文中的「尚無」及「待驗」描述該次討論。現行範圍以[桌面開發規格](../../specs/desktop/rust.spec.md)為準。Swift 與 .NET 呼叫 Rust 的選項留供後續比較。尚未指定 UI 框架、遠端同步、資料庫或 Gateway 替換方案。

**建議先把 .NET 本機版作為共同驗收基準。若啟動 Rust 開發，先驗證原生雙視窗、版本衝突和中斷復原，再決定是否擴大功能。** 初步判斷有可行的技術路徑。尚無 Board 的 Rust 產品程式、桌面安裝包或跨平台實測。已有獨立的 .NET 與 Rust 呼叫成本量測。這份提案不變更現行 [.NET 架構](../board-architecture.md)。

判斷依據是[既有原生版方向](../product-evolution/web-ui.md#留給本機原生版的設計)、[系統規格](../../specs/system.spec.md)與[使用情境](../../../Docs/scenarios.md)。使用者要從 Windows 或 macOS 開啟桌面程式，盡量免裝執行環境。介面採原生視窗、控制項與平台輸入方式，排除 WebView、Electron 及內嵌網頁。

## 決定成本的兩個問題

**兩個視窗同時改名。** 規劃者在左窗改名，右窗仍持有舊修訂。兩個視窗可以有不同選取，只有一個產品登錄能接受寫入。右窗應保留使用者輸入並提示重讀。讓兩套後端直接共用檔案，無法保證它們同樣處理授權、修訂、回條及升級。

**送出後立即關窗。** 審閱者重開程式時，看到的是已成功、確定拒絕，或仍須核對的操作。這需要同一份可信操作記錄、完整意圖及復原流程。桌面程式的關閉、休眠和重啟會改變這些條件，不能直接套用網頁分頁的保存期限。

## 核心與入口如何連接

| 候選 | 使用者要準備什麼 | 能沿用的資產 | 代價、失敗方式及取捨 |
| --- | --- | --- | --- |
| **同程序 Rust 核心，兩個原生前端** | 每個平台一份安裝包，可離線啟動，預設不開 HTTP 連接埠 | 行為、編碼向量、例子、跨入口驗收設計 | 要重做領域與儲存適配，維護兩套 UI。單一寫入者和生命週期清楚。優先驗證此案。 |
| 原生前端連目前的 .NET Board HTTP | 使用者先啟動相符的 Board | 現有 API、授權、交易與集中資料 | 前端和主機版本、停機、連線及憑證都要處理。適合已有服務的使用者，可作後續遠端模式。 |
| 安裝包內附 .NET 自含式服務，以 loopback HTTP 連接 | 可把 runtime 隨程式攜帶 | 能保留較多現有應用行為 | 目前啟動流程還帶前端、Node 與 Gateway。須另外設計主機、動態端點、身分隔離、子程序退出及更新。改寫風險高於預期時優先重評。[.NET 發布說明](https://learn.microsoft.com/en-us/dotnet/core/deploying/single-file/overview) |
| 原生前端以 FFI 載入 .NET Native AOT 函式庫 | 架構相符的原生函式庫及相依檔 | 可能重用既有應用層 | 須逐一確認匯出、裁剪、序列化、SQLite、例外與資源生命週期。現有 .NET 測試未證明 AOT 相容。[Native AOT 函式庫](https://learn.microsoft.com/en-us/dotnet/core/deploying/native-aot/libraries) |
| 獨立 Rust 服務，透過具名管線或 Unix domain socket | 同一安裝包內多一個受管理程序 | 讓多個桌面用戶端、CLI、MCP 同時存取同一權威 | 需處理對端權限、服務探索、版本協商、程序死亡、重連和清理。當跨程序並行操作成為首版需求時重評。 |

程序內呼叫和 FFI 可同時存在。初稿在 Windows 由 Rust 直接呼叫應用層，在 macOS 透過一層 C ABI 接通 Swift 與 Rust。本輪先評估兩平台都由 Rust 直接呼叫應用層，並各自適配系統控制項。若將來同時提供 CLI 與 MCP，它們也要呼叫同一個寫入者，不能各自直開桌面資料庫。

## 平台方案與封裝

### Windows

- 首選 Rust 透過 Microsoft 的 [Windows API 投影](https://learn.microsoft.com/en-us/windows/dev-environment/rust/rust-for-windows) 使用 Win32 原生視窗、功能表、系統對話框與[通用控制項](https://learn.microsoft.com/en-us/windows/win32/controls/common-controls-intro)。先驗證階層清單、分隔窗格、中文輸入、鍵盤與螢幕閱讀器。若控制項成本過高，再評估 [Windows App SDK 自含式部署](https://learn.microsoft.com/windows/apps/package-and-deploy/deploy-overview)。
- 建置機使用 Rust MSVC 工具鏈、C/C++ 建置工具與 Windows SDK。先驗 `x86_64-pc-windows-msvc`，ARM64 為另列的驗證目標。[Rust 的 Windows 目標](https://doc.rust-lang.org/rustc/platform-support/windows-msvc.html)
- 建議以已簽章 MSIX 驗收安裝、更新與解除安裝。先列出最終 EXE 和原生函式庫的實際依賴。評估整批一致的靜態 CRT 或隨包提供可散布元件。設定 `crt-static` 後仍須檢查產物，禁止把開發機已有的 DLL 當作使用者必然擁有。[Rust 連結規則](https://doc.rust-lang.org/reference/linkage.html) · [Microsoft 相依檔判讀](https://learn.microsoft.com/en-us/cpp/windows/determining-which-dlls-to-redistribute?view=msvc-170) · [套件簽章](https://learn.microsoft.com/en-us/windows/msix/package/sign-app-package-using-signtool)

### macOS

本輪先比較 Rust 直接呼叫 [AppKit](https://docs.rs/objc2-app-kit/latest/objc2_app_kit/struct.NSOutlineView.html) 的可行性。下列首選為初稿的判斷，只有在原生控制項、中文輸入或可及性有具體缺口時才重評新增 Swift 的成本。

- 初稿首選 Swift 與 AppKit，使用系統視窗、[階層清單](https://developer.apple.com/documentation/appkit/nsoutlineview)、工具列和檔案選擇器。由 Swift 呼叫同程序的 Rust 靜態函式庫。以版本化 C 標頭隔離 Rust 內部型別，明定記憶體歸屬與錯誤回傳。[Swift 匯入 C 函式](https://developer.apple.com/documentation/swift/using-imported-c-functions-in-swift) · [Rust FFI](https://doc.rust-lang.org/nomicon/ffi.html)
- 建置機準備 macOS SDK、Xcode 及對應 Rust targets。先驗 `aarch64-apple-darwin`。若交付 Intel 支援，再建 `x86_64-apple-darwin` 並確認所有原生庫及最終程式都有對應架構。兩者實測後才標示 Universal。[Rust 的 macOS 目標](https://doc.rust-lang.org/rustc/platform-support/apple-darwin.html) · [Apple Universal binary](https://developer.apple.com/documentation/apple-silicon/building-a-universal-macos-binary)
- 建議直接散布的 `.app` 裝入 DMG。發布前處理 Developer ID 簽章、Hardened Runtime、公證並附上票證，再在乾淨裝置驗證離線首開。建置及公證需要的工具和網路不算作一般使用者的前置條件。[Apple 公證要求](https://developer.apple.com/documentation/security/notarizing-macos-software-before-distribution/)

兩平台可評估由 [rusqlite 的 bundled 選項](https://github.com/rusqlite/rusqlite)隨核心建置 SQLite，鎖定來源版本、編譯選項與更新責任。使用者端的目標是無須另裝 Node.js、.NET、Rust、資料庫或瀏覽器。乾淨環境出現額外 runtime 提示、缺 DLL、簽章警告或必須啟動另一個服務，都須列出原因和受影響平台，重新評估封裝。

## 可以同步進行的工作

| 先後順序 | .NET 與共用工作 | Rust 桌面版未來驗證 | 擴大開發的必要證據 |
| --- | --- | --- | --- |
| 現在 | 固定系統規格、七個情境、契約範例及整合測試 | 只完成架構與[開發規格](../../specs/desktop/rust.spec.md) | 現行行為與提案界線清楚，資料相容範圍可查 |
| 第一次可執行驗證 | 以同一份預期值核對 .NET 行為 | 兩平台各以原生控制項完成空產品、同名切換、雙窗改名與重開 | 無額外執行環境、可復原、輸入及焦點可用，只有一筆改名成功 |
| 核心風險驗證 | 維持跨語言資料及失敗案例 | 驗證雙來源版本、回條恢復與實體檔案隔離 | SI-01 至 SI-03 的共同結果、舊版拒絕重送、無跨範圍寫入 |
| 擴充 | 新行為先補規格與可移植案例 | 按五組責任逐項實作並測量 | 逐項列出平台差異、尚缺功能和實測成本，再決定是否追求全部功能一致 |

兩條實作線可使用不同 worktree，契約變更由單一整合者核對。優先共用產品詞彙、測試資料與預期結果。避免為另一個執行環境提前抽換 .NET 的領域模型、UI 或儲存專案。若雙平台維護成本、資料交換或原生可及性無法滿足需求，就保留 .NET 服務為唯一寫入者，回到上表比較。不以未執行的速度、檔案大小或開發工期作決策。
