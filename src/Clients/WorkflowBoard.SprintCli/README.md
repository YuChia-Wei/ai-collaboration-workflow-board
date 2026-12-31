# Sprint 看板與 wb-sprint

解壓整個 Windows 套件。只使用 Azure DevOps 或 GitHub 時，直接執行 `WorkflowBoard.Sprints.exe`。此模式採軟體繪圖，不開啟本機產品工作區或 SQLite。需要完整工作區時，執行 `WorkflowBoard.Desktop.exe`，左側選「Sprint 看板」。兩者預設與 CLI 共用設定，不需要安裝 .NET、啟用 MCP 或啟動 Web 服務。這是供內部測試的未簽章版本，請依公司軟體政策使用。

## 先試離線模擬

1. Azure DevOps 與 GitHub 各自預設為「離線模擬」。不需要 PAT。可選迭代、輸入單號查單，或搜尋當期標題及指派人。F5 重新讀取。
2. 在 #101 User Story 或 #102 Bug 按「快速開 Task」。預設有 `[BE] 開發`、`[BE] 測試`，兩張都帶 `BE`。#103 已有開發項目，適合試驗略過同名子項。
3. 迭代優先選目前迭代來源的當期，沒有當期時沿用父項。Area 沿用父項，指派人預設沿用父項，範本可指定其他人。可改迭代和 Area、統一指派、分別修改指派人、標題、標籤及剩餘工時，或取消勾選不需要的列。空白指派人會省略該欄，由來源規則決定。
4. 預覽後確認父項、目標來源和欄位。按「確認建立」後逐列核對編號，關閉視窗或按 F5 更新看板。只有符合所選迭代的 Task 才會列在該期。開單預覽會核對父項的所有直接子 Task，包含不同迭代及已關閉項目。以去除首尾空白、忽略大小寫的完整標題比對，略過同名項，保留原欄位。
5. 切換「GitHub」可按迭代或文字篩選。Issue 開關與 Project 狀態分開顯示。此版本只讀取 GitHub，不建立或更新 Issue、子 Issue 或 Project 欄位。

### 看板操作

- **找單**　按 `Ctrl+F` 搜尋目前清單，按 `Ctrl+G` 輸入單號後按 Enter 查單。按 `F5` 重新讀取。縮小視窗時，導覽移到上方。
- **依父項**　每張 Story 或 Bug 下方一次顯示三張符合條件的 Task。按 Task 編號看詳情。查閱 Epic、Feature 和 Task 時，可以接著看上層或直接子項。
- **狀態看板**　依每張工作項目自身的狀態分欄。可從 Story 或 Bug 直接快速開 Task。「本期無 Task」只涵蓋目前迭代。預覽仍會核對其他迭代。
- **跨迭代總覽**　只看專案的 Epic、Feature。選「迭代工作」回到先前迭代。
- **編輯範本**　可改名稱、加減 Task 列、改標題、標籤及指派人。勾選「沿用父項指派人」會使用父項的人員。取消勾選並留白時，送出會省略指派人。切換「進階 JSON」可編輯其他欄位，儲存後同版 CLI 也會使用。只想調整這次開單時，在快速開單畫面修改即可。
- **預覽與返回**　至少勾選一列才能預覽。預覽會區分新增、略過與待核對。可返回修改後再次預覽。離開前請確認是否要捨棄尚未送出的修改。

### 切換工作、讀取討論

完整桌面版從左側切換「AI 工作區」及「Sprint 看板」，各自保留分頁、篩選與已開啟的項目。看板的「資料來源」可切換 Azure DevOps 與本機產品，.NET 另提供唯讀 GitHub。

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

## 在公司先確認可讀再開單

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
- **組合篩選**　可輸入部分 Area、指派人的顯示名稱、帳號或「未指派」，也可以從下拉清單選。選完整 Area 會包含子區域。每張單都要同時符合類型、Area、指派人與搜尋文字。子 Task 符合時會保留 Story 或 Bug 作為參考，隱藏不符合的其他 Task。「清除篩選」會回到完整清單。篩選在本機執行，按 F5 才重新讀取。
- **Epic 和 Feature**　當期看板會補讀最多三層可見上層，並標出不同迭代的上層。選「跨迭代總覽」可獨立讀取專案內這兩種類型。一次最多 10,000 張，超出時請改查單號。「查單」也支援 Task。Epic、Feature 和 Task 的詳情是唯讀，快速開 Task 仍限 User Story 和 Bug。
- **離線練習**　新模擬資料中，查 #90 可看到 Epic 的子項 #91 Feature。搜尋 Area「前端」及指派人「lee」會找到 #202 和它的父項 #101。曾經在舊版模擬開單的資料夾會保留原資料。
- **本次 PAT**　未勾選儲存時，套用的 PAT 只留在同一個執行中工作區的記憶體。回工作區再開看板可沿用。切換連線須重新輸入，關閉程式即失效。共用電腦可先按「清除本次 PAT」，已送出的請求仍可能完成。這不會撤銷伺服器權杖。另開的程序、另一個版本與 CLI 不能取用這份記憶體。

