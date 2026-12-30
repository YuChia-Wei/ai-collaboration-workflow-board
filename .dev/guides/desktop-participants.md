# 在受管理工作站交接一份工作

Rust 桌面預設由本機擁有者操作。若要讓另一位執行者接手任務，或讓文件作者以外的人核准定稿，管理者可以預先指派一個工作範圍。參與者在同一部受監督的工作站上輪流操作，每次開一個原生視窗。全程使用本機 SQLite，不需要 Web API、網路或 .NET。

**信任範圍**　適用於擁有者控制工作站與資料檔、管理者能核實身分並當面交接的場合。憑證檔持有人可以在有效期間內使用該項指派。作業系統帳號、可執行檔、時鐘及資料庫都必須可信。可自行啟動一般模式、複製憑證或直接讀寫資料檔的人仍能越過畫面限制。不要把同一帳號交給不受信任的人，也不要把審閱紀錄當作不可否認的電子簽章。需要相互隔離的 OS 帳號或遠端存取時，請另外設計及驗收。

## 先取得識別

1. 由擁有者在原工作區建立產品及工作。記下產品 UUID、工作識別，若是可攜紀錄也記下 namespace。作業前先關閉全部擁有者視窗。
2. 從 `src/` 執行下列指令。Windows 的執行檔為 `target\release\board-desktop.exe`。省略 `--data-dir` 會用[預設桌面位置](../../src/README.md#rust-原生桌面)。受託模式需要既有工作區的資料庫與鎖定檔，指定全新目錄會停止開啟。

```sh
./target/release/board-desktop --participant --data-dir "<原工作區的完整路徑>"
```

3. 將登入頁的 `desktop-…` 工作區識別交給管理者。介面只接受憑證檔路徑。`--participant` 要放在第一個參數，不能用旗標指定姓名或角色。另一程序持有工作區時會拒絕開啟。
4. 管理者應依人員維護穩定的 `subject_id`，以不同 `binding_id` 區分各次指派。確認核准者沒有在這份工作寫過文件。即使是不同的檔案、歷史版本或不同的憑證，也不能將同一位作者另立身分來通過獨立性檢查。

## 產生並交付一把憑證

每項指派在私有目錄或可卸除媒體建立一個新檔。產生 32 個安全隨機位元組，編碼成 64 個小寫十六進位 ASCII 字元，可結尾一個 LF 或 CRLF。管理者只將這 64 個字元的 SHA-256 小寫十六進位摘要放進設定。勿將金鑰、金鑰檔或實際設定放進 Git、命令列參數、截圖或操作紀錄。不要用人類密碼代替隨機值。

Linux 或 macOS 可在空的私有目錄中執行以下指令。複製輸出的 64 位摘要，不含工具附加的標籤。

```sh
(
  set -Ce
  umask 077
  openssl rand -hex 32 > participant.key
  tr -d '\r\n' < participant.key | openssl dgst -sha256
)
```

Windows 可在只允許指定管理者和操作者存取的私有目錄中使用 PowerShell 7.2 以上版本。

```powershell
$bytes = [System.Security.Cryptography.RandomNumberGenerator]::GetBytes(32)
$ascii = [Text.Encoding]::ASCII.GetBytes([Convert]::ToHexString($bytes).ToLowerInvariant())
$file = [IO.File]::Open((Join-Path $PWD 'participant.key'), [IO.FileMode]::CreateNew)
try {
    $file.Write($ascii, 0, $ascii.Length)
    [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($ascii)).ToLowerInvariant()
} finally {
    $file.Dispose()
    [Array]::Clear($ascii, 0, $ascii.Length)
    [Array]::Clear($bytes, 0, $bytes.Length)
}
```

以受控方式將檔案交給受託者。選檔器可能留下最近開啟路徑，檔名不應含機密。程式以可清除的緩衝區讀入，不將憑證、路徑或摘要當成待確認意圖或業務資料保存。登入後移除媒體不會結束已驗證的工作階段，離席前必須關窗。

## 由管理者安裝設定

以下為資料形狀，請換成實際識別、短期 UTC 到期時間及兩把不同的憑證摘要。無法解析、有不明欄位、版本錯誤、重複綁定識別或重複憑證時，整份設定都不授權。過期指派不能登入。設定缺失時同樣拒絕，受託視窗不會切回擁有者模式。

```json
{
  "version": 1,
  "bindings": [
    {
      "workspace": "desktop-9ab6a877-dac1-49eb-b1d5-8604d49ab704",
      "product": "95e907b2-6935-4435-9d40-be5d65dbdcc5",
      "workflow": "notice",
      "subject_id": "alice",
      "binding_id": "notice-exec-1",
      "grant": { "role": "execute", "kind": "human" },
      "expires_at": "2027-01-01T00:00:00Z",
      "token_sha256": "<第一把憑證的摘要>"
    },
    {
      "workspace": "desktop-9ab6a877-dac1-49eb-b1d5-8604d49ab704",
      "product": "95e907b2-6935-4435-9d40-be5d65dbdcc5",
      "workflow": "notice",
      "subject_id": "bob",
      "binding_id": "notice-review-1",
      "grant": { "role": "approve", "namespace": "clinic" },
      "expires_at": "2027-01-01T00:00:00Z",
      "token_sha256": "<第二把憑證的摘要>"
    }
  ]
}
```

- 工作區為 `desktop-` 加標準小寫 UUID，產品為非零 UUID。工作、受託人、綁定及 namespace 各用 1 至 160 個 ASCII 英數或 `._-` 字元，第一個字元為英數。保留 `constructor`、`prototype`、`__proto__`。人員識別不得為 `local-owner` 或以 `desktop-` 開頭。綁定不得為 `desktop-owner` 或 `local-board`。
- `execute` 僅限指定產品的一個協作工作流，`kind` 可用 `human` 或 `agent`。可查閱工作與文件、承接、回報、交回、標記阻塞或完成任務。每次執行仍核對工作修訂與承接者。
- `approve` 僅限指定產品、一個 namespace 及一份可攜工作紀錄。可檢視文件及核准最新定稿，不能修改原文、代表作者核准或處理其他工作。一般擁有者不具有這項核准權。
- 上例兩筆的 `notice` 分別指協作工作流與可攜紀錄。兩個領域識別重名不會使權限或修訂互通。

設定上限為 256 KiB 的 UTF-8 JSON。由管理者在受保護的位置安裝，僅授予必要的讀取權限。以完整檔案替換或單次更新登錄值，避免讓程序讀到半份設定。

| 平台 | 固定讀取位置與保護 |
| --- | --- |
| Linux | `/etc/workflow-board-rust-access.json` |
| macOS | `/private/etc/workflow-board-rust-access.json` |
| Windows x64 | `HKEY_LOCAL_MACHINE\SOFTWARE\WorkflowBoard\RustDesktop` 的 `Participants` 字串值（REG_SZ），內容為完整 JSON。限制機器層級登錄機碼只由管理者寫入，程式不讀 HKCU。 |

Unix 的直接父目錄及檔案必須由 UID 0 持有，不可讓群組或其他使用者寫入。檔案必須是一般檔、只有一個硬連結，不接受符號連結。桌面使用者必須讀得到。勿為了安裝變更系統目錄權限。Windows 另須由管理者核對機碼的 ACL。

## 執行、復原與撤權

1. 受託者選「瀏覽…」或輸入憑證檔完整路徑，按「驗證並開啟」。核對自己的識別、產品、工作和期限。核准文件前先檢查作者、最新內容、修訂和摘要，再選「核准定稿」及「確認核准」。選「返回核對」不會送出。
2. 成功或拒絕都要檢查回條。中途退出時，以同一受託身分重開並選「查回決定」。只有查無原決定時才提供「原樣重送」。核對結果再按「確認回條並繼續」。同一工作區、產品、工作、綁定、人員、角色和執行種類或 namespace 才能讀取該意圖。擁有者和其他受託者都不會接收這筆要求。
3. 換人前選「登出並關閉」。畫面暫停三秒以上或視窗重新取得焦點時，先隱藏內容，重新核對授權後再顯示。閒置五分鐘或授權失效會結束此工作階段，未送出的草稿會捨棄。已提交的操作仍保留。重新登入須另開程序。
4. 撤銷時移除該項指派，遺失憑證時換新摘要。每次資料操作重新核對設定，提交前會先保存意圖再檢查一次。畫面正常運行時約每三秒經工作佇列查核，繁忙或系統暫停時可能延後。撤權不能回滾已通過檢查並送出的操作。若仍需復原，請先確認本人，再以相同範圍更換憑證及期限。不要把原綁定轉交他人。
5. 備份副本保留相同工作區識別，請依相同權限保護。單一 namespace 的[可攜匯出還原](../design/rust-board.md#dt-09-單一-namespace-交換)不授予原機器的存取權。

## 交接進度與證據

1. 第一位執行者認領後，可多次選「回報進度」。若有證據，輸入摘要、結果、限制及需固定的文件版本。識別碼留空會自動產生，也可以使用英數開頭的識別碼。同一碼已存有其他內容時不能覆寫。
2. 觀察時間可留空，或使用 `2026-12-01T12:00:00.000Z` 這類 UTC 格式。只有當下觀察才用「填入現在時間」。回報時間由儲存層另外記錄。
3. 選「交回任務」，填入已完成、待處理和下一步，確認回條後關閉。後一位執行者使用自己的憑證認領，確認承接代次、最新回報者與證據。如果需要加入成果文件，先關閉，由工作區擁有者在一般模式寫入，再由執行者重新登入。
4. 「完成任務」需逐項說明條件如何達成。用「引用已存證據」逐一選取前次或其他觀察，若同時新增證據，可取消不適用條件的「引用新證據」。證據本身的限制與整份成果的限制分別填寫。依任務要求選取成果文件版本，確認後可分開核對進度和成果的作者。

## 開發驗證

在 `src/` 下執行。前兩個指令只需核心和工作區，第三個使用無視窗的 egui 及 AccessKit 操作。

```sh
cargo test --locked -p board-desktop --lib --no-default-features participant
cargo test --locked -p records-tests --test portable
cargo test --locked -p board-desktop --lib participant
```

在支援非特權使用者命名空間的 Debian x64 上另備 Node 24、bubblewrap、Xvfb、xauth、xdotool、xsel 和 Mesa，依[原生桌面建置說明](../../src/README.md#rust-原生桌面)還原相依。下列測試將一次性設定唯讀掛入隔離程序，不讀寫主機的管理設定。

```sh
cargo build --release --locked -p board-desktop
cargo build --release --locked -p desktop-tests --example desktop-participants
node Tests/Board/WorkflowBoard.Desktop.Tests.Rust/participants-linux.mjs target/release
```

[斷網鍵盤測試](../../src/Tests/Board/WorkflowBoard.Desktop.Tests.Rust/participants-linux.mjs)檢查無效憑證、取消關閉後返回、確認前無寫入、審閱者與修訂、強制終止後原回條、正常確認、撤權，以及程序暫停時撤權再恢復。同一指令接續以[兩位執行者交接任務](../../src/Tests/Board/WorkflowBoard.Desktop.Tests.Rust/handoff-linux.mjs)，只在隔離的顯示器貼入合成文字。另由擁有者在 1120 × 750 的預設視窗選「工作流與觀察」和「寫入文件」。這兩次點選依賴 Linux 預設字型與縮放。

Windows 和 macOS 仍需在受管測試機上逐項確認安裝權限、登入、輸入法、讀屏、鎖定、喚醒與交接，另見[驗收證據與平台限制](../design/rust-board.md)。

### 把已核准的紀錄交給兩套後端

先依[跨實作驗收](../../src/README.md#跨實作驗收)建置 .NET 參考後端，並完成上一節的建置。從 `src/` 執行以下指令。這一組需要 .NET 環境來執行參考程式，前面的純桌面驗收可單獨跑。

```sh
cargo build --release --locked -p board-api
cargo build --release --locked -p desktop-tests --example desktop-transfer
node Tests/Board/WorkflowBoard.Desktop.Tests.Rust/participants-linux.mjs target/release \
  --api "$PWD/target/release/board-api" \
  --reference "$PWD/Board/Presentation/WorkflowBoard.WebApi/bin/Release/net10.0/WorkflowBoard.WebApi"
```

驗收先完成上述原生核准與撤權，經 Workspace 匯出，移開來源庫，再分別用新目錄及新憑證啟動兩個後端。[同一份比對程式](../../src/Tests/Conformance/LocalRecords/review.mjs)對兩者各驗三份竄改、合法還原、舊憑證失效、原回條及新身分續寫。桌面程序不與任一後端連線。
