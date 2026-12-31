# Workflow Board · Windows x64 測試版

請在符合公司政策的本機資料夾解壓整個 ZIP。這是未簽章的測試版本，遇到系統或公司政策封鎖，請保留提示交由管理者確認。請勿停用安全防護。沒有安裝程式，也不需要 .NET、Node、MCP 或常駐服務。原生視窗需要可用的 OpenGL 驅動。

本版支援地端 Azure DevOps Server，開發與驗收使用合成資料。GitHub Issues 與 Projects 的唯讀連線目前在 .NET 版。若電腦資源有限，可單獨使用 Sprint 視窗，或只在需要時呼叫 CLI。兩者都不會在背景定時同步。

## 從模擬看板開始

雙擊 `board-desktop.exe`，在工作區左側選「Sprint 看板」。只需要 Azure DevOps 時，在解壓後的資料夾使用 PowerShell 執行以下指令，便能省去開啟本機產品工作區和 SQLite 的步驟。

~~~powershell
.\board-desktop.exe --sprints
~~~

1. 看到「離線模擬」後，選 #101 User Story 或 #102 Bug 的「快速開 Task」。也可以在單號欄查 #104，核對跨迭代的情況。看板搜尋支援標題、編號、狀態、指派人和標籤。按 F5 重新讀取。
2. 預設 `be` 範本有 `[BE] 開發` 和 `[BE] 測試`，兩筆都帶 `BE`。開單優先採目前迭代來源的當期，沒有當期才沿用父項。Area 沿用父項，指派人可在範本指定，否則沿用父項。可統一指派、逐筆修改欄位、填工時或取消勾選。指派人留白會省略該欄位。
3. 按「預覽 Task」核對目標、父項、迭代、Area 與欄位。確認後才會建立。試 #103 可以看到已關閉的開發工作仍會略過。篩選只影響當期看板，判重會讀取父項的全部直接子 Task，含其他迭代，移除首尾空白並忽略大小寫。已有的子項保持原值。
4. 「編輯範本」可修改 `templates.json`。範本代號 `id` 和各列的 `key` 須唯一，使用英數、連字號或底線。每份可有 1 到 20 列，`parentTypes` 支援 `User Story` 和 `Bug`。標題及說明可使用 `{id}`、`{title}`。選填欄位為 `assignedTo`、`remainingWork`、`activity` 和 `description`，說明以純文字輸入。範本不應包含任何密碼。

### 看板操作

- **找單**　按 `Ctrl+F` 搜尋目前清單，按 `Ctrl+G` 輸入單號後按 Enter 查單。按 `F5` 重新讀取。縮小視窗時，導覽移到上方。
- **依父項**　每張 Story 或 Bug 下方一次顯示三張符合條件的 Task。按 Task 編號看詳情。查閱 Epic、Feature 和 Task 時，可以接著看上層或直接子項。
- **狀態看板**　依每張工作項目自身的狀態分欄。可從 Story 或 Bug 直接快速開 Task。「本期無 Task」只涵蓋目前迭代。預覽仍會核對其他迭代。
- **跨迭代總覽**　只看專案的 Epic、Feature。在完整桌面版選「迭代工作」回到先前迭代，獨立視窗選「Sprint 看板」。
- **編輯範本**　可改名稱、加減 Task 列、改標題、標籤及指派人。勾選「沿用父項指派人」會使用父項的人員。取消勾選並留白時，送出會省略指派人。切換「進階 JSON」可編輯其他欄位，儲存後同版 CLI 也會使用。只想調整這次開單時，在快速開單畫面修改即可。
- **預覽與返回**　至少勾選一列才能預覽。預覽會區分新增、略過與待核對。可返回修改後再次預覽。離開前請確認是否要捨棄尚未送出的修改。

### 切換工作、讀取討論

完整桌面版從左側切換「AI 工作區」及「Sprint 看板」，各自保留分頁、篩選與已開啟的項目。Rust 窄視窗在頂端切換。看板的「資料來源」可切換 Azure DevOps 與本機產品。

