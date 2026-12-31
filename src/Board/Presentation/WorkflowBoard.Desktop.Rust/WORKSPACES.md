# Rust 桌面工作區

先解壓縮完整套件，再於程式所在目錄開啟 PowerShell。桌面、範例建立與離線驗證都不需要 Git、Python、.NET、Azure 帳號或網路。只有從 **AI Collaboration Framework 本機儲存區** 建立副本時，才會執行指定的 Python、Framework 來源程式與 Git。工具不接受 PAT。

## 建立可修改的練習區

~~~powershell
$base = Join-Path $env:LOCALAPPDATA 'WorkflowBoard\DemoWorkspaces'
[void][IO.Directory]::CreateDirectory($base)
$demo = Join-Path $base ('Practice-' + [guid]::NewGuid().ToString('N'))
.\wb-workspace.exe demo --output $demo
if ($LASTEXITCODE) { throw '未建立練習區' }
$demo
.\board-desktop.exe --local-sprint --data-dir $demo
~~~

記下印出的資料夾。下次直接執行最後一行，把 `$demo` 換成加雙引號的完整路徑。若要重新練習，重跑整段就會得到另一個獨立工作區，既有進度會保留。直接執行 `board-desktop.exe` 會使用平常的工作區。

1. 在「預約服務 · 操作範例」看「需求規劃」。七張卡包括 Epic、Feature、User Story、Task 和 Bug。
2. 從左側切到「Sprint 看板」，選「Sprint 01」。`--local-sprint` 讓首次開啟看板時預選「本機產品」。資料來源選單仍可切換，既有的 Azure 設定不變。
3. 切回「AI 工作區」→「工作流與觀察」→「門診時段查詢 · 協作練習」。找「試用時段查詢」，按「認領任務」再確認。重開同一資料夾可繼續回報進度。也能查閱「整理剩餘名額」的成果文件，或根據「核對跨月日期」的交接說明練習解除阻礙。
4. 在同一工作流按「開啟需求」即可回到關聯的 User Story。Sprint 卡片有自己的狀態，任務認領不會自動改動需求。

## 建立 Framework 唯讀副本

**先確認權限與隱私。** 副本會包含完整工作內容、歷史、文件與附件，可能有原始碼或個資。請使用本人專用、受保護的本機資料夾。副本是一般 SQLite 檔，這套工具沒有另做加密。不要把工作區放入 Git、同步資料夾或交付 ZIP。只使用信任的解譯器與已提交的 Framework 原始碼，避免從未知來源執行程式。

支援 Framework 專案的 `local` 提供者、`framework-workflows` 儲存區、`ai-collaboration-framework` 專案，以及 `workflow-records/1` 和 `workflow-records/source-store/1`。工具使用該版本的 Python 模組，須備妥它的相依套件與 PATH 上的 Git。只給 `records.sqlite` 檔名不足以識別工作來源。

### 先預覽

~~~powershell
$base = Join-Path $env:LOCALAPPDATA 'WorkflowBoard\DemoWorkspaces'
[void][IO.Directory]::CreateDirectory($base)
$copy = Join-Path $base ('Framework-' + [guid]::NewGuid().ToString('N'))
$python = Read-Host '可執行 Framework 的 python.exe 完整路徑'
$source = Read-Host '信任的 Framework 原始碼根目錄完整路徑'
$config = Read-Host '該專案 store-config.json 完整路徑'
$selection = @('framework','--root',$source,'--config',$config,'--python',$python,'--output',$copy)
$plan = .\wb-workspace.exe @selection | ConvertFrom-Json
if ($LASTEXITCODE -or !$plan.ok -or $plan.kind -ne 'preview') { throw '請先核對來源' }
$plan
~~~

預覽只列代號、數量與指紋，不建立輸出工作區。`native` 是原生工作，`history` 是歷史封存，`indexes` 是索引。`units` 包含索引，不等於工作流數。確認要保存全部項目後，留在同一個 PowerShell 視窗繼續。

### 建立、核對與開啟

~~~powershell
$report = .\wb-workspace.exe @selection --apply $plan.fingerprint | ConvertFrom-Json
if ($LASTEXITCODE -or !$report.ok) { throw '匯入未完成' }
$check = .\wb-workspace.exe verify --workspace $copy | ConvertFrom-Json
if ($LASTEXITCODE -or !$check.ok -or $check.fingerprint -ne $plan.fingerprint) { throw '副本驗證失敗' }
$check
$copy
.\board-desktop.exe --data-dir $copy
~~~

- 記下副本位置與預覽指紋，分開妥善保存。`verify` 檢查副本內部完整性。要核對是否為預期批次，另比對可信的原始指紋。先關閉使用同一工作區的視窗。
- 在「唯讀副本」選原生、歷史或索引，搜尋標題或原始識別。「來源看板」可查看描述、成果摘要、依賴與延後原因。遇到「部分解讀」時請展開問題清單，再從「檔案清單」找原文。`incomplete_views` 統計未完整解讀的工作數，`issues` 統計問題數。`tasks` 和 `results` 只計可辨識的任務與非空摘要。
- 「檔案清單」支援跨頁搜尋。選「文件目錄」可縮小到 `documents/` 和 `docs/`。文字依段落大小分頁，二進位或非 UTF-8 檔可另存。另存前會重新核對原始位元組，請指定新檔案。來源內容一律當作資料查閱，勿直接執行附件。
- `F5` 重新讀取這份本機副本。要更新來源，請重新預覽並匯入到新資料夾。練習區與副本各自有鎖定檔，請保留整個資料夾，勿合併、改名資料庫或混用 .NET 資料檔。
- `source_changed` 表示來源已變更。重新預覽後再決定。`wrong_store` 表示儲存設定不符合指定專案。`framework_read_failed` 請核對 Git 版本、來源狀態和 Framework 相依套件。`output_exists` 請換新路徑。`workspace_unavailable` 請檢查權限、空間及是否已有視窗開啟。強制中斷時可能留下 `.wb-setup-*` 私有暫存，請妥善保護並在確認程序已結束後處理。