### 權限與安全
- 使用限期、最小權限 PAT。唯讀先用 Work Items Read。核對專案、迭代、Story 與 Bug 的編號、Area、指派人、既有子項及預覽。若無法讀取，先確認公司端 PAT 政策、Proxy、受信任 HTTPS 憑證和團隊權限。用戶端沿用 .NET 預設代理設定，拒絕轉址，不略過憑證驗證。
- 在指定測試專案中選「可建立 Task 與移動卡片」，重新輸入具 Work Items Read & Write 的 PAT。先勾一張測試 Task，確認後在 Azure DevOps 核對父子關聯、Tag、Area、迭代與指派人。再試另一張及重複預覽。實際建立會觸發來源正常規則與通知，無整批復原功能。公司自訂工作類型或其他必填欄位可能使驗證遭拒。
- GitHub.com 另有獨立設定。填 `owner/repository` 和有權讀取該 repository Issues 的 token。若有 Project，填 `https://github.com/orgs/OWNER/projects/1` 或 `https://github.com/users/OWNER/projects/1`，移除查詢參數和錨點。請確認有 Projects 讀取權限，欄名符合實際的單選狀態與迭代欄位。留空 Project 網址可只看 Issues。變更儲存庫或 Project 後須重新輸入 token。排除 PR 和草稿。只顯示該儲存庫中取得的 Issue，每項來源查詢上限 20 頁、每頁 100 筆。遇到截斷會標示範圍不完整。
- 需要 CLI 時，勾選「為 CLI 保存在 Windows 認證管理員」。這會在目前 Windows 使用者的本機一般認證建立 `WorkflowBoard/Sprints/...` 項目。同一登入帳戶執行的其他程式也可能讀取，請使用可信任的帳戶與 AI 執行環境。已儲存的 PAT 僅可沿用於相同集合、專案與讀寫模式。改回模擬或取消勾選並儲存會清除此來源的已存認證。要停用已發出的 PAT，請在來源撤銷並關閉已開啟的看板。
- 不要將 PAT 放到命令列、範本、對話或附件中。CLI 標準輸出可能含公司資料。使用外部 AI 前請確認公司允許分享的範圍。

## AI 或人工使用 CLI

`board` 和 `portfolio` 可加 `--area`、`--assignee`、`--type`。CLI 只輸出直接符合的項目，不附帶未命中的父項。`show` 可讀取單一項目與可見直接子項。建立 Task 的指派參數仍用 `--assign`。

在解壓目錄開啟 PowerShell。每次執行獨立結束，命令輸出一份 UTF-8 JSON。先讀 `profile` 確認目標。下例為模擬單號，正式連線請改為已核准的測試單。

```powershell
.\wb-sprint.exe profile
.\wb-sprint.exe iterations
.\wb-sprint.exe board
.\wb-sprint.exe board --area '澄河\預約服務' --assignee 'lee' --type Task
.\wb-sprint.exe portfolio --type Feature
.\wb-sprint.exe show 91
.\wb-sprint.exe show 101
.\wb-sprint.exe templates
.\wb-sprint.exe github
$plan = .\wb-sprint.exe preview 101 | ConvertFrom-Json
$plan | ConvertTo-Json -Depth 6
```

檢查 `scope`、`parent`、`tasks`、`existingId`、`needsReview` 與 `canWrite`。取得此次開單授權後，單獨執行下一行。

```powershell
.\wb-sprint.exe apply 101 --confirm $plan.confirmation
```

- 只開測試並指定人員可用 `preview 102 --only test --assign 'DOMAIN\user'`。指定不同範本、區域或迭代可加 `--template be`、`--area 'Project\API'`、`--iteration 'Project\Sprint 24'`。套用時須重複相同選項。預設選 `be`。可用 `board <迭代識別碼>` 讀其他期。
- 可交給 AI 的簡短指示為「用 wb-sprint 預覽 #102 的 be 範本。回報目標、將建立與略過的項目。等我確認再以相同選項 apply，最後 show 核對。遇到不明結果先停。」AI 不需要知道 PAT 或 Azure JSON Patch。
- 結束碼 0 表示指令完成，1 表示拒絕或錯誤，2 表示批次有未完成項目。只有 `created` 與 `existing` 代表已知子項。其餘可能是 `rejected`、`unknown` 或 `notSent`。先核對來源，勿反覆執行 apply。若使用 Windows PowerShell 5.1 讀到亂碼，可先執行 `[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)`。

