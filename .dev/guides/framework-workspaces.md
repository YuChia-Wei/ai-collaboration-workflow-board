# Framework 本機副本與練習區

[Windows 隨包操作指南](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/WORKSPACES.md) · [來源副本規格](../specs/source-catalog/replica.spec.md) · [互動圖](../design/board-journeys.md#framework-workspaces) · [Rust 交接](rust-development.md)

Windows 解壓後從 PowerShell 使用 `wb-workspace.exe`。macOS、Linux 可直接編譯同一套指令。這次交付涵蓋 [#24](https://github.com/YuChia-Wei/ai-collaboration-workflow-board/issues/24) 的本機單專案批次，不會替使用者安裝 Framework、啟用 Skill、排程同步或變更遠端資料。

## 先選要做的事

| 目的 | 入口 | 可以改動什麼 |
| --- | --- | --- |
| 熟悉 AI 工作與 Sprint | `demo --output <新目錄>`，接著 `board-desktop --local-sprint --data-dir <新目錄>` | 一個全新的本機產品。七張卡、一個 Sprint、一個已連結的工作流，四項任務可續作。每次建立各有獨立識別與回條。 |
| 確認來源範圍 | `framework --python <解譯器> --root <來源根目錄> --config <設定檔> --output <新目錄>` | 唯讀列出各類數量與批次指紋。預覽不傳輸文件，也不建立工作區。 |
| 保存原文 | 沿用上一步參數加 `--apply <預覽指紋>` | 只建立新的副本工作區。任何現有輸出都拒絕覆蓋。來源異動後需重新預覽。 |
| 重新核對或查閱 | 關閉視窗後執行 `verify --workspace <副本>`，再以 `board-desktop --data-dir <副本>` 開啟 | 驗證與桌面都讀同一份本機副本。檔案須經另存才能寫到使用者指定的新位置。 |

所有 CLI 路徑都用絕對路徑，輸出父目錄須存在。範例與副本可以同時開啟，各自獨占自己的資料夾。若要重來，以新名字建立另一份。副本視窗沒有規劃、認領、受託或 Sprint 寫入入口。請勿直接把來源資料夾指定給桌面。

## 在 Mac 或 Linux 從原始碼練習

從 `src` 開始，按[平台手冊](../../src/README.md#rust-對照版)準備編譯環境。將 `DEMO_ROOT` 設成已存在、只有自己能存取的絕對目錄。第一次執行後記下印出的目錄，下次只需最後一行。

```sh
: "${DEMO_ROOT:?請先設定練習區的父目錄}"
cargo build --locked --release -p board-desktop --bin board-desktop --bin wb-workspace
bin="${CARGO_TARGET_DIR:-target}/release"
demo="$DEMO_ROOT/Practice-$(date +%Y%m%d-%H%M%S)"
"$bin/wb-workspace" demo --output "$demo" && printf '%s\n' "$demo" &&
  "$bin/board-desktop" --local-sprint --data-dir "$demo"
```

只需要 CLI 時可建置 `cargo build --locked --release -p board-desktop --bin wb-workspace --no-default-features`。目前 macOS 和 Linux 的桌面封裝只交付圖形程式。Mac 實機驗收時，核對中文字、縮放、搜尋輸入法、觸控板捲動、鍵盤返回與關閉重開後的修訂。CI 編譯與封裝結果無法驗證這些操作。

## 來源與驗證邊界

1. 明確指定可信任的 Framework 原始碼、Python 和 Git。先用 `uv python find --no-python-downloads` 定位環境，再依來源版本核對執行期套件。若需 YAML，對該解譯器執行 `uv pip show --python <路徑> PyYAML` 並直接測試 `import yaml`。匯入程序不下載套件。這個入口支援來源庫下的 `src/skills/workflow-records/tools/workflow_records`，版本若變更先在隔離區重驗。
2. [子程序](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/src/workspaces/framework/bridge.py)使用隔離模式、停寫 Python 位元碼，只接受 `find`、`context`、`source-list`、`source-read` 和 `source-chunk`。來源以 `local`、`framework-workflows`、`ai-collaboration-framework` 鎖定。檢查設定後把該程序的 SQLite 連線收窄成指定檔案、`mode=ro` 並啟用 `query_only`。Git 只供來源程式確認本機提交。程序會執行來源程式碼，不能把這些限制當作執行不可信程式的沙箱。
3. [來源清單](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/src/workspaces/framework/catalog.rs)分頁讀取，按種類區分 `aicf-native`、`aicf-archive` 及 `aicf-index`。顯示原始識別，使用映射識別定位，並核對原生工作、來源修訂、manifest 與狀態檔。指紋涵蓋範圍、所有排序後的映射識別、版本及 manifest 雜湊，不含個人路徑。每批上限 10,000 個單位，單位及分塊上限依[既有契約](../../src/BC-Contracts/SourceReplica/README.md)。
4. [發布程序](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/src/workspaces/framework/publication.rs)在新目錄旁暫存，按既有副本命令傳送清單與分塊，再逐一驗證、公布並確認回條。最後重讀清單，關閉寫入連線，以桌面唯讀模式重開並逐份核對。全部成功才把暫存目錄改為指定名稱。來源不是跨時間的鎖定交易，複製過程的衝突靠修訂及內容核對偵測，成功只代表所選批次。中斷後另建新批次，目前沒有跨程序續傳。
5. 離線副本使用 `source-replica.sqlite`，普通桌面使用 `desktop-rust.sqlite`。同一目錄出現兩者會拒絕開啟，保留 `workflow-rust.lock` 供排他使用。唯讀連線不初始化、不升級資料庫。這是應用程式的存取限制，沒有提供磁碟加密或抵抗本機管理員的保護。
6. [離線驗證](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/src/workspaces/framework/reader.rs)核對已發布範圍、內容與指紋。無法解讀的文件仍保留原始位元組，查閱時顯示問題與路徑。不可把「來源工作已完成」「所有檔案完整」「任務全部成功解讀」當成同一個結論。

來源、回條、匯入內容與驗證輸出皆留在使用者選定的本機範圍。工作區和個人驗證報告不進 Git、發行檔或 CI。回報故障請提供工具版本、錯誤代號與能否用合成資料重現。避免附上設定檔、PAT、截圖中的私人內容或原始工作檔案。

## 維護者驗收

[Apple Silicon 驗收紀錄](../design/rust-macos.md#從新資料重跑)示範如何將下方 Python 腳本的第二個參數設為新的絕對輸出目錄，保留合成副本供視窗操作。原生與歷史工作共用同一原始識別，切換時可核對不同成果與分段文件。

在 `src` 執行。前兩項只需要 Rust。第三項使用前述 Python 環境搭配 Git，建立一次性的合成來源及 SQLite，包含嘗試寫入、非指定連線、私密環境變數隔離、改動後拒絕驗證。最後一項需要桌面建置環境。

```sh
cargo test --locked --release -p board-desktop --no-default-features --bin wb-workspace --test workspaces
cargo build --locked --release -p board-desktop --no-default-features --bin wb-workspace
"$(uv python find --no-python-downloads)" -I -B -X utf8 Tests/Board/WorkflowBoard.Desktop.Tests.Rust/workspace_cli.py "${CARGO_TARGET_DIR:-target}/release/wb-workspace"
cargo test --locked --release -p board-desktop --test navigation replica
```

Windows 解壓驗收另執行 [windows-native.ps1](../../src/Tests/Board/WorkflowBoard.Desktop.Tests.Rust/windows-native.ps1)。檢查同一份合成範例的本機 Sprint、任務認領、重開與離線切換。驗證真正的個人來源時，只在授權的本機使用上述預覽和核對流程，先後比對來源檔案與副本指紋，分開記錄來源異動和副本損壞。