選「本機產品」會使用 AI 工作區目前選取的產品。可依 Sprint、未排期、類型與關鍵字篩選，在狀態欄拖曳後確認轉換。從本機 User Story 新增 Task，先帶入父項的 Sprint，儲存前能改選。本機 Bug 維持獨立項目。尚未選取產品時，可回到 AI 工作區建立範例產品。單獨啟動 Sprint 時不會開啟本機工作區。Azure 的離線模擬資料與本機產品各自獨立。

本機工作流可用「依清單」或「狀態看板」查閱，開始、暫停與完成仍須使用工作流本身的命令。

按標題、單號或「查看」會開啟詳情。可讀取說明、重現步驟、驗收條件與討論，查看上層及直接子項。留言按新到舊分頁，每次最多 20 則。說明與留言以純文字顯示，不載入外部圖片或執行 HTML。讀取討論失敗時，可保留詳情並單獨重試。

按滑鼠側鍵「上一頁」、`Alt+←` 或鍵盤瀏覽器返回鍵，可從子項回到上一張單，再返回原看板。尚未送出時，從預覽返回可繼續編輯。修改過的 Task 草稿會先詢問是否捨棄。

### 移動單張卡片

按住卡片的標題、握把或空白處就能拖曳。有 Task 的父卡也能整張拖，按住子卡則只移動那張 Task。浮動卡片跟著游標顯示類型、單號和標題，放開前可按 Esc 取消。鍵盤操作可用「移動…」選擇方式與目標。唯讀連線不能移動。按「＋ 快速開 Task」進入可核對的開單畫面，確認建立前不會送出。

| 目的 | 操作 | 影響範圍 |
| --- | --- | --- |
| 變更狀態 | 在「狀態看板」拖到另一欄，或選「變更狀態」 | 單張工作項目，仍受流程與必填欄位限制 |
| 調整順序 | 放在同層卡片的上半或下半，或選「調整順序」及前後位置 | 同一父項、迭代、狀態及相容層級。計算位置時包含被篩選隱藏的同層項目 |
| 更換父項 | 在「依父項」拖到相容的新父項，或選「更換父項」 | Task 可移到 Story 或 Bug，Story 或 Bug 可移到 Feature，Feature 可移到 Epic。保留原迭代、Area 和其他連結 |
| 移至 Sprint | 拖到上方的「移至 Sprint」後選迭代，或從「移動」選取 | 只改這張單的迭代，不連帶移動子項 |

在全新的模擬資料夾，先試著把 #102 從 New 拖到 Active，再切到「依父項」把 #202 從 #101 移到 #102。離線直接拖放的變更只會寫入該版的模擬檔案。若要試同層排序，可先在 #102 用範本建立兩張 Task，再拖曳這兩張同狀態的 Task。

**實際寫入**　僅在指定測試專案啟用「可建立 Task 與移動卡片」。移動前核對專案、單號、操作及目標，勾選本次確認後才會送出。狀態、父項及迭代變更會重查修訂並先驗證。排序 API 不提供相同的版本測試，程式會先重查順序，讀不到排序欄位時拒絕送出。請避免同時排序。遇到逾時或結果不明，先到 Azure DevOps 查核並重新整理，勿直接重送。CLI 的範本開單指令不會移動現有卡片。

## 公司環境先用唯讀

先在「連線設定」選「實際連線 · 唯讀」。有兩種集合網址填法，只需擇一。

| URL 或集合網址 | Collection |
| --- | --- |
| `https://server:8443/tfs` | `DefaultCollection` |
| `https://server:8443/tfs/DefaultCollection` | 留空 |

保留公司原本的虛擬路徑，不要加專案、`_apis`、帳密或查詢參數。路徑中的 `v2` 與 REST 版本分開。Server 2022 可先試 `7.0`，也可選 `6.0` 或 `7.1`。