## 範本和資料

在「編輯範本」選擇「進階 JSON」。每份可定義 1 至 20 列，代號用英數、底線或連字號。可選欄位有 assignedTo、remainingWork、activity、description。標題與說明支援 {id} 和 {title}。範本是資料，不執行腳本。保留 be 作為 CLI 預設，另加其他範本時，CLI 可用 --template 指定代號。

```json
[
  {
    "id": "be",
    "name": "後端開發與測試",
    "parentTypes": ["User Story", "Bug"],
    "tasks": [
      { "key": "dev", "title": "[BE] 開發", "tags": "BE" },
      { "key": "test", "title": "[BE] 測試", "tags": "BE", "description": "驗證 #{id} {title}" }
    ]
  }
]
```

預設資料夾為 `%LOCALAPPDATA%\WorkflowBoard\Sprints`。完整桌面若以 `--data-dir D:\Board` 建立自訂工作區，輕量入口與 CLI 請加 `--profile D:\Board\sprints`。本機設定、範本、模擬資料和未明結果標記留在這裡。請使用只有本人可存取、不自動同步的本機資料夾。真實資料不匯入本機待辦、工作流或來源副本。沒有背景輪詢。

## 失敗時

讀取團隊迭代失敗時仍可在桌面查單。此時會帶入父項的迭代，請確認符合預期。CLI 可明確指定 `--iteration`。單一 HTTP 回覆上限 8 MiB。單期超過 10,000 筆請查單。直接子項超過 2,000 筆時停止開單，不以部分結果判斷重複。按「停止後續操作」可能中斷傳輸，已送出的項目仍需核對。

若確認後有部分成功，已建立項目保留。請重讀父項再預覽，只補缺項。上次回覆不明時，程式會阻擋相同來源、父項及標題的重送。在 Azure DevOps 查過全部子項、確認未建立後，才在桌面預覽解除限制。解除不會自動送出。這項防護只涵蓋共用同一份資料夾的操作，不能阻止其他機器或其他工具同時開單。

需要除錯時在看板勾選「診斷紀錄」，再重現一次。CLI 可加 `--diagnostics`。資料夾的 `sprint.log` 記錄 UTC 時間、固定操作名稱、HTTP 狀態、耗時及錯誤類別，約 256 KiB 輪替，保留一份 `sprint.log.1`。關閉視窗後不再記錄。請先檢查內容，再依公司規定提供錯誤訊息、操作、時間、伺服器版本及去識別的診斷行。不要交付整份設定目錄。

| 診斷行 | 優先核對 |
| --- | --- |
| `AzureIterations`、`AzureQuery` 或 `AzureSprint` 回傳 404 | 集合與虛擬目錄、專案、迭代來源、API 版本及權限。試用單號查詢以隔離迭代問題。 |
| `SecureConnectionError`、`ProxyTunnelError` 或 407 | 公司憑證信任鏈與 Proxy 設定。請保留 HTTPS 驗證。 |
| 401、403 或轉址 | PAT 是否過期、可用範圍、專案權限與伺服器驗證方式。 |
| `AzureValidate` 回傳 400 | 檢查 Task 的自訂必填欄位、帳號、Area 及迭代。驗證失敗時不送出整批建立。 |
| `AzureMissingTaskId`、建立時逾時或收到 5xx | 已送出的要求可能成功。請到 Azure DevOps 查詢父項並核對已建立的 Task，避免重複送出。 |

[地端 API 版本](https://learn.microsoft.com/en-us/azure/devops/integrate/concepts/rest-api-versioning) · [WIQL 查詢](https://learn.microsoft.com/en-us/rest/api/azure/devops/wit/wiql/query-by-wiql?view=azure-devops-rest-7.1) · [團隊迭代工作項目](https://learn.microsoft.com/en-us/rest/api/azure/devops/work/iterations/get-iteration-work-items?tabs=HTTP&view=azure-devops-rest-7.0) · [Azure 建立工作項目](https://learn.microsoft.com/en-us/rest/api/azure/devops/wit/work-items/create) · [GitHub Issues](https://docs.github.com/en/rest/issues/issues) · [GitHub Projects](https://docs.github.com/en/graphql/reference/projects)
