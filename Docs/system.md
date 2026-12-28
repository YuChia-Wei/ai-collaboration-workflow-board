# Workflow Board 本機系統說明書

這份說明書適用於從原始碼啟動的 .NET 版。第一次操作建議使用新的本機資料檔，先走完[第一次操作](#第一次操作)，再按[七個使用情境](scenarios.md)驗收。曾使用舊網站的讀者請先看[資料相容範圍](#資料相容範圍)。

## 安裝與啟動

準備能建置 `net10.0` 的 .NET SDK、ASP.NET Core 10 執行環境、Node.js 22.13 以上及 npm。完整驗收另需 Chromium 系瀏覽器，Windows 預設用 Edge，其他平台預設用 Chrome。安裝及第一次建置需要能取得 npm 與 NuGet 套件。[版本及驗證細節](../src/README.md#驗證)

在儲存庫根目錄開啟 PowerShell。以下命令依序安裝主機與前端所需套件、建置及啟動。任一步失敗請先看錯誤再繼續。

```powershell
Set-Location src
dotnet --list-sdks
dotnet --list-runtimes
node --version
npm ci
npm --prefix Frontend/Web ci
npm run build
npm start
```

看到 `Workflow Board: http://127.0.0.1:5180` 後，在本機開啟 [Board](http://127.0.0.1:5180)。保留這個終端機。入口程式同時管理前端、API 與 YARP，內部連接埠隨啟動變更。日常使用只需在 `src` 執行 `npm start`。更新程式碼或鎖定檔後重新安裝與建置，再重載已開啟的網頁。

**請只在信任的單機上使用。** 預設 Planner 允許可連上本機入口的匿名使用者讀寫。給協作者設定個別憑證後，省略憑證仍能使用預設身分。請勿對外轉送連接埠。唯讀展示可用下方的 `ReadOnly` 設定，切換前先確認沒有待處理操作。

## 第一次操作

1. 首頁建立「稻禾預約」，記下產品 ID。同名產品可共存，日後查詢請依 ID。
2. 在需求看板建立一張根層 Bug「週日仍可預約」，填寫預期結果「不提供時段」和實際結果「仍列出 09:00」。從卡片建立工作流「核對週日排班」。
3. 開啟工作流，先新增任務「對照公告」，把「附上週日的時段查核結果」列為完成條件。確認草稿可保存，再補上工作計畫，啟動工作流、認領任務並回報進度。
4. 回到需求，確認原 Bug 仍可開啟且能找到這份工作流。回到首頁，重新讀取產品，核對正在進行的工作。
5. 另開一個位於 `src` 的終端機執行下列命令。從產品清單及工作流技術資訊取得識別。查到相同任務、進度與工作流修訂，才算從另一個入口接上同一份工作。

```powershell
Invoke-RestMethod http://127.0.0.1:5180/api/local/access
node Clients/WorkflowBoard.Cli/main.mjs projects --json
$product = Read-Host "產品 GUID"
$workflow = Read-Host "工作流 ID"
node Clients/WorkflowBoard.Cli/main.mjs context --project $product --workflow $workflow --all --json
```

在啟動服務的終端機按 Ctrl+C，等待服務結束。以同一資料檔重新啟動，確認產品、需求、工作流與進度仍可查閱。若有待確認寫入，請先依[中斷處理](#回覆中斷時)處理。

## 入口與權限

| 想完成的事 | 操作位置與限制 |
| --- | --- |
| 找需求、改排、確認進度 | 用首頁、搜尋、需求看板與工作流。[操作導覽](board.md)說明規劃階層、Bug、狀態及 Sprint。 |
| 接手或審閱協作任務 | 使用 Web 或上方 Node CLI。支援 MCP 的本機用戶端可連 `http://127.0.0.1:5180/mcp`，先用 `board_project_list` 選定產品。依[工具與身分](../src/BC-Contracts/Board/mcp.md)探索可用操作。 |
| 只用 stdio | 工作目錄設為 `src`，執行 `node Clients/WorkflowBoard.Mcp/main.mjs`。以 `BOARD_ENDPOINT` 指定上方入口根網址，以 `BOARD_PROJECT_ID` 選定產品。 |
| 核對交付 | 在「交付與環境」分開查看交付追蹤、環境部署及設定。登錄只保存實際結果，不會發動部署。 |
| 記錄人工查核 | 在「管理與資料 → 工作紀錄」使用目前身分保存步驟、文件與證據。另開工作流時保留原紀錄表單。 |
| 匯出或轉交可攜紀錄 | 同頁切至「本機可攜紀錄」。先為產品與 namespace 配置角色。這組紀錄有自己的 [.NET CLI、stdio MCP 及憑證](../src/WorkRecords/README.md)。 |
| 查看外部資料 | 「來源觀察」載入手邊的需求觀察。「來源副本」核對並發布指定版本。「固定來源目錄」只讀主機指定的資料集，缺資料集時會顯示不可用。 |

### 啟動設定

在執行 `npm start` 的同一個終端機先設定環境變數。變更後重啟才生效。PowerShell 可用 `$env:Board__Access = "ReadOnly"` 切為唯讀，重啟後以 `/api/local/access` 確認 `canPlan` 為 `false`。要恢復原設定，移除本次設定或回復原值，再重啟。

| 設定 | 作用 |
| --- | --- |
| `Board__Database` | SQLite 的絕對檔案路徑。預設位置為儲存庫下的 `src/Board/Presentation/WorkflowBoard.WebApi/App_Data/workflow-board.sqlite`。切換前確認目錄與檔名，指到新檔會得到空白資料空間。 |
| `Board__Access` | `Planner` 可依身分操作，`ReadOnly` 限制產品寫入。這項設定不保證底層檔案以唯讀模式開啟。 |
| `Board__SourceCatalog` | 固定來源資料集的根目錄。需要 `active.json`、清單與對應的原檔，見[資料排列](../src/README.md#存取與資料)。 |
| `Board__Collaboration__Bindings__0__…` | 逐一指定 token 雜湊、SubjectId、BindingId、Kind 及能力。詳見[協作者設定](../src/BC-Contracts/Collaboration/README.md#本機操作者綁定)。Node CLI 與 stdio 用戶端可從自己的 `WORKFLOW_BOARD_TOKEN` 讀取 token。 |
| `Board__WorkRecordBindings__0__…` | 另依產品、namespace、Principal 與角色設定可攜紀錄授權。紀錄 CLI 使用 `BOARD_PRODUCT_ID` 和 `WORKFLOW_TOKEN`。作者與符合資格的核准者分開。 |

憑證只交給需要的程序。請勿在命令檔、截圖、問題回報、版本庫或分享的匯出資料旁附上 token。工作資料、附件及匯出檔可能含有私密內容。

## 回覆中斷時

**先保留原畫面。** 網路中斷或未取得可核對的回條時，服務可能已完成寫入。先確認目標、操作識別和原內容。收到明確修訂衝突後才重讀、比較差異，再決定是否另送一次新的變更。

| 當時在哪裡 | 可以怎麼做 |
| --- | --- |
| 建立或改名產品 | 留在原視窗查回原操作，查無回條才重送。 |
| 需求或 Sprint | 在原產品「確認並重送原請求」。同一分頁重載後可恢復。已接受但尚未顯示最新排程時，只需重新讀取。 |
| 工作流，包括從卡片建立 | 留在當頁按「重送相同請求」。重載會失去當頁的待確認請求。若已離開，先依產品與工作識別查回結果，避免再建立一份。 |
| 交付追蹤 | 同一分頁回原產品「查回並重送原交付操作」。唯讀狀態無法重送。 |
| 人工或可攜紀錄 | 同一分頁重新選取原產品、模式與範圍。可攜紀錄須重新提供原憑證。檢查原回條和內容，再按提示復原。 |
| 來源副本 | 依原範圍與 `replica.operation.get` 查回發布結果。需要重試時保留原操作識別與預期修訂。 |

分頁重載復原依賴該分頁的工作階段儲存空間。關閉分頁或清除瀏覽器資料可能遺失請求。[瀏覽器復原條件](../.dev/specs/board-web/adapters/browser.spec.md)

## 資料相容範圍

| 手上的資料 | 本版支援範圍 |
| --- | --- |
| 舊 TypeScript／Sites／D1 版 | 舊程式與契約保留在 Git 提交 `8f3549b93b0fdb5950f5a9a58c3f2f6c62c0b1ae` 及其歷史。可用 `git show 8f3549b:README.md` 查閱。本版從自己的 SQLite 啟動，沒有 D1 匯入、同步或回寫。Git 不保存線上資料。舊工具名稱、游標、權杖與回條不沿用，請[重新探索介面](../src/BC-Contracts/Board/mcp.md#舊版相容範圍)。 |
| 現行 .NET SQLite | 同一路徑重啟可讀回已提交內容。含舊版 .NET 待辦期間的相容資料庫首次啟動會拆分行事曆，兩個修訂從舊值各自延續。升級前先備份。舊程式不能直接搭配已拆分的資料庫降版。 |
| 本機可攜工作紀錄 | `workflow-portable` 第 1 版只轉交一個 namespace 截止匯出當時的紀錄、事件、回條、角色歷史及附件。產品登錄、需求、協作、交付、人工紀錄及來源資料不包含在內。其他實作產生的同名格式仍須先核對與預檢。 |
| 固定來源資料集或已發布的來源副本 | 依自身清單與原始位元組核對。讀到來源的歷史狀態，不會轉換成可操作的本機工作。 |
| 未來桌面版 | 目前只有[評估與開發規格](../.dev/specs/desktop/rust.spec.md)。不要讓不同實作共同開啟使用中的資料庫。尚未驗證任一方向的桌面版資料交換。 |

### 備份、還原與降版

1. 記下目前程式版本、資料庫絕對路徑與另行維護的固定來源目錄。先處理待確認操作，停止所有使用該庫的主機與寫入者。
2. 將資料檔和同庫仍存在的附屬檔一起保存至受保護的獨立位置。勿在主機運轉時只複製主檔。若使用 SQLite 備份工具，依[官方備份介面](https://www.sqlite.org/backup.html)及[寫前日誌說明](https://www.sqlite.org/wal.html)處理。另行保管必要設定、憑證與外部原檔。
3. 復原時先在新的位置使用備份副本及相符的程式版本，指定 `Board__Database` 並以唯讀部署啟動，抽查產品、修訂、文件及回條。保留原檔到查核完成。降版前另處理備份之後新增的資料。
4. 只需轉交可攜紀錄時，改用[單一 namespace 轉交情境](scenarios.md#情境六)。完成預檢、還原和內容比對，再決定是否切換使用者。

## 找不到資料或無法啟動

| 現象 | 先核對 |
| --- | --- |
| 服務尚未監聽就退出 | 檢查建置結果、ASP.NET Core 10 runtime、5180 是否被占用，以及資料目錄是否可用。保留原服務和資料，先確認是哪個程序在使用。 |
| 重啟後空白 | 檢查是否開到另一個資料庫、同名產品或其他 namespace。核對來源路徑後再決定，避免在錯誤資料空間重建。 |
| 401、403 或工具不見 | 核對入口、部署模式、群組、產品、角色與綁定期限。使用 YARP 網址。不要以移除憑證的方式重試受保護操作。 |
| 409 或版本過期 | 重讀指定產品的資料，核對修訂與原選取。保留原始結果，重新決定新的操作。 |
| 只有部分產品或來源載入 | 先依畫面重試該範圍。缺少資料集、清單核對失敗與確實零筆各有不同含義。 |

[系統規格](../.dev/specs/system.spec.md) · [驗收對照](../.dev/specs/tests/internal-mvp.md) · [開發與測試命令](../src/README.md)