1. 確認網址後再輸入 PAT。程式會以 HTTPS 自動讀取可見專案。尚未選專案時按「測試連線」會立即檢查集合與專案清單。
2. 選好專案後按「測試連線」。程式只會讀取專案預設迭代，顯示迭代數量或錯誤。零筆表示可讀取但尚無迭代。測試不會儲存設定、取得寫入權限或開單。
3. 如果沒有列舉專案的權限，勾「手動輸入」填專案名稱後測試。套用前請核對集合與專案，連線設定無需指定團隊。舊版曾選團隊的設定，首次重新套用時請再輸入 PAT。
4. 修改網址、集合、版本或連線模式會清掉正在輸入的 PAT。舊連線的 PAT 不會自動拿去列出其他專案。

### 在看板找工作項目

- **迭代與 Area**　預設讀取專案的當期迭代。若找不到要看的 Sprint，按「其他迭代來源」才會載入團隊，選取後只切換迭代清單。團隊可以對應多個 Area。看板依所選迭代的完整路徑讀取同一專案中有權查看的項目，查詢用的 WIQL POST 不會修改資料。
- **組合篩選**　展開 Area 或指派人下拉選單後，直接選值或在清單內搜尋。可依部分名稱、帳號或「未指派」篩選。選完整 Area 會包含子區域。每張單都要同時符合類型、Area、指派人與搜尋文字。子 Task 符合時會保留 Story 或 Bug 作為參考，隱藏不符合的其他 Task。「清除篩選」會回到完整清單。篩選在本機執行，按 F5 才重新讀取。
- **Epic 和 Feature**　當期看板會補讀最多三層可見上層，並標出不同迭代的上層。選「跨迭代總覽」可獨立讀取專案內這兩種類型。一次最多 10,000 張，超出時請改查單號。「查單」也支援 Task。Epic、Feature 和 Task 的詳情是唯讀，快速開 Task 仍限 User Story 和 Bug。
- **離線練習**　新模擬資料中，查 #90 可看到 Epic 的子項 #91 Feature。搜尋 Area「前端」及指派人「lee」會找到 #202 和它的父項 #101。曾經在舊版模擬開單的資料夾會保留原資料。
- **本次 PAT**　未勾選儲存時，套用的 PAT 只留在同一個執行中工作區的記憶體。回工作區再開看板可沿用。切換連線須重新輸入，關閉程式即失效。共用電腦可先按「清除本次 PAT」，已送出的請求仍可能完成。這不會撤銷伺服器權杖。另開的程序、另一個版本與 CLI 不能取用這份記憶體。

### 權限與安全

- 使用限期、最小權限的個人存取權杖（PAT）。唯讀先用 Work Items Read。若要讓同一個 Windows 帳號的 CLI 存取，可以勾選「儲存至 Windows 認證管理員」。其他在該帳號下執行的軟體也可能使用其憑證，請依公司政策決定。已儲存的 PAT 限原有連線設定使用。選回模擬並套用可移除儲存的認證，撤銷權杖仍需至 Azure DevOps 辦理。
- 套用後核對當期、Story 和 Bug 的編號、直接子項與預覽。應用程式使用 Windows WinHTTP 自動 Proxy、正常 HTTPS 憑證驗證，拒絕自動轉址。若公司僅接受 HTTP、登入頁轉址或需要額外的 Proxy 憑證，請先詢問管理者。
- 在獲准的測試專案才切換「可建立 Task」，重新輸入具 Work Items Read & Write 權限的 PAT 並明確勾選。先只選一筆，確認父子關聯、指派、Area、迭代和標籤。自訂工作項目類型及額外必填欄位可能讓伺服器拒絕驗證。

## 用 CLI 套用相同範本

`board` 和 `portfolio` 可加 `--area`、`--assignee`、`--type`。CLI 只輸出直接符合的項目，不附帶未命中的父項。`show` 可讀取單一項目與可見直接子項。建立 Task 的指派參數仍用 `--assign`。

只把必要的單號和選項交給 AI。請確認公司允許資料離開本機的範圍。CLI 會輸出實際工作項目、路徑和人員資料，切勿把含敏感資料的輸出直接貼到外部服務。此工具本身不呼叫 AI。

