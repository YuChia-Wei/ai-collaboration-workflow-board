# Apple Silicon 原生桌面驗收

2026-12-31，[#30](https://github.com/YuChia-Wei/ai-collaboration-workflow-board/issues/30)。從含 P1 的 `origin/main`（`7d82f7f896931bd23e20f44fcb4e6986884638b6`）開始，最後驗證的產品提交為 `84ea298`。Apple M5 Pro，macOS 27.3.1（26C91），3024 × 1986 Retina，預設 1120 × 750 點內容區以 2× 顯示，系統注音（TCIM 104）。Rust 1.101.0，`aarch64-apple-darwin`，桌面 0.1.0 Release。只用本機合成資料，未使用個人 Framework、Azure DevOps 或共用 .NET 資料庫。

**AC02、AC05、AC06 已核對。AC01、AC03、AC04 仍有缺口。** 已能離線移卡、認領、重開與處理雙窗衝突。尚缺裸執行檔正常關窗、整機睡眠喚醒、實體觸控板及讀屏語音等證據。沒有更改整機網路或睡眠設定。

## 從新資料重跑

依 [Rust 交接](../guides/rust-development.md#兩個平台的實機清單)準備工具，從 `src/` 執行。使用 Node 24、Git 和 uv 選出的 Python（本次 3.14，合成提供者只用標準函式庫）。下列每次開窗均先完成該段操作，再以 ⌘W 關閉。保留同一終端的變數。

```sh
run="$(mktemp -d)"
py="$(uv python find --no-python-downloads)"
cargo build --locked --release -p board-desktop --bin board-desktop --bin wb-workspace
bin="${CARGO_TARGET_DIR:-target}/release"
node Tooling/Desktop/rust-package.mjs --output "$run/pkg"
ditto -x -k "$run/pkg/WorkflowBoard-Rust-aarch64-apple-darwin.zip" "$run/unpacked"
app="$run/unpacked/Workflow Board Rust.app"
exe="$app/Contents/MacOS/board-desktop"
plutil -lint "$app/Contents/Info.plist"
lipo "$exe" -verify_arch arm64
codesign --verify --strict "$app"
"$bin/wb-workspace" demo --output "$run/demo"
"$py" -I -B -X utf8 Tests/Board/WorkflowBoard.Desktop.Tests.Rust/workspace_cli.py \
  "$bin/wb-workspace" "$run/replica"
"$exe" --local-sprint --data-dir "$run/demo"
```

1. 在 AI 工作區看「清單 7 / 7 張」。選 Sprint 看板，本機產品的 Task 欄顯示兩張。點「設計無空位的提示」的「查看及移動」→ Active → 確認轉換。New、Active、Done 從 1、0、1 變成 0、1、1。待辦修訂 10 → 11，行事曆維持 1。
2. 回 AI 工作區 → 工作流與觀察 → 門診時段查詢 → 試用時段查詢 → 認領任務 → 確認。工作流修訂 10 → 11，任務由待處理變為已承接。再進 Sprint 仍見所選卡詳情，⌥← 返回工作流。關窗後用同一命令重開，從兩處核對進度。這裡區分同次切換的瀏覽位置與重啟後的業務資料。
3. 另建第二份 demo 做競爭測試。用 ⌘⇧N 開副窗，⌘加反引號切窗。在同一產品修訂 1 各填不同名稱，先後按 ⌘Enter。副窗成功，主窗保留原輸入、最新名稱和一則衝突提示，儲存停用。取消後重開，只有成功名稱、修訂 2，待確認 0，待辦 10、行事曆 1。SQLite 改名回條一筆成功、一筆 `revision_conflict`。同一路徑另起程序會顯示「工作區正在使用中」，關閉提示後退出碼為 1。

```sh
shasum -a 256 "$run/demo/desktop-rust.sqlite" "$run/replica/source-replica.sqlite" > "$run/before"
"$exe" --data-dir "$run/replica"
shasum -a 256 -c "$run/before"
"$bin/wb-workspace" verify --workspace "$run/replica"
```

兩來源共用原始識別 `demo-login`。原生「登入規劃」顯示「設計完成」，歷史「登入體驗」顯示「測試完成」。從檔案清單開啟 `docs/report.md`（8,425 位元組），首段有「驗證步驟」，下一段有「文件結尾」，再往後的按鈕停用。⌥← 返回後切至原生，只剩 `_native/state.json`。未見認領或 Sprint 寫入入口。關窗後兩庫 SHA-256 均不變，verify 回報原生與歷史各一、四檔、兩任務、兩成果、零問題。省略 Python 腳本最後的輸出目錄可另跑一次性毀損反例。

## 實機差異與限制

- **啟動與封裝（AC01）**。初版裸執行檔由終端啟動，取得練習區鎖，操作工具無法選取無 bundle 的程序，使用 TERM 結束。解壓版從終端以明確路徑啟動，⌘W 正常退出。離線測試只對該程序套用 `sandbox-exec -p '(version 1)(allow default)(deny network*)'`，未啟動配套服務。Finder 選中本機解壓的 .app 再按 ⌘O，進入預設空工作區，⌘Q 結束，未見阻擋提示。未測帶下載隔離標記的檔案。Finder 不帶資料目錄參數，請用終端重開指定練習區。
- **修正封裝**。原連結器簽章未包含 Info.plist 和資源，解壓後 codesign 回報 `code has no resources but signature indicates they must be present`。`718caa9` 在 Mac 主機對完整 Mac 測試包做 ad hoc 簽章。ditto 和 unzip 解壓皆通過嚴格驗證，另改動一份解壓副本的 THIRD-PARTY.txt 後驗證如預期失敗。最終 ZIP SHA-256 為 `bca9f1f4e9185fb3c61169b135be6849f474e6e2a817ec8f92b742403b81cf41`，解壓的 Mach-O 為 `9fa45917ffe91ce52100556959ab966cf05515283714e84a397572ee798b5159`，與封裝摘要一致。LICENSE 與 THIRD-PARTY.txt 在 Resources 內。216 個第三方套件中有 9 項列在 licenseReview，未做正式授權審查、Developer ID 簽章或公證。
- **注音（AC04）**。⌘N 後焦點在產品名稱。按 S 再退格，原本仍留「ㄋ」。AppKit 清除組字時經 egui-winit 只收到 Disabled。`61f5ebc` 補回清除動作，保留後續 Commit。修正後產品表單和副本搜尋欄都能清空，搜尋結果恢復兩筆。按 S、U、3、C、L、3，再按 Enter，欄位只出現一次「你好」，沒有送出。此輸入法按 Esc 也送出 Commit 到欄位，點表單取消後產品數不變。候選窗位置未確認。
- **視窗和讀屏（AC03、AC04）**。原本同產品兩窗標題相同。`84ea298` 讓 Mac 的副視窗 1、2 在產品、改名和 Sprint 可辨，⌘W 逐窗關閉能回原工作流。⌘⇧H 可切換高對比與標準對比。Tab 能移至儲存，空名稱儲存後輔助使用樹出現一個錯誤節點，焦點回產品名稱。短暫啟用 VoiceOver，語音焦點落到操作工具的系統對話框，無法判定看板名稱、按鈕及錯誤是否正確且僅朗讀一次。已還原為關閉。
- **拖放（AC04）**。自動操作從把手、標題及卡片留白拖到 Active 均未開確認框。診斷顯示按下時僅有原處座標，直到放開才出現目標座標。具中間移動事件的 [egui 案例](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/tests/support/sprints.rs)通過。已送出捲動操作，未能據此判定實體觸控板體驗。待以實體裝置重試，勿將沒有連續移動的點放直接視為拖曳。

## 桌面情境與證據層次

依 [DT-01～11](../specs/tests/desktop.test-spec.md) 分列。部分通過只涵蓋列出的步驟。

| 情境 | 結果 | 已核對與未涵蓋範圍 |
| --- | --- | --- |
| DT-01 | 部分通過 | 原生終端、Finder、程序禁網與重開如上。未測乾淨機安裝、首次可操作時間及正式發行。 |
| DT-02 | 部分通過 | 原生同名選取、不同草稿、關閉副窗及返回。未在實機刻意延遲查詢。 |
| DT-03 | 通過 | 雙窗競爭、拒絕第二程序、核對回條及重開。 |
| DT-04 | 部分通過 | 核心通過中斷、待確認和重送，實機取消未送草稿。未讓整機休眠再喚醒。 |
| DT-05 | 修正後部分通過，受環境限制 | 真實注音、Tab、對比、Retina、視窗名稱及錯誤焦點如上。語音、候選窗和實體手勢待驗。 |
| DT-06 | 部分通過 | 核心拒絕舊視窗動作，原生 32 輪關窗完成。未跑平台記憶體診斷，沒有跨語言 UI 介面。 |
| DT-07 | 部分通過 | selection_window 通過拒絕、固定、重啟、解除和歷史。未另改 v3 期待值做反例。 |
| DT-08 | 核心部分通過 | 身分綁定、撤權、交接回條。未做 Mac 雙身分實機交接。 |
| DT-09 | 核心部分通過 | 還原、竄改、競爭及中斷。未重跑跨實作雙向交換。 |
| DT-10 | 核心部分通過 | 未知格式、升級回滾及離線備份。未實機驗證滿碟、降版和解除安裝。 |
| DT-11 | 部分通過 | 原生範例七組含排程、交付、觀察與固定來源。實機 P1 結果如上，拖曳未能完成。 |

## 本機回歸

- Rust 核心和 UI 分開執行[交接指令](../guides/rust-development.md#兩個平台的實機清單)。fmt、check、全功能 Clippy、Release 建置和架構檢查通過。無預設功能 191 項、預設工作區 316 項，均零失敗、零忽略，兩組重疊。Rust 工具的 Node 測試 34 項通過。
- 原生視窗範例 window_check、registry_check、selection_window、usage_check、viewport_lifetime --workspace 32 均通過。這些程式開啟真實視窗，內部事件無法替代系統輸入和讀屏。
- Rust Release API 直接 HTTP 的 PR-01～03 與唯讀拒絕通過。指定 board-api 的 Gateway／瀏覽器驗收 13 支通過，兩支依賴 .NET 結構的腳本不在此組。
- .NET 對照保留。從 src 執行 npm run build 和 npm test。首次 Avalonia 旅程缺少 InspectionChildren（372/373），未改 .NET，重跑和最終版皆 373/373，Node 60 項、驗收 15 支通過。最終建置零警告、零錯誤。未執行託管 CI 或其他平台實機測試。