~~~powershell
.\wb-sprint.exe profile
.\wb-sprint.exe templates
.\wb-sprint.exe iterations
.\wb-sprint.exe board
.\wb-sprint.exe board --area '澄河\預約服務' --assignee 'lee' --type Task
.\wb-sprint.exe portfolio --type Feature
.\wb-sprint.exe show 91
.\wb-sprint.exe show 102
$selection = @('102', '--only', 'test', '--template', 'be')
$preview = .\wb-sprint.exe preview @selection | ConvertFrom-Json
$preview | ConvertTo-Json -Depth 8
~~~

請核對 `scope`、`parent` 和 `tasks` 並確認 `canWrite`。若有 `needsReview`，先按下方說明處理。完成核對後，沿用相同參數並提供這次預覽的確認碼。改動資料後請重新預覽。

~~~powershell
.\wb-sprint.exe apply @selection --confirm $preview.confirmation
.\wb-sprint.exe show 102
~~~

`--only dev,test` 可依代號選列，也可使用 `--assign`、`--area`、`--iteration` 指定欄位。`board <iteration-id>` 使用團隊迭代 GUID，開單的 `--iteration` 使用完整迭代路徑。禁止以參數、環境變數、範本或聊天傳入 PAT。CLI 預覽以外的寫入必須有確認碼，這個碼用於核對內容，不是身分驗證。CLI 不會解除待核對標記。

程序退出碼 `0` 代表成功或已存在，`1` 表示輸入、讀取、設定或驗證失敗，`2` 表示請檢查每筆結果。`created` 與 `existing` 附單號，`rejected` 表示拒絕，`notSent` 表示未送出，`unknown` 表示結果未明。完整驗證之後才逐筆建立，無法跨單回滾。看板與 CLI 共用同一資料夾的鎖，不同電腦或其他用戶端仍可能同時開單。

## 問題排查

回報時請附版本或 ZIP 雜湊、作業系統、模擬或實際連線、API 版本、當時按鈕或指令名稱、狀態碼與發生時間。請以範例代稱實際公司、專案、單號與人員。

- 出現結果未明或寫入途中關閉時，請先到 Azure DevOps 核對所有直接子項，再重新查單預覽。若已出現同名 Task，預覽會略過。只有人工確認不存在後，才在預覽中解除對應標記並重新預覽。請勿刪除標記、切換資料夾或自動重送來繞過核對。
- 勾選「本次看板啟用診斷記錄」或在單次 CLI 指令加 `--diagnostics`。`sprint.log` 只記錄時間、操作、HTTP 與 Win32 狀態碼、耗時及成功與否。超過約 256 KiB 輪替為 `sprint.previous.log`。回報前仍請人工檢查。請勿傳送 PAT、設定目錄或整份工作項目。
- HTTP 401 / 403 請查 PAT、授權與到期日，404 查集合、迭代來源、專案、單號及版本，407 查 Proxy，400 / 422 查必填欄位與人員格式。建立時逾時或 5xx 請先依結果未明處理。
- 外部設定放在 `%LOCALAPPDATA%\WorkflowBoard\RustSprints`，包含非機密設定、範本、模擬工作與待核對標記。`--sprints --profile <本機資料夾>` 與 CLI 的 `--profile <本機資料夾>` 可指定同一份隔離設定。Rust 桌面工作區在 `%LOCALAPPDATA%\WorkflowBoard\RustDesktop`。請勿混用 .NET 或 Rust 資料庫、設定或備份。
- Windows 套件若另附 `api\board-api.exe`，它是獨立本機 Web API 驗證用程式。Sprint 看板不需要執行它。請參閱原始碼 `src/README.md` 的 Rust Web API 章節，使用獨立資料夾和臨時本機金鑰。Azure 憑證不交給這個程序。

[Microsoft 版本對照](https://learn.microsoft.com/en-us/azure/devops/integrate/concepts/rest-api-versioning) · [工作項目建立與驗證](https://learn.microsoft.com/en-us/rest/api/azure/devops/wit/work-items/create) · [WinHTTP 自動 Proxy](https://learn.microsoft.com/en-us/windows/win32/api/winhttp/nf-winhttp-winhttpopen)
