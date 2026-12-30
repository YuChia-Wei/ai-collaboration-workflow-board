# Rust 版開發與驗收紀錄

Windows x64 MSVC 實機結果及外部 Sprint 增補另見 [Windows 驗收](rust-windows.md)。下文的 Linux、交叉建置與 Wine 觀察維持當時的環境和限制。

[開發交接](../guides/rust-development.md) · [配對量測](rust-performance.md) · [共用案例](../specs/tests/product-registry-conformance.test-spec.md) · [資料歸屬](../specs/domain-map.md)

## 開發起點與責任

2026-12-29 抓取 origin/main 後，以 `9ab0f499420a43cc6f1961621da4e142cbc00a84` 建立 `feat/rust-board`。Debian 13 x86_64、Rust/Cargo 1.101.0、Node 24.22.3、.NET SDK 10.0.405。無圖譜工具，按受版控方案、路由註冊、實作與呼叫點核對。原 32 個 csproj、React、CLI、YARP 與 MCP 客戶端獨立保留。CLI 與 stdio 走既有 Node 客戶端，Web 整合仍要建置 .NET Gateway，直接驗收只需 Node 與已編譯的 API。

| .NET 對照入口 | Rust 對應責任 | 驗收依據 |
| --- | --- | --- |
| ProductRegistryService、SqliteProductRegistry | product-planning 的 product_registry、planning-sqlite | PR-01～03 |
| ProductBacklogService、SprintCalendar | 獨立待辦、行事曆修訂 | SYS-02 |
| ProductCatalog、SourceReplica | 觀察與存檔各有自己的修改權 | SYS-03、07 |
| Collaboration、Delivery、WorkRecords | 分別保存工作、交付、人工與可攜紀錄 | SI-01～03、SYS-04～06 |
| BoardStorage、WebApi、DesktopWorkspace | board-composition 組裝，同程序呼叫 | SYS-08、DT-01～11 |

## 儲存與競爭

Cargo 將同一組 Domain、Application 分成模組，兩者都不參考 SQLite 或介面。獨立 adapter crate 讓 Cargo 限制反向參考。若全放在主機內，就得另寫規則阻擋 SQL 進入業務邏輯，也無法只編譯共用核心。Composition 指定遷移順序。sqlite-support 管理連線和版本，資料表由對應 adapter 定義。rusqlite 內建 SQLite，建置需 C 編譯器，終端機器不必另裝 SQLite CLI。

開啟既有檔案前先以 SQLite 的 `immutable=1` 唯讀檢視主檔，避免一般讀取先自動復原其他應用程式的回滾日誌。這一步只用來排除不符的資料空間。每次新連線在真正交易中核對 application_id 和 user_version，兩入口使用不同識別。第一次建立或升版在同一筆 immediate 交易中執行，拒絕其他應用、較新版本及已有資料表的未知庫。預設回滾日誌，synchronous FULL，忙碌最多等三秒。產品 ID 和操作 ID 組成回條鍵。先比對原始結構化請求，再看目前狀態。保存未修剪名稱能辨認只差空白的請求，也代表資料檔含原始輸入，請限本人存取。狀態及拒絕或接受回條在同一交易提交。清單另存綁定頁長、末筆 ID 的不透明游標，不改業務修訂。

## 第一批實測

從 src 跑 `cargo test --workspace`，七項通過。planning-tests 的 pr_01_02_03 由空庫建立歷史，兩個執行緒競爭，重開時先查原操作，再逐一重送。隔離副本只將 recovered.revision 改成 4，查回時得到 3 而失敗，原檔重跑通過。鎖定、回條寫入錯誤、升級中斷、錯誤資料庫、Unicode 邊界各有額外檢查。這些結果不涵蓋磁碟斷電或作業系統安裝。

## HTTP 路徑與 MCP

[HTTP 邊界比對](../../src/Tests/Conformance/Board/http-boundaries.mjs) 直接啟動兩個主機，見[重跑命令](../../src/README.md#兩個資料庫各自驗證)。路徑固定文字依大小寫不敏感的規則比對。輸入 GUID 的網址可用 D、N、B、P、X 格式，JSON 仍有原契約的型別限制。識別碼不做大小寫轉換。原文字串 `a/b`、`a%2Fb`、`a%2fb` 可以同時存在，取回時編碼斜線保留百分號及大小寫。[路徑測試](../../src/Tests/Conformance/Board/route-values.mjs)逐筆查工作識別碼及摘要，亦對每個資料空間用各自產生的游標驗完整分頁。先前逐字比對兩個隨機游標時會誤報兩筆差異。

Linux Release 在 `33b10ae` 的 3,047 筆成對請求都符合預期，包括[工具探索](../../src/Tests/Conformance/Board/mcp-contract.mjs)與[傳輸](../../src/Tests/Conformance/Board/mcp-transport.mjs)。MCP 的舊版用 `initialize`，新版用 `server/discover`。專案 Node SDK 預設使用 `2025-11-25`。固定 `2026-07-28` 並禁止回退時，Rust 修正前回傳 `-32601`，現在完成探索、列出待辦群組及讀回 8 張卡。測試各自核對主機名稱與版本格式，核對伺服器時間戳落在執行區間內。每一個 POST 只回一個事件或確認通知，沒有持久工作階段。工具名稱與標頭不符、通知或回應訊息都不能執行寫入。工具參數按原始 JSON 計 300,000 位元組，完整請求上限 1,048,576 位元組。

產品工具另測 450 筆輸入，修正前有 57 筆不同。以不存在的產品呼叫 `board_planning_read`，Rust 回覆「找不到產品。」，.NET 的工具錯誤碼為 `product_not_found`。修正後兩邊都只讀觀察與工作，交付查詢會先核對篩選參數。規劃操作接受安全整數修訂，原生待辦與交付維持 32 位元繫結。全零的網址產品識別由規劃檢查產品是否存在，協作訊息中的外部參考仍按其契約查驗。原 450 筆與另一組 473 筆探索重跑各為零差異，兩組有重疊。固定回歸的 90 筆 MCP、3 筆直接規劃、9 筆工作狀態及摘要都已計入上述總數。

另以 222 筆探索性請求核對錯誤邊界，214 筆相符，8 筆有意保留差異。不把這批算進上述驗收。7 筆具不合法欄位型別的訊息（數字型 `method` 或 `jsonrpc`、小數、指數或超過有號 64 位元的請求識別碼、缺欄位的 `error`）皆為 HTTP 400、`-32600`，Rust 沒有回傳 .NET 內部型別與解析位置。其餘 1 筆直接附正確 Gateway Key 和外部 `Origin` 送 `ping`，參考主機回 200，Rust 回 403。正式 YARP 入口兩邊都拒絕跨源請求，沒有 Origin 或為相同來源時回 200。Rust 檢查已驗證的 YARP 所帶本機主機名、協定及連接埠。另保留參考主機對無法繫結的 `initialize` 參數物件所回的空白 500。成功案例包含 `protocolVersion`、`capabilities`、`clientInfo`。

## 桌面選型與實測

選擇 eframe 0.33／egui（MIT 或 Apache-2.0），winit 建立平台視窗，glow 繪製文字、清單、按鈕與對話框。這些是自繪元件。Win32 和 AppKit 的原生控制項會直接沿用較多系統鍵盤、讀屏及文字服務，但要維護兩份表格、階層、拖曳及自動化。iced 也可共享 Rust 自繪 UI，這次選 egui 是因為能以同一表單函式同時測試 RawInput、原生多視窗和獨立狀態，且具備捲動、拖曳、AccessKit 及鍵盤焦點介面。啟動與記憶體需實測。若輸入法組字或可及性無法達標，重評平台繫結。Windows 使用微軟正黑體，macOS 嘗試 PingFang，Linux 使用 Noto CJK。無可用字型時由 [Board TC](#繁體中文備援字型)提供常用字形。發佈前分別查核 MSVC runtime、簽章安裝包與 macOS .app 公證。

工作區以 OS 檔案鎖限制單程序，使用者私有目錄內的 SQLite 同時保存業務狀態與待確認意圖，三次提交依序為意圖、業務與回條、確認後清理。每窗獨立持有選取與表單，單一背景執行緒依序執行，單次回覆通道隨視窗釋放。視窗關閉仍會完成已排入的工作，沒有收到結果時可查回。請關閉全部視窗再備份整個資料夾。

Linux Debug 實際開窗，Ctrl+N、Ctrl+Enter 建立兩個 Clinic，次窗改為 Early，主窗以舊修訂送 Late，保留輸入及最新名稱，取消後重啟仍為 Early 修訂 2。另跑 window_check，兩個原生視窗讀到空工作區，單次 236 ms（程序內起算，非 Release 效能基準）。這次 Debug 走查只辨識 X11 視窗。後續 Release 輸入法驗證見 DT-05。未執行 Windows 或 macOS 實機。

## 同一產品內的桌面動線

以「請把週日排班和目前公告交給下一位同事，公告更新後再找出當時採用的版本」作為不提示按鈕名稱的走查題。工作區左側保留產品名稱和短識別，右側由需求規劃切換到工作流、交付、工作紀錄和來源。可另開一窗比對，頁籤內的草稿互相獨立。從交付返回需求時要能定位原卡。切換產品或關閉有未送草稿的視窗時可取消或捨棄。

工作流先列出本機需求與人工觀察，勾選後列明兩張卡的標題、來源與版本，再確認建立。部分觀察不推論為沒有工作。另窗改掉公告時，原窗應顯示衝突和取回最新資料的動作，保留工作名稱和目的，舊選取不能自動換成新版。歷史顯示原本固定的版本與解除時間。成功與拒絕分別用文字標明，視窗關閉前未核對的寫入可由待確認清單查回，查無回條時才提供原樣重試。

以 Tab 移動焦點，Enter 或空白鍵操作按鈕，文字仍在組字時避免送出。以明示的按鈕提供拖曳與快速鍵的替代途徑。需選檔案時由系統選擇器取得路徑。匯入預先展示來源、目標、範圍、截止序號及新綁定，取消不寫入。單一本機帳號不允許用改名代替第二位審閱者。

## DT-07 雙來源驗收

以 `cargo test -p desktop-tests --test selection` 從桌面 Workspace 載入原始 selection-recovery.json，包括同名產品、同識別人工紀錄、交付環境、外部觀察被替換、寫入前及通知前兩次重啟、拒絕與成功回條、同期最新 v3 和解除歷史。另在工作樹外複製這個測試與資料，僅將 expected.recovered.linked[1].source_version 改為 v3，歷史選取比對得到 v2 而失敗，原檔重跑通過。這項 Linux 測試不啟動圖形視窗。

同一份[工作區情境](../../src/Tests/Board/WorkflowBoard.Desktop.Tests.Rust/tests/support/selection.rs)另由[原生視窗](../../src/Tests/Board/WorkflowBoard.Desktop.Tests.Rust/examples/selection_window.rs)執行。父程序以桌面應用操作建立同名產品、人工紀錄、交付與兩筆待確認。第一個原生程序分別查回過期拒絕與已接受的決定，展開完整的 v3 觀察並核對目前固定的仍為 v2。第二個原生程序從需求規劃切回工作流，勾選兩筆固定來源，核對後解除，再展開歷次選取。兩次關窗後父程序都重開資料庫，核對決定、修訂及其他資料。圖形測試以 egui 的 AccessKit 動作操作正式畫面，不模擬作業系統讀屏或真人的視覺判讀。

Linux X11 的 Xvfb 在 Release 連續六次通過，Wayland 亦通過。另以工作樹外複本單獨更動預期版本為 v3，原生程序在「歷史選取的 source_version 或標題不符」結束，訊息有畫面上「調整門診」v2。原始 JSON 保持不變。以 `--features native` 明示加入視窗相依，原先的無圖形測試仍能獨立執行。

## DT-08 交接與一致審閱

[情境四](../../Docs/scenarios.md#情境四)的 [FT-Q05 資料](../../src/Tests/Conformance/WorkflowCollaboration/handoff.json) 同時由 MCP 和 Rust 原生桌面測試讀取。A 先後回報兩次並交回，B 接手後沿用 A 的舊承接會被拒絕。B 使用新承接並提交成果後，重開仍能分辨進度回報者、原回報時間、進度證據 E1 和成果提交者。桌面測試直接向組裝入口提供兩個有限權限的測試身分，並由工作區擁有者檢視，不開放介面指定 ActorRef。

[原生審閱測試](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/tests/navigation.rs)重現另一視窗解除關聯後才切換工作。舊版仍顯示原修訂及舊關聯，詳情回報衝突。現在切換時在同一讀取交易取得摘要、指定工作與文件依據，避免在摘要和詳情之間多次重試。缺少指定識別即停止，不能自動改成第一筆。另以兩個執行緒交錯 16 次連結異動及 32 次審閱，核對一般使用者看到的修訂、歷史筆數及目前關聯。送出命令時仍檢查使用者實際讀取的修訂。

另由管理者預先設定 [受託操作](../guides/desktop-participants.md)，以不同憑證逐一開啟一份工作。工作區先依身分範圍篩選待確認請求，再讀取內容。先前即使拒絕代送，仍會載入別人的資料，測試讀到 3 筆而預期僅 1 筆，且其他人的損壞資料會中斷讀取。修正後不同身分無法查看、重送或確認他人的操作。獨立審閱由 WorkRecords 在交易內核對文件歷來作者、定稿與預期修訂。管理者仍須確認現實中是不同人。

`34e7e66` 的 Linux 工作區 148 項通過，含受託模式 7 項，關閉 GUI 特徵時其中 5 項仍可執行。[原生鍵盤核准](../../src/Tests/Board/WorkflowBoard.Desktop.Tests.Rust/participants-linux.mjs)早期只靠固定等待，重跑曾逾時。改由視窗階段標題同步後，斷網、錯誤憑證、核對、強制中斷、查回與撤權連續五輪通過。另將 Windows GNU 版置於無網路的私人 Wine 前綴，從測試 HKLM 登入，鍵盤核准後工作修訂從 2 變成 3，核准人、事件及回條一致，確認後待確認意圖歸零。未核實機器 ACL、Windows 實機及 macOS。

重新取得焦點或三秒以上未繪製下一幀時，先停止顯示工作內容，再排入新的查核。修正前，撤權後的第一幀仍可讀到「關閉文件」，按 Ctrl + W 也會同時在輔助技術樹顯示「確認核准」和離開選項。現在[無頭測試](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/src/workspace/participant/tests.rs)核對兩者都不可見，舊動作不能沿用。閒置時間取單調時鐘與 UTC 經過時間中較長者，測試只推進 UTC 301 秒，再送先前的認領確認，修訂仍為 3 且無待確認操作。Linux 原生測試另在核對文件時暫停子程序，撤回授權後才繼續，連續三輪皆結束授權。這些結果沒有涵蓋作業系統真正休眠或視窗合成器保留的上次畫面。

[兩人原生交接](../../src/Tests/Board/WorkflowBoard.Desktop.Tests.Rust/handoff-linux.mjs)在前述私人 Xvfb 內，讓兩個執行綁定及工作區擁有者輪流開啟視窗。受託視窗用鍵盤和隔離剪貼簿。A 交回後強制終止，B 重開時不接管 A 的回條，A 查回並確認。B 重新承接後，擁有者以一般視窗寫入 C08，B 選取該版本完成 C14。過程只透過 UI 改動業務資料，每次操作以唯讀連線核對事件、修訂、回條及作者，最後從 A 的視窗重開。相同名稱的可攜紀錄保持原樣。

首次執行在 B 的認領步驟等不到回條。查閱各次 Tab 的焦點後發現，交接內容使捲軸出現，多了一個可聚焦控制項。修正鍵盤路徑後，Linux `359ab63` Release 獨立桌面 2 項通過，再連續三輪各通過 2 項桌面及 2 項還原。工作修訂從 3 到 10，原回報、E1 和 B 的成果分別符合共用交接資料。輸入由協作範例和情境提供，成果預期另從 `expected` 核對。無頭測試另驗指定觀察時間、逐項引用、識別碼衝突保留草稿及縮小後確認按鈕的位置。這些均為合成資料，未核驗跨帳號或跨平台交接。

## DT-09 單一 namespace 交換

Linux Debug 各以全新目錄跑 .NET API → Rust API、反向、.NET API → Rust Desktop Workspace、反向，四個方向通過。桌面僅使用測試專案的 desktop-transfer 範例逐次啟動，沒有本機 HTTP 或測試專用產品命令。兩個 API 用不同 bearer，桌面擁有者在資料空間初始化時產生綁定，不能自行核准。第一次執行桌面匯出方向時，測試端把不存在的來源 bearer 作為 undefined 傳入，觸發 Node 的預設目的憑證，events 回 200。改傳來源公開 principal 驗證 401，原本的 API 方向仍測失效來源 bearer。重跑四方向全過。

共用序號 9007199254740993、混合換行、二進位附件、原始回條與七個重新計算摘要的篡改反例。來源停止並移開後，目的端能繼續寫入。桌面套件上限 30,000,000 位元組，另測還原回條寫入失敗全數回滾、二者競爭空庫及重開復原。這四個方向未涵蓋 D1、跨系統安裝、受託核准紀錄或整庫轉移。

[FT-X07 桌面中斷](../../src/Tests/Board/WorkflowBoard.Desktop.Tests.Rust/tests/transfer.rs)在測試庫新增觸發器，僅在三筆事件、三份回條、工作和附件皆已寫入交易、還原回條即將寫入時暫停。另一連線確認七張業務及回條表合計零筆，只有原始意圖一筆。強制結束子程序仍無部分發布。以原意圖重開、重送、再次重啟後核對同一份回條及匯出，再新增一筆到修訂 4。Linux Release 以 `cargo test --release --locked -p desktop-tests --test transfer --test interruption -- --test-threads=1` 連跑五輪，每輪 9 項通過。這是程序中斷，未模擬硬體斷電。

另在 Linux Release 以鍵盤核准後匯出，移開來源工作區，分別交給[兩個 API](../guides/desktop-participants.md#把已核准的紀錄交給兩套後端)。拿掉審閱角色、修改原文、把核准者改為作者並同步改寫回條與快照，三份反例都重算摘要。兩端預檢及還原各自回傳 422 並保留空庫。合法還原保留原始三筆回條、換行及核准身分。桌面憑證不能作為 API bearer，另一位審閱者無法使用原操作取得原決定，新寫入者正常續寫到修訂 4。

在 [Linux Release 交換測試](../../src/Tests/Conformance/LocalRecords/run.mjs) 加入超過 64 位元的批號與小數後，.NET 匯出的包曾在 Rust 預檢得到 422 `package_hash_mismatch`。另一個可重現的問題是同一操作將 18446744073709551616 改為 18446744073709551617，兩個數字捨入後相同，導致錯誤重送成功。現在 [WorkRecords](../../src/WorkRecords/DomainCore/WorkRecords.Rust/src/data.rs) 按原始數字字串保存和計算摘要，保留 `-0`、`1.00`、`4.50E+02`。物件鍵依 Unicode 純量排序，重複鍵拒絕。修訂仍須符合整數及範圍限制，其他領域的安全整數規則不變。

事件、回條、SQLite 快照、未確認操作與匯出資料共用此表示。桌面通用檢視在無法精確呈現時將數字顯示為原文。使用者欄位名與序列化器的內部名稱相同也能往返。上述四個交換方向加入這些輸入後全數通過。此變更不重寫舊事件，若原值在舊測試版寫入前已捨入，無法由現存資料還原遺失的位數。

### Linux 系統檔案選擇器

[DT-09 檔案對話框](../../src/Tests/Board/WorkflowBoard.Desktop.Tests.Rust/picker-linux.mjs)透過 [usage_check](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/examples/support/picker.rs) 的兩個基於 eframe 的程序打開正式表單。預設測試仍以鍵盤填入路徑，另以 XTEST 操作系統選檔器，路徑包含繁體中文、空白和井字號。從原工作區選擇 5 位元組的二進位附件，選定匯出位置後再按一次瀏覽並取消。檢查取消沒有提前寫檔，完成匯出後移除原附件並關閉來源。第二個程序預檢並取消，再次選取、還原及另存。核對截止序號 3、原始套件未修改、附件逐位元組相同、重開後的事件和零筆待確認。

初次取消後找不到「未選取新路徑」，Portal 的父視窗也沒有 `WM_TRANSIENT_FOR`。選擇器現在保留先前的路徑並明示沒有新選取。使用者取消和系統服務不可用都可能得到空結果，仍可直接貼上絕對路徑。主視窗只在繪製自己的畫面期間把原生視窗交給 rfd，次窗無法從 eframe 取得各自的視窗控制代碼，不沿用主窗。Portal 測試逐次核對父視窗所屬程序。

Debian 13 x86_64、獨立 Xvfb、私有 D-Bus 和無網路的程序空間。使用 xdg-desktop-portal 1.20.3、xdg-desktop-portal-gtk 1.15.3 和另行限制為 Zenity 4.1.90 的環境各跑三次，每次六個對話框。兩組通過。Zenity 備援只核對操作，未確認父視窗。環境缺少 /dev/fuse，Document Portal 無法掛載。測試以本機路徑交換，沒有驗證 FUSE 文件授權、Wayland 原生選檔、次窗、Windows 和 macOS。

## 工作紀錄查詢與草稿

[共用查詢](../../src/WorkRecords/DomainCore/WorkRecords.Rust/src/application/directory.rs)先依標題或工作識別碼、狀態及完整外部連結篩選，再計算總數及分頁。個人人工紀錄預設一頁 30 筆，回傳摘要。可攜介面未指定筆數時回傳所有符合的完整紀錄。明示筆數為 1 至 100。狀態和外部連結仍區分大小寫。文字搜尋使用 ICU4X 的單一字元大寫對應，避免多字元展開或依前後文改變希臘字尾，這也用在協作工作流及固定目錄搜尋。[配對查詢](../../src/Tests/Conformance/LocalRecords/commands.mjs)涵蓋 21 組字元，包含繁體中文、全形、重音及補充平面文字。

[SQLite 查詢](../../src/WorkRecords/Infrastructure/WorkRecords.Sqlite.Rust/src/directory.rs)從相同讀取交易取得符合總數和該頁的工作，按識別碼排序。目錄只保留一頁的識別碼、標題、狀態及修訂。SQLite 仍需掃描範圍內的工作快照，不能把減少應用程式記憶體用量解讀成索引查找。桌面一次顯示 10 筆，確認新建後跳至它所在的頁面。從工作區選到一筆後才讀取詳細內容，若修訂已改變則要求核對。

[表單測試](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/tests/navigation.rs)覆蓋第三頁選取、同名切換，以及他人更改標題導致原紀錄不再符合篩選。後者保留舊草稿，清除篩選並返回原識別碼，停止送出。開啟對話框時停用背景控制，避免輔助操作送到背景的同名篩選。個人紀錄明確拒絕且未產生回條時可直接改正輸入。若 SQLite 寫入中斷，[工作區測試](../../src/Tests/Board/WorkflowBoard.Desktop.Tests.Rust/tests/transfer.rs)核對重開後保留未確認的原始操作。

## 桌面分項證據

以下是 Linux x86_64 的分項觀察，僅說明實際走過的入口。案例與驗收條件仍由 [DT-01～11](../specs/tests/desktop.test-spec.md) 管理。對照點 `c777b4c` 的 `cargo test -p board-desktop -p desktop-tests` 通過 44 項，`4818e85` 的 Workspace 預設與無 GUI 各通過 91、67 項，兩組重疊。

| 案例 | Linux 上觀察到的結果及重現入口 | 覆蓋限制 |
| --- | --- | --- |
| DT-01 | `1cb7355` 的 [package-linux.mjs](../../src/Tests/Board/WorkflowBoard.Desktop.Tests.Rust/package-linux.mjs) 在 Xvfb 解壓並啟動 `c777b4c` 的程式。程式取得空 PATH、新 HOME、預設資料位置。XTEST 以鍵盤建立兩個 Clinic，跨啟動仍有兩個 ID、各一筆回條。程序抽樣無 IP socket、CoreCLR、hostfxr 或 libnode。 | 另有[隔離建置與執行](#dt-01-隔離建置與執行)。抽查不能排除所有短暫連線，尚缺簽章與乾淨實機安裝。 |
| DT-02 | [navigation.rs](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/tests/navigation.rs) 延遲甲的讀取，清單同名，切到乙後看不到甲的「排班」。修正前因讀取停用切換而失敗。關窗前未送出的草稿不寫入。 | 無圖形測試注入 egui 輸入，作業系統前景切換另驗。 |
| DT-03 | [registry_check](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/examples/registry_check.rs) 在真實雙窗連續跑六次。先建立第三個同名產品，兩窗以修訂 1 送出早診及晚診。晚診衝突時保有輸入並顯示早診。關窗重開維持修訂 2，待辦及行事曆均為 0。另驗第二程序退出碼 1。 | UI 先後送出，並行競爭見 PR-02。Xvfb 使用軟體繪圖。 |
| DT-04 | [interruption.rs](../../src/Tests/Board/WorkflowBoard.Desktop.Tests.Rust/tests/interruption.rs) 在已存意圖、交付交易中、已提交三個時點終止子程序，沿用原操作重開。只有已提交者第一次可查回，其餘重試後各只成功一次。 | 另有 PR-03、DT-07。未模擬硬體斷電與系統休眠。 |
| DT-05 | [interaction.rs](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/tests/interaction.rs) 注入跨畫面的注音組字、確認和取消。階層可用方向鍵，重排另有按鈕。另驗 [Linux 桌面輸入及無障礙介面](#dt-05-桌面輸入及無障礙介面)。 | [Orca 與合成器](#orca-產品名稱與提示)已驗 Linux 的部分文字。Windows、macOS 實機讀屏、輸入法、對比、縮放及焦點仍待走查。 |
| DT-06 | 關窗丟棄接收端，回覆留在本機待核對。刻意使待辦回條指向別的操作時，不能清除原意圖。 | 沒有另行維護的 C ABI 或跨語言釋放呼叫。[Linux 原生記憶體診斷](#dt-06-資源診斷)仍有非零結果。 |
| DT-07 | [雙來源驗收](#dt-07-雙來源驗收)使用 SI 原始資料，另在 UI 重現競爭後重新選取。 | Linux X11、Wayland 另有兩個程序先後開窗查回及解除的驗證。 |
| DT-08 | 使用[共用交接資料](../../src/Tests/Conformance/WorkflowCollaboration/handoff.json)核對兩個 API 的 MCP 以及[桌面重啟讀回](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/tests/authorship.rs)。A 的進度時間與 E1 不會轉到 B 名下，B 的成果與判定獨立保留。原生 UI 顯示兩位作者，不提供代報。 | A、B 在 MCP 各有測試憑證。桌面另有[受託模式](../guides/desktop-participants.md)，管理者分發不同身分，需輪流開啟。未提供 OS 帳號間的隔離或可信電子簽章。 |
| DT-09 | [四方向交換](#dt-09-單一-namespace-交換)，另驗原生審閱結果交給兩個 API、GUI 匯出、預檢、取消、還原及附件另存。 | 驗證範圍為單一 namespace，另驗 [Linux 系統檔案選擇器](#linux-系統檔案選擇器)。 |
| DT-10 | [升版與離線備份](../../src/Tests/Board/WorkflowBoard.Desktop.Tests.Rust/tests/upgrade.rs)從第二版桌面格式復原未確認意圖及回條。另驗使用中、路徑連結、遺失、截斷、空間不足、遷移中斷、降版及 [.NET 測試檔與日誌](../../src/Tests/Board/WorkflowBoard.WebApi.Tests.Rust/storage.mjs)原樣保留。 | Linux 另驗[限額檔案系統](#dt-10-限額檔案系統)及 [ZIP 更新與移除](#dt-10-linux-安裝升級與移除)。未驗簽章安裝器、Windows 與 macOS 更新及移除、實體磁碟故障。 |
| DT-11 | [共用 UI 情境](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/tests/support/usage.rs)另由 [usage_check](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/examples/usage_check.rs) 開七次原生視窗，包含快速建立工作流、跨產品總覽及狀態分組。Bug 移入與移出後重開比對另六張卡和整份行事曆，另從空產品核對[整批排程](#dt-11-排程預覽與改排)。驗收站失敗後重試及讀回，正式站僅有成功嘗試，分別回查部署。部分觀察縮減後核對[兩個同名同號議題](#dt-11-不同儲存庫的同號議題)，移除來源目錄後取回 v1 的完整 CRLF 位元組。 | Linux 另以視窗實拖範例 Epic 從 Active 到 Done，待辦 10 → 11，行事曆維持 1。尚缺 Windows／macOS 實機。 |

`cargo test --workspace --no-default-features` 不建置 GUI。預設測試會編譯 egui，使用畫面事件與輔助技術節點測試同步、切換和操作。實體平台視窗由 `window_check`、`registry_check`、`selection_window` 與 `usage_check` 建立。後三項以程式注入 egui 事件。Linux ZIP 測試另使用系統 X11 事件，三種證據需分開解讀。

### DT-02 編輯紀錄隔離

`cargo test --release --locked -p board-desktop --test interaction undo` 的兩個案例在修正前，取消「來源甲」並開啟另一個產品，Ctrl + Z 把「目標乙」改成「來源甲」。同時開啟兩個視窗時，副窗也會復原為主窗的名稱。編輯內容尚未寫入資料庫，問題出在共用的 egui 暫存資料。現由每個視窗保存元件狀態，結束編輯或切換產品時清除文字的復原紀錄，關閉視窗就釋放。全域對比和主視窗的選檔對話框獨立處理。

[兩個回歸案例](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/tests/interaction.rs)核對各窗仍可復原自己的變更。另從修改 Epic 返回、新增 Feature 並復原，重開資料庫仍只有原來的 Epic。受託者取消進度後曾留下兩份文字編輯紀錄，現核對取消或撤權後為零，原工作修訂仍為 4。這是應用程式狀態管理，無法保證作業系統或配置器內的舊位元組已清零。

### DT-02 跨視窗拖曳

在同一個 egui Context 的兩個 viewport 分別選同名產品，各自建立相同識別碼的一對 Epic。用指標事件於第一窗按住排序手把，拖到第二窗的另一列再放開。測試先核對放開前兩窗都能看見有效的拖曳資料，再讓兩個視窗與背景工作退出、直接重開 SQLite。[回歸測試](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/tests/navigation.rs)在修正前讀到第二產品的待辦修訂 3，預期為 2。

egui 會在視窗間共用拖曳資料，業務上的卡片識別碼只在產品內唯一。現在[來源](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/src/planning/drag.rs)同時記錄窗格實例、產品、頁籤及待辦修訂。樹狀排序、狀態轉換、交付及部署欄位只接受相同來源。測試確認雙方重開後均為修訂 2，原序及卡片識別碼相同，沒有待確認寫入。同窗排序、拖到另一個狀態及拖到交付欄仍有獨立成功案例。這裡驗證的是輸入事件的歸屬，沒有主張各作業系統都會將按下及放開送給不同的視窗。

## DT-01 隔離建置與執行

在 Debian 13 x64 用 [bubblewrap 驗收工具](../../src/Tooling/Architecture/standalone-linux.mjs)重新建置 `4222410` 的兩個產品。第一次隔離環境漏掛 Debian 連結的 Linux UAPI 標頭，SQLite 在編譯時找不到 `asm/types.h`。補上唯讀標頭目錄後，從空白產物目錄以 `cargo build --release --frozen` 完成兩個產品和桌面測試程式。外層以 Node 列出輸入並執行工具。內層編譯環境斷網，只提供已下載的套件、Rust 和 C 建置依賴、受版控的 Rust 原始碼、清單及共用 JSON，不掛入 .NET、Node、資料庫或先前的產物。見[重跑方式](../../src/README.md#linux-獨立性驗收)。

在工作樹繼續改程式時，原先逐檔掛入工作樹的建置曾將較早的紀錄核心和較新的 API 一同編譯，發生 E0599。現在先記錄啟動時的 HEAD，再用 Git 取出同一提交內的程式、字型和驗收檔。重新以 `6af9eff` 從空目錄建置兩個產品及 `registry_check`，分別耗時 4 分 9 秒和 1 分 44 秒。以下直接 HTTP 與原生視窗測試都通過。這是隔離驗證時間，未用於比較一般建置時間。

- 直接 HTTP 只提供指定 Rust API、Node、必要系統函式庫和原始 PR 執行器。PR-01～03、ReadOnly 通過，驗證多次啟動、雙窗競爭所需的寫入行為與回條。沒有 YARP、React、瀏覽器或 .NET。
- `registry_check` 在獨立 Xvfb 開原生雙窗。僅掛入該執行檔和系統相依，無網路服務。通過同名切換、改名衝突和重開資料驗收。
- 解壓測試採用另一批單獨封裝的 [Linux ZIP](rust-performance.md#後續桌面封裝驗證)。`package-linux.mjs` 一般及 `--offline` 兩種方式均通過。後者每次啟動都只將同一個暫存資料目錄交給桌面執行檔，在獨立程序及網路命名空間內只看到 loopback 介面。程序映射與開啟的 IP socket 由外層檢查。X11 鍵盤實際建立兩個同名產品，第二個程序拒絕開啟，關閉後重啟原工作區成功。

這些測試在已安裝開發工具的主機上限制可見的檔案與程序，未驗證乾淨實機安裝、套件簽章或實機驅動。沒有將測試工具、開發套件或系統函式庫一起封入產品。

### Wayland 視窗驗證

在 Debian 13、Weston 14.0.2 的 headless backend、Pixman 合成與 Mesa 軟體 OpenGL 上，以無 X11、無網路的隔離程序執行 Release 範例。舊版兩項檢查分別在 20 與 12 秒逾時。Wayland 訊息已建立兩個 `xdg_toplevel`，但 winit 無法取得全域位置，所以 egui 的 `inner_rect` 為空。現在從原生視窗控制代碼辨識 Wayland，並核對兩個視窗的不同識別碼、winit 焦點與縮放資訊及實際可用視圖尺寸。其他平台保留有位置的矩形檢查。[共用判定](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/examples/support/mod.rs) 只在測試範例編譯。

[獨立的 Wayland 驗收](../../src/Tests/Board/WorkflowBoard.Desktop.Tests.Rust/wayland-linux.mjs) 沿用正式入口的渲染及資料存取，從通訊紀錄關聯 `xdg_toplevel`、`xdg_surface` 與實際繪圖 surface。逐扇確認收到 configure、掛上影像緩衝區並提交後才銷毀。只看到裝飾或內嵌對話框不算成功。雙窗、同名競爭改名與重開、雙來源復原、五個使用情境、32 輪關閉次窗分別觀察到 2、2、2、5、33 扇視窗。雙來源復原和使用情境要求每個程序各開一窗，其餘三組均須有兩個同時存在的原生頂層視窗。重現指令見[執行手冊](../../src/README.md#rust-原生桌面)。此環境沒有實體輸入裝置，Weston 報告找不到三種拖曳游標，不能由此推論 Wayland 鍵盤、輸入法、拖曳、讀屏或顯示卡相容性。

### Linux 上的 Apple Silicon 交叉檢查

2026-12-29，產品樹 `f505639`，Rust 1.101.0，目標 `aarch64-apple-darwin`。沒有 Xcode、Apple SDK 或授權簽章憑證。使用 Zig 0.15.2 的 Darwin 系統標頭和編譯工具。先用臨時 shell 包裝把 cc-rs 傳給 Clang 的 `--target=arm64-apple-macosx` 移除，其餘參數原樣傳給 `zig cc -target aarch64-macos.12.0`，封存工具用 `zig ar`。第一次不轉換引數時，Zig 對 SQLite 回報 `unknown architecture: 'arm64'`。建置環境為 `MACOSX_DEPLOYMENT_TARGET=12.0`，設定 `CC_aarch64_apple_darwin`、`CXX_aarch64_apple_darwin`、`AR_aarch64_apple_darwin` 和 `CARGO_TARGET_AARCH64_APPLE_DARWIN_LINKER` 指向對應的臨時工具。這些設定不進入正常產品建置。

| 操作 | 實際結果 |
| --- | --- |
| `cargo check --workspace --all-targets --all-features --locked --target aarch64-apple-darwin` | 通過，包括 eframe、AccessKit、SQLite 與桌面測試。SQLite 物件確認為 arm64。 |
| 同樣參數的 `cargo clippy` 加 `-- -D warnings` | 通過。 |
| `cargo build --locked --release -p board-desktop --lib --target aarch64-apple-darwin` | 產生 13,142,376 bytes 的 Rust 函式庫。封存中有 16 份物件，抽查為 64 位元 Mach-O arm64。 |
| `cargo build --locked --release -p board-desktop --bin board-desktop --target aarch64-apple-darwin` | **連結失敗**。Linux 查無 `xcrun`。連結器找不到 objc、iconv，另需要 AppKit、ApplicationServices、Carbon、CoreFoundation、CoreGraphics、CoreVideo、Foundation、OpenGL。未產出可執行的桌面應用程式或安裝包。 |
| `cargo build --locked --release -p board-api --target aarch64-apple-darwin` | 初次缺 iconv。僅為此 API 的交叉連結試驗，從臨時包裝移除未用的 `-liconv` 和 `-framework CoreFoundation`，沒有允許未解決符號。保留缺 `xcrun` 的警告，產出 13,963,488 bytes、arm64、`MH_EXECUTE`、`NOUNDEFS`，動態相依只有 `/usr/lib/libSystem.B.dylib`。未執行。 |

連結器記錄的最低版本或 SDK 標記無法證明平台可用。這些步驟僅用於 Linux 交叉檢查。在 Apple Silicon 實機應用 Xcode 的原生工具，依[一般平台命令](../../src/README.md#rust-對照版)與 [macOS CI](../../.github/workflows/rust.yml)重建及驗證，不使用上述臨時包裝、移除旗標或把交叉建置輸出當作散布檔。

## DT-05 桌面輸入及無障礙介面

[Linux 測試](../../src/Tests/Board/WorkflowBoard.Desktop.Tests.Rust/accessibility-linux.mjs)從獨立 D-Bus 工作階段透過 AT-SPI 找到工作區、建立產品，直接呼叫按鈕動作。原先視窗缺少可用名稱，欄位驗證有重複的錯誤標籤。修正後視窗以動作或已儲存名稱及短識別碼標記，草稿不進入標題。空名稱只產生一個錯誤通知，焦點停在有標籤和長度說明的欄位，成功後另有登錄修訂狀態。測試對照 X11 視窗名稱和無障礙名稱，關窗後以 SQLite 核對一筆回條及零筆未確認意圖。

Debian 13、Xvfb、Fcitx 5.1.12、新酷音 5.1.7、libchewing 0.9.1。英文和注音各三輪通過。以 Ctrl + Space 切換，在 XIM 輸入「ㄋㄧˇ ㄏㄠˇ」後先 Esc 取消再重打，以 Enter 確定組字，兩步都沒有觸發表單儲存。Ctrl + Enter 後讀回「你好」。另試在無障礙按鈕觸發驗證後、第一個實體按鍵前，直接用 `fcitx5-remote` 切換，輸入法有時尚未取得 XIM 焦點，無法據此保證遠端切換。測試採用工作區內的使用者快捷鍵。此批未使用讀屏工具。[Orca](#orca-產品名稱與提示)與 [Wayland](#dt-01-隔離建置與執行)分別在後續另行驗證，尚未組合測試。

可在應用程式內切換標準或高對比，所有視窗共用當次設定。高對比以黑框、黃底選取和藍色焦點框區別狀態，既有狀態文字和鍵盤操作保留。未自動套用作業系統高對比設定。於 760 × 510 視窗連續放大五次後，AT-SPI 量到改名按鈕寬高均超過原先的 1.2 倍，切換模式後仍可操作。150% 時原先 Sprint 篩選遭裁掉，測試量到可用寬 506 點、控制項右緣 581 點。改以目前列剩餘空間換行後，506、545、580、633、760 點都可看見完整控制項並選擇 Sprint。表單中以快捷鍵切換對比仍可在同一焦點繼續輸入，取消後沒有寫入。

驗收增加儲存後鍵盤搜尋、方向鍵選取、Enter 返回、F2 改名、Esc 取消和原選取的焦點。兩種實際失敗都另有畫面事件測試。原版關閉對話框後未回到產品操作。修正後再測發現，焦點離開搜尋欄時，若輸入法停用通知與下一次 Enter 同一畫面抵達，即使沒有組字也會吃掉按鍵。現在只保護正在進行或剛送出的組字。另以 SQLite 觸發器拒絕清理某個意圖，確認正常回條處理期間不顯示復原對話框，清理失敗或仍有另一個視窗的寫入待確認時才要求核對。Linux Release 英文、注音各連續五輪通過，按鍵各送一次並等待標題與焦點，沒有重送按鍵。

### Linux 多視窗讀屏

DT-02、05、06。由 [egui 的介面樹](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/src/platform/atspi.rs)接至系統 AT-SPI。eframe 0.33.3 的 glow 主機只替主窗啟動 AccessKit，0.34.3 和 0.38.1 的同一路徑也只建立主窗 adapter。`88df1cb` 的原生視窗測試能在程序內分別觀察兩份介面樹，對照 X11 的兩扇實際視窗，系統卻只有一個 frame。以同一執行檔重跑新測試，在等待第二個 frame 逾時。

Linux 保留 egui-winit 的 AccessKit 輸出，改由桌面主機為每個視窗建立 accesskit_unix 0.17.2 adapter。即時繪製副窗會先於主窗完成，Unix adapter 依遞增識別順序查找視窗。曾在同程序第二次開啟主窗時觸發查找失敗並中止。現在收齊一輪的輸出後，依原生視窗建立順序發布。每扇窗的動作佇列只存活至該窗關閉。晚到的訊息不能使用相同視窗位置操作下一份草稿。關窗時先移除焦點再撤下整份介面樹。若只解除應用登錄，舊按鈕雖已拒絕操作，連線仍每關一窗留下一個失效物件。

[外部驗收](../../src/Tests/Board/WorkflowBoard.Desktop.Tests.Rust/accessibility-linux.mjs)用私人 Xvfb、xfwm4 和 D-Bus。單用 Xvfb 移窗時，X11 位置已變，winit 卻可能要到下一次按鍵才更新。視窗管理員會提供相對於根視窗的移動通知。另在讀屏已啟用的副窗且有螢幕位置時，排定一秒後更新主窗。無讀屏、單窗或無全域座標時沒有這個計時器。另用不含視窗管理員的 Xvfb 驗證六次開關，12 次定位都有更新。測試以兩次定位消除裝飾邊框的影響，第二次水平 70、垂直 40 像素，AT-SPI 按鈕必須移動完全相同的距離。從副窗開啟和取消改名、確認主窗未變、移除舊物件、重開後拒絕原按鈕，最後查回一筆建立與零筆意圖。

啟用注音時另有輸入法問題。使用 Debian 13 的 Fcitx 5.1.12，副窗移動後曾經過七秒仍未回報新位置，即使有 xfwm4 和定時重繪也一樣。該次主執行緒在 `XSetICFocus` 內等待 XIM 回應。另以兩個空白 Xlib 視窗和 `XIMPreeditNothing | XIMStatusNothing` 各切換 500 次焦點，逐次 `XUnsetICFocus` 舊窗後 `XSetICFocus` 新窗，三輪中間加 `XSync`、另三輪不加。5.1.12 有 4/6 輪在 2.4 秒逾時。保留 Xlib、新酷音、libxcb-imdkit 與顯示環境，改用 Fcitx 5.1.25 後 6/6 輪完成。新版包含[上游 XCB 事件遺失修正](https://github.com/fcitx/fcitx5/commit/5a8752922f34539da621bf65e78e094789eab573)，未逐一隔離兩版之間的變更。遇到此情形建議更新輸入法，驗收仍要求移窗後無需任何按鍵即可取得正確位置。

單純確認 SQLite 中有「你好」無法發現候選窗缺失。Fcitx 5.1.25 若缺少新版 libwayland-client，`classicui` 因找不到 `wl_fixes_interface` 未載入，輸入仍能送出。現經 D-Bus 確認使用中的介面，檢查兩次組字時只有一扇可見的 Fcitx 輸入窗，左上角在產品名稱欄位旁，取消和送出時皆收起。缺模組的環境會在介面檢查失敗，實際回應為空字串。只給測試輸入法使用 libwayland-client 1.26 後，四輪完整流程成功。這批仍是 X11。另在連續移動視窗的長測中，`xdotool windowmove --sync` 曾在第二次移窗後仍讀到前次位置。驗收只送出一次移動，分別等候 X11 與 AT-SPI 抵達同一組確切座標，再讀回 X11 位置。

`--reactivate` 先開三窗再啟用服務，關閉服務並重新連線兩次，再用第三扇窗開啟、取消表單。接著執行 [viewport_lifetime](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/examples/support/lifetime.rs) 的 `--workspace 2 --sessions 32 --inspect`。每次結束主事件迴圈後等候外部逐一確認資料庫已重新開啟、所有視窗和控制項已從系統匯流排撤下、egui 和 OpenGL 的弱引用都無法再取得物件。若介面執行緒中止，即使程序結束碼為零也判定失敗。此檢查點只存在於診斷程式。請從[執行說明](../../src/README.md#rust-原生桌面)重跑。

先在尚無介面樹時設定焦點，AccessKit 只會通知節點取得焦點。此時 Orca 雖然顯示已消耗數字鍵盤 Enter，視窗仍收到普通 Enter，取消改名後查詢位置會再開啟表單，Alt + F4 進入關閉確認。改為先發布視窗再交付焦點，並清除服務上次斷線時保留的焦點。否則外部觀察的三輪 `Window.Activate` 依次為 1、0、0。現在以 `dbus-monitor` 在上述獨立的測試匯流排只觀察此事件，每輪恰好一次，目標為當前聚焦的主窗。三次完整重跑都通過，共核對 96 次關窗後的物件。另以 [Orca](#orca-產品名稱與提示) 驗證 5 次，查詢產品位置後仍回到已儲存產品，普通 Enter 仍可選取。

啟用 AT-SPI 的額外長測使用 Xvfb、單獨的 D-Bus 工作階段及 `viewport_allocations`。x86_64 Release 在調整首次焦點順序前，工作區第 100 到 500 次副窗關閉後 Rust 存活配置均為 1,487 塊、16 個檔案描述符。另在同程序每次開啟兩扇副窗，結束事件迴圈後，第 1 到 64 次工作區的 Rust 存活配置從 242,553 bytes、263 塊到 246,585 bytes、265 塊，描述符均 14 個，SQLite 回報 0。RSS 從 89,288 到 186,468 KiB，不能據此認定所有資源都已釋放。另見[資源診斷](#dt-06-資源診斷)。

### Windows 與 macOS 副窗的讀屏介面

主窗沿用 eframe 提供的 AccessKit。副窗在原生視窗顯示前，分別用 [UI Automation](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/src/platform/peer/windows.rs) 和 [AppKit](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/src/platform/peer/macos.rs) 連接。eframe 的即時繪製回呼不提供原生 handle，故以僅在隱藏階段使用的隨機標題，在本 GUI 執行緒或本程序找唯一符合的視窗。顯示前先換成一般標題。無法確認唯一視窗時不掛接，副窗提示使用主窗。Linux、Windows、macOS 共用[視窗動作佇列](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/src/platform/reader.rs)。遲到的回呼只持有舊佇列的弱引用，不能送到其他視窗。測試涵蓋同一視窗位置重開、動作只取一次及跨窗拒收。

Linux 共用佇列改動後的 Release 桌面和工作區測試 146 項通過，另重跑兩輪三窗重連及各 32 次工作階段。改動前以 Fcitx 5.1.25 及 `--chewing --cycles 68` 完成 68 次開窗、移動、改名表單取消、關窗及舊物件檢查。

開發中在 Linux 對 Windows GNU x64、Apple Silicon 的全工作區、全功能和所有目標通過 Clippy。Wine 10 可開 Windows GNU 兩窗，確認 adapter 已建立，另以鍵盤切窗取消五次草稿並讀回三張空表。取得焦點需另外操作，已讓作業系統在首次顯示時按預設規則啟用視窗，並重建 Windows GNU 執行檔。最後的焦點交付未在 Windows 或 macOS 觀察。Wine 10 和 12 RC3 可查主窗標題，但 `RawViewWalker` 回 `E_NOTIMPL`，未驗證 UI Automation 子樹。調整期間另一次 Windows 範例批次在 `selection_window.exe` 尚未產生時啟動，`usage_check` 執行到第五項後逾時。後續完成建置，沒有將該批列為通過。macOS 未在有 Apple SDK 的主機連結或執行。請在原生系統從讀屏工具確認兩個視窗的獨立焦點、表單操作與銷毀。

### Orca 產品名稱與提示

[原生讀屏測試](../../src/Tests/Board/WorkflowBoard.Desktop.Tests.Rust/screen-reader-linux.mjs)從上列 AT-SPI 入口加 `--orca`，使用私人 Xvfb、D-Bus、工作區、偏好設定和 Speech Dispatcher Unix socket。以 Ctrl + N 和 Orca 的數字鍵盤 Enter（查詢目前位置）確認名稱欄及儲存快捷鍵。空白送出只讀一次錯誤，沒有建立意圖及產品。輸入 Clinic 後錯誤旗標消失，確認後核對合成器收到的修訂，搜尋、向下選取、Enter 返回再用 F2 開始改名。輸入草稿後 Esc 返回，焦點回到變更名稱，SQLite 仍只有一筆建立回條與零筆意圖。

初次實測 AT-SPI 有一則通知，卻收到兩次同樣的 Orca `SPEECH OUTPUT`。分別來自通知和焦點欄位的描述變更。現在欄位有穩定的說明和必填屬性，同一份應用驗證結果由一個通知呈現。欄位只在輸入無效時參考它。直接檢查 [egui 輸出](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/tests/navigation.rs)也驗證文字片段屬於同一通知，變更為有效名稱後清除。舊執行檔在改正後仍停於「請核對」，新測試在該處失敗。

Debian 13 x86_64、Orca 48.1、AT-SPI 2.56.2、Speech Dispatcher 0.12、eSpeak NG 1.52。第一次語音服務找不到音訊外掛，其後備援模組啟動。改正模組及語言資料目錄後，測試要求合成引擎選用 `zh-tw`，核對 Orca 的順序與實際交給 eSpeak 的欄位、錯誤、修訂和產品識別。音訊送至 ALSA null，未驗發音。Linux Release 在無網路、無實體音訊裝置的隔離程序連續六輪通過。Orca 啟動時曾警告 AT-SPI cache 介面不存在，仍能直接取得物件及事件。快捷鍵進入欄位時有時只讀標題，不能保證自動讀出全部提示。另跑英文、新酷音各四輪及桌面、工作區 138 項。這些結果不代表 Narrator、VoiceOver 或原生平台輸入法。

### 繁體中文備援字型

Windows GNU 版在只提供 DejaVu 的 Wine 10、Xvfb 環境中，原本首頁的漢字都呈現為空框。修正後在同一環境重新開啟，能看清首頁、按下「建立範例產品」、讀取「預約服務」和七張卡片。這項檢查涵蓋實際繪製，沒有在 Windows 實機測過微軟正黑體或文字輸入服務。Linux 測試另以損壞字型和不存在的字型索引確認跳過與回退。缺字的測試在加入備援前失敗，之後通過等寬、比例字型及範例文字外框檢查。

[Board TC Regular](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/assets/OFL.txt) 是 Noto Sans CJK TC Regular 2.004 的改名子集，收錄 Big5 第一字集 5,401 字、注音、標點與產品介面字元，共 5,474 個碼位。原始授權 SIL OFL 1.1、著作權與變更說明置於字型中及測試包的第三方聲明。桌面程式內嵌 1,326,752 位元組的 OTF，不需安裝字型。優先使用可繪製繁中的系統字型。罕用字、其他語言與特殊符號仍可能缺字。

維護者可從 `src` 用 FontTools 4.61.1 及 Debian `fonts-noto-cjk` 版本 `1:20240730+repack1-1` 核對。下列命令逐位元組核對成功，輸出 SHA-256 為 `b5188b82de83e867ef116ce190c2004f2ff33f772fdfd5f28c31c6305f280899`。僅在更新字集時移除 `--check` 重建。Cargo 和產品不需要 Python。

```bash
"$(uv python find --no-python-downloads)" Tooling/Desktop/compact_font.py /usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc --check
```

## DT-06 資源診斷

[生命週期測試](../../src/Tests/Board/WorkflowBoard.Desktop.Tests.Rust/tests/lifetime.rs)暫停工作執行緒，讓 32 個視窗分別提交後立刻關閉，每窗另送一次不同內容的輸入。等待佇列排空，重開工作區只看到原始 32 筆寫入、32 筆待確認意圖，各有自己的回條。第二次查詢仍是同一決定，確認後重開無待處理項目。另以[原生視窗程序](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/examples/viewport_lifetime.rs)在 Linux Xvfb 每次等到系統回報副視窗已消失才開下一窗。各 32 次的 `/proc/self/fd` 數量在空白對照固定 11、實際工作區固定 12（含讀目錄的描述符）。退出圖形事件迴圈後重開工作區成功。此處驗證資源生命週期，不量啟動時間。

以下為 Valgrind 3.24.0 Memcheck 的獨立診斷。為避免更動主機，使用 Debian 套件解開的 glibc 2.41-12+deb13u5 載入器、程式庫及配對除錯符號。兩個圖形程序使用相同 Xvfb 與 Mesa softpipe，各開關副視窗兩次，原始命令未套用專案抑制規則。

| 觀察 | 確定遺失 bytes | 間接遺失 bytes | 可能遺失 bytes | 結束仍開啟的描述符，扣掉標準輸入輸出 | 退出碼 |
| --- | ---: | ---: | ---: | ---: | ---: |
| 無 GUI 的 5 個 lifetime 測試 | 0 | 0 | 64 | 0 | 0 |
| eframe 空白對照 | 1,052 | 107,072 | 638,545 | 2 | 31 |
| eframe 載入工作區 | 1,412 | 107,072 | 638,545 | 2 | 31 |

兩個視窗程序均完成兩輪開關。兩份報告都保留 X11 連線與 winit 的 calloop ping，三處確定遺失的配置堆疊經過 `libGLX_mesa`。工作區另有 168、192 bytes 顯示為動態載入器 `_dl_map_object_deps` 與 `resize_scopes`。沒有看到無效讀寫。仍有非零診斷，尚未定位全部原因或證明資源完全釋放。這三次使用不同的檢查範圍，不能把差額直接算成每個視窗的耗用。Windows 及 macOS 記憶體診斷未執行。

後續以 42 層堆疊重跑三輪開關，確認上面的 360 bytes 都發生於 X11 初始化，分別經過 XkbCommonX11、Xcursor、Xlib 及 XInput2。檢查發現最早的量測在建立視窗前已啟動 Worker，而正式產品是在 eframe 初始化後才啟動。現保留最初的啟動順序為 `--early-worker`，`--workspace` 採用正式順序。這項修正只改量測程式。

用 `e3e4828` 產品搭配修正版，在相同 Linux Xvfb、softpipe、Memcheck 3.24.0 下，每種模式 2 輪開關。正式順序與空白對照各有 1,052 bytes 確定遺失，提前啟動組仍為 1,412 bytes。三組間接遺失均為 107,072 bytes，可能遺失 638,545 bytes，皆有兩個額外描述符，皆回 31。共同的三筆配置由 GLX 初始化進入 Mesa。原本的差額隨執行緒啟動順序而變動，沒有證據把它算成每次打開工作區的資料遺失。另在不掛 Memcheck 時三組分別完成 32 輪，結束後工作區均能重開。沒有增加忽略規則。仍須在目標作業系統及實體顯示卡量測。

在安裝匹配的 Valgrind、libc6-dbg 和 Xvfb 的 Linux x86_64 可從 `src` 重跑。旗標將確定遺失、無效存取或描述符錯誤回報為非零。請分別保存退出碼。

```bash
cargo build --release --locked -p board-desktop --example viewport_lifetime
opts="--num-callers=42 --track-fds=yes --error-exitcode=31 --leak-check=full --show-leak-kinds=definite --errors-for-leak-kinds=definite"
CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUNNER="valgrind $opts" cargo test --locked -p desktop-tests --no-default-features --test lifetime -- --test-threads=1
export LIBGL_ALWAYS_SOFTWARE=1 GALLIUM_DRIVER=softpipe
for mode in control workspace early-worker; do
  xvfb-run -a -s '-screen 0 1440x960x24 -nolisten tcp' valgrind $opts target/release/examples/viewport_lifetime "--$mode" 2
  echo "$mode status=$?"
done
```

### Wayland 與視窗存活量

相同 Memcheck 與 softpipe，換成 Weston 14.0.2 無頭 pixman 合成器，以 `d2542f3` 的視窗測試各開關 2 次。正常工作區、空白對照、提早啟動三組都完成操作，但皆為退出碼 31。三組確定和間接遺失均為零，可能遺失依序為 637,505、637,505、3,999,353 bytes。後續用 `--show-leak-kinds=definite,possible` 重測提早啟動，為 637,505 bytes，沒有穩定重現差額。每組均有一個未關閉的描述符，堆疊從 eframe 的共用事件迴圈經過 winit 到 calloop 的 `make_ping`。沒有發現越界讀寫。沒有新增抑制規則，仍保留失敗結果。

在只供測試的 Linux 帳號使用上段 `opts` 及軟體繪圖設定，可分別重跑。等 Weston 建好通訊端後，在同一份環境執行第二段命令。

```bash
unset DISPLAY
export XDG_RUNTIME_DIR="$(mktemp -d)" WAYLAND_DISPLAY=board-test
weston --no-config --backend=headless --renderer=pixman --width=1440 --height=960 --idle-time=0 --socket="$WAYLAND_DISPLAY" &
compositor=$!
```

```bash
for mode in workspace control early-worker; do
  valgrind $opts target/release/examples/viewport_lifetime "--$mode" 2
  echo "$mode status=$?"
done
kill "$compositor"
wait "$compositor"
```

[視窗測試](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/examples/support/lifetime.rs)的 `--sessions` 在單一程序反覆啟動並關閉整個主窗。每輪重開同一個工作區，確認沒有新增產品及待確認操作。對照組不得產生任何存檔。用弱參照檢查 egui 外掛和 glow 的 OpenGL 介面是否仍有持有者，另驗 App 實例已釋放。這只驗 Rust 端的物件生命週期，無法涵蓋原生驅動的內部物件。Linux 在 Xvfb 與 Weston，各三種啟動順序執行 `2 --sessions 96`，每次回到主程式兩個計數都為零。含讀目錄的描述符在各輪結束時分別是 10 和 12。

另以[獨立量測版](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/examples/viewport_allocations.rs)取樣，啟用與工作區量測相同的配置計數器。每個 `allocation` 行包含關窗次數、Rust 存活配置、SQLite、工作集與平台可取得的控制代碼。此處 `fileDescriptors` 扣掉列舉目錄本身。只量生命週期，與前節 Memcheck 和使用者延遲分開。以下在 X11，Wayland 請在上述 Weston 環境移除 xvfb-run 部分，兩組都使用 Mesa 預設軟體繪圖，不設 `GALLIUM_DRIVER`。

```bash
unset GALLIUM_DRIVER
export LIBGL_ALWAYS_SOFTWARE=1
cargo build --release --locked -p board-desktop --example viewport_lifetime --example viewport_allocations
for mode in control workspace; do
  xvfb-run -a -s '-screen 0 1440x960x24 -nolisten tcp' target/release/examples/viewport_allocations "--$mode" 1000
  xvfb-run -a -s '-screen 0 1440x960x24 -nolisten tcp' target/release/examples/viewport_allocations "--$mode" 2 --sessions 96
done
```

以 `2f3ff1e` 的桌面程式、上述配置計數器量測。第 200 → 1,000 次關閉副窗，X11 工作區從 42,650,493 bytes、1,679 筆增至 43,616,893 bytes、5,679 筆。Wayland 工作區從 42,649,346 bytes、1,911 筆增至 43,609,602 bytes、5,911 筆。兩組空白視窗也增加約 250 KiB，筆數分別維持 512、723。SQLite 在每次取樣皆為零。整個主窗退出事件迴圈後，X11 工作區第一輪 103,164 bytes，第 96 輪 109,212 bytes，均 84 筆。即使重開後工作區能重新取得鎖，長時間保留主窗的情形仍要查明。

### 結束副窗後不保留舊編輯資料

`4ccf5b0` 將視窗元件資料歸還個別視窗後，相同 X11 工作區測試從第 200 次的 880 筆到第 1,000 次的 1,680 筆，每次仍多一筆。egui 0.33 的焦點資料會沿用 viewport ID。現在只有在應用程式已移除視窗，且 winit 輸入也不再列出該窗後，才可再次使用它的 ID。新窗自有選取、焦點、編輯狀態及回覆通道。正式入口與視窗診斷共用[識別碼選取](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/src/platform.rs)。

以下數字取自重新執行上述配置量測。各組從第 200 到 1,000 次逐次取樣，共 801 筆。描述符不含列舉自身。SQLite 取樣時均無存活配置。

| Linux 顯示及案例 | 第 200 → 1,000 次 Rust 存活 bytes | 期間存活配置筆數範圍 | 描述符 |
| --- | ---: | ---: | ---: |
| X11 空白 | 42,353,470 → 42,359,614 | 512～513 | 10 |
| X11 工作區 | 42,427,816 → 42,433,960 | 681～682 | 11 |
| Wayland 空白 | 42,350,127 → 42,350,127 | 723～725 | 16 |
| Wayland 工作區 | 42,426,797 → 42,426,029 | 892～919 | 17 |

另各重開整個應用 96 次，四組每次離開事件迴圈後均未保留 egui 及 glow 的觀測物件。X11 實際工作區的程序常駐量為第 1 輪 87,728 KiB、第 96 輪 181,360 KiB。Wayland 兩次分別為 95,012 和 162,212 KiB。此數字包含圖形驅動與配置器保留的記憶體。

[雙窗登錄](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/examples/registry_check.rs)在衝突後關閉副窗，等剩下主窗再開另一窗，確認重用識別碼，Ctrl + Z 無法帶回先前輸入。X11 連續六輪通過。Weston 除了檢查三次建立與關閉，也要求同時最多兩扇原生視窗。連同另外四個測試，合計 47 扇都配置、繪製並關閉。重複開啟整個應用及開關副窗的配置量並不相同。未觀察到先前每窗持續累積的現象，上述 Memcheck 的非零退出結果仍需保留。

## DT-10 資料空間與升級

以 `32ad703` 的第二版 Rust 桌面格式建立一次性工作區，從共用登錄資料寫入兩份決定及三個待確認意圖。升級到含本機身分的第九版後，核對舊的接受及拒絕，查無回條者原樣重送。重開產品達修訂 3，再送不推進。升級前關閉程序保存整個資料夾，離線副本獨立復原。刻意在一次建表步驟失敗，原始資料庫逐位元組不變，排除測試造成的衝突後可重試。另以單一 SQLite 連線的 `max_page_count` 觸發 `SQLITE_FULL`，交易先寫入的資料也一併回滾。沒有耗盡主機資料卷。

另用 [upgrade.rs](../../src/Tests/Board/WorkflowBoard.Desktop.Tests.Rust/tests/upgrade.rs) 測試升級中的程序中斷。讀取者持有第二版快照，使子程序尚無法提交。在 SQLite 回復日誌已寫入、連續五次取得寫入權均失敗後，直接終止子程序。核對舊資料位元組、鎖定檔和版本後重開，依原回條處理三個待確認操作。最後沒有殘留日誌，`PRAGMA integrity_check` 為 `ok`。Linux Release 同案連續執行 20 次通過。這個情境測試交易提交前的程序死亡，沒有模擬硬體斷電。

在 Linux 執行 [storage.mjs](../../src/Tests/Board/WorkflowBoard.WebApi.Tests.Rust/storage.mjs)。最初 Rust 雖拒絕用 .NET 檔案啟動，SQLite 在讀取識別前已自動復原測試寫入器的未提交交易，令主檔雜湊改變、日誌消失。提前唯讀檢視後，關閉的 .NET 庫、含待復原日誌的 .NET 庫及更新版本都原樣保留。兩個應用程式分別能復原自己的合成庫，讀回產品與原回條。請勿在程序執行時抽換資料或日誌。此處沒有遷移或檢查使用者的資料檔。

長時間運作時，僅在主機啟動檢查一次仍有缺口。測試在 API 閒置時將一次性 Rust 測試檔替換為含日誌的 .NET 測試副本。修正前雖回 503，主檔 SHA-256 改變，日誌被移除。每個新連線先唯讀核對主檔識別與版本，再在實際交易內重查。修正後查詢與寫入都回 503，所有檔案雜湊一致，只有 .NET 後續開啟該副本才完成復原。此處驗證的是兩次請求**之間**已替換的檔案，未提供熱切換保證。SQLite 連線仍須使用受信任、權限適當的本機路徑。

同支測試另開兩個 Rust API 程序，指向同一個暫存 Rust Web 庫。第三個寫入者持有 `BEGIN IMMEDIATE` 時，命令逾時回 503，另一程序仍可讀取產品且查無該操作。釋鎖後原操作可重送。32 輪改名每輪一成一敗，兩個程序交換核對回條、重送、變更同識別之內容與目前產品，只有成功改名推進修訂。桌面仍排他開啟，未共用此 Web 庫。

### 已開啟的檔案與桌面鎖

[工作區測試](../../src/Tests/Board/WorkflowBoard.Desktop.Tests.Rust/tests/lifetime.rs)在兩次操作間換掉主檔、替換排他鎖，或建立另一個指向主檔或鎖的硬連結。修正前舊視窗在前三個回歸測試都寫入成功。修正後透過共用 SQLite 連線核對檔案身分，等待寫入權後再核對一次。Unix 看裝置、inode 與連結數，僅查 metadata，避免另外開關主檔描述符影響 SQLite 程序鎖。Windows 透過 winapi-util 讀磁碟區序號、檔案編號及連結數，拒絕 reparse point。桌面另將鎖定的檔案控制代碼與當前路徑比對，最後一個資料存取者離開才釋放。

Linux 8 項工作區測試通過。Windows GNU 交叉編譯後在 Wine 10 執行其中 7 項，Unix 專屬的符號連結及檔案模式檢查單獨留在 Unix。這裡測的是本機檔案系統，不能保證共用磁碟、外部同步工具、主動改寫檔案中的位元組，或操作期間的熱切換。

### 原地覆寫與版本遷移

僅靠檔案編號無法偵測原地覆寫。在 `5b28e74` 從第一個空 Web 庫建立產品，另一個空 Web 庫建立完全相同的產品及回條。在兩次請求之間用第二份內容寫回第一個路徑，原程序的查詢與改名均回 200，表示舊程序仍可改動新資料。現以版本遷移在 Web 第 8 版、桌面第 10 版各建立單筆 `board_instance`，由 SQLite 產生 16 bytes，供辨認資料空間使用，不作認證憑據，也不參與領域修訂。每次新連線的主檔預檢及實際交易均比對該值。已有此版本而遺失資料列時會停止開啟。升級前請關閉所有程序並保留完整備份，舊版程式會拒絕升級後的資料庫。

修正後 HTTP 兩次均回 503，全目錄雜湊不變，停掉舊程序再啟動才讀到替換後的結果。桌面在同樣情況不能列出別人的待確認內容或寫入新意圖。[升級測試](../../src/Tests/Board/WorkflowBoard.Desktop.Tests.Rust/tests/upgrade.rs)重現第 2 版升至現行版本，另外讓第 10 版建表失敗，核對原檔位元組、排除原因再恢復。資料庫識別不會偵測同一份備份回寫至同一檔案的所有情況，不支援在程序運作期間還原或切換資料。

### 事件與回條不可分離

從 `8e1755e` 建立的測試庫分別替換還原回條的產品 ID、一般工作回條的工作 ID，以及事件命令的標題。原先查詢會交出錯誤結果。現在[還原回條](../../src/WorkRecords/Infrastructure/WorkRecords.Sqlite.Rust/src/portable.rs)重建完整預期欄位，含目標產品、namespace、操作、原指派、套件摘要和截止序號。[工作紀錄](../../src/WorkRecords/DomainCore/WorkRecords.Rust/src/application.rs)由原始事件核對命令摘要、操作者、識別與修訂，區分人工和可攜回條。SQLite 在同一交易讀取兩筆，只剩一筆、資訊不符或額外欄位均當作資料不完整，不能直接當成新命令或清除待確認意圖。這些檢查辨認局部損壞，不能抵抗有權同步改寫整份資料庫的人。

Web 第 9 版、桌面第 11 版對 `record_events` 的範圍與頂層操作識別建立唯一索引，不必逐份讀取附加原文來辨認新操作。[升級測試](../../src/Tests/WorkRecords/WorkRecords.Tests.Rust/tests/human.rs)在 Web 8 的測試資料重複加入同一事件，升級失敗後原檔位元組相同。排除測試重複項後查詢使用新索引，即使兩個合法識別在內嵌 NUL 後才不同，也能分別取回。另以升級前的 Release 範例生成桌面第 10 版，匯出一份兩個事件的可攜紀錄，換新版開啟後升至 11，逐欄比對整份 payload 及摘要相同。兩次啟動均用同一個暫存工作區。

### 確認時的交易邊界

[桌面測試](../../src/Tests/Board/WorkflowBoard.Desktop.Tests.Rust/tests/support/confirmation.rs)在移除意圖的同一交易觸發測試故障，刪除該操作的回條。原先分開交易讀回和清理時，外部觀察、交付、協作、來源副本、工作紀錄及套件還原都錯誤回報確認成功。現在[組裝層](../../src/Board/Composition/WorkflowBoard.Composition.Rust/src/desktop/decision.rs)在同一寫入交易試刪、核對操作與原始決定，再提交。資料不完整時整筆回滾。只讀查詢維持獨立讀取交易，套件摘要在鎖外計算。接受、拒絕與重啟沿用同一流程。一般模式與受託模式仍各自核實權限、工作範圍與原始請求。

此修改保留三次持久提交，依序保存意圖、業務結果及回條、使用者確認。Release 的 receipts、sources、transfer 共 22 項通過，含回條移除、更新修訂、刪除事件、忽略清理與第二視窗重複確認。測試只對一次性 Rust SQLite 注入故障，沒有模擬實體磁碟毀損。

### 協作回條與工作流事件核對

重啟後若只剩回條，原先會看見缺少事件的「接受」。若只剩事件，另一個工作流可能重用同一產品下的操作識別。[回條查詢](../../src/WorkflowCollaboration/Infrastructure/WorkflowCollaboration.Sqlite.Rust/src/lib.rs)改用同一個查詢取得兩側。[領域核對](../../src/WorkflowCollaboration/DomainCore/WorkflowCollaboration.Rust/src/decision.rs)檢查契約、產品、工作流、操作、前後修訂、操作者、時間與效果，拒絕不一致的資料。已拒絕命令不可有事件。產品命令使用登錄修訂，亦不建立工作流事件。此處不以目前的工作流狀態重算過去決定。

Web 第 10 版與桌面第 12 版對協作事件建立產品與操作識別的唯一索引。[升級及損壞測試](../../src/Tests/WorkflowCollaboration/WorkflowCollaboration.Tests.Rust/tests/transactions.rs)涵蓋跨產品重用、同產品重複回滾與部分遺失。另以舊版 Release 建立第 11 版桌面工作區，內含三筆協作與兩筆工作紀錄事件。升級副本後逐列比對 30 張表、可攜 payload 與 SHA-256 相同，查詢計畫以兩欄查找 `collaboration_event_by_operation`。舊程式開啟第 12 版回報不支援，目錄內檔案摘要不變。另在 Linux Xvfb 開啟有交接的舊版副本，第二人承接後工作修訂為 8，仍可見第一人的進度、證據與交接。

### 來源副本確認與歷史回條

[SQLite 驗證](../../src/Tests/ExternalSources/ExternalSources.Tests.Rust/tests/replicas.rs)用一次性資料庫分別忽略版本、分塊、回條的寫入，或在同一交易新增後立刻刪除回條。原先可能遺失發布的待確認內容，或讓已生效的版本缺少回條。現在[副本儲存](../../src/ExternalSources/Infrastructure/ExternalSources.Sqlite.Rust/src/source_archive/mod.rs)核對影響列數與原始決定，在交易內讀回後提交。登錄與分塊不改修訂，啟用才加一。[歷史核對](../../src/ExternalSources/DomainCore/ExternalSources.Rust/src/source_archive/receipt.rs)依契約檢查產品、操作、接受或拒絕及修訂組合。已接受的版本必須存在，啟用修訂須與該版吻合。拒絕不要求已有版本。持有命令的重送及確認端另核對來源、工作流、指定版本與輸入摘要。

[桌面測試](../../src/Tests/Board/WorkflowBoard.Desktop.Tests.Rust/tests/sources.rs)重現分塊被忽略，第一次未生效。移除原始測試目錄再重開，以保存的意圖取回相同位元組。替換已接受回條的版本及已拒絕回條的來源均無法確認，修復測試資料後以原決定完成。檢查範圍限於局部不一致及交易失敗，未針對外部整庫改寫提供驗真保證。檔案讀取仍另核對分塊及檔案摘要。

## DT-11 排程預覽與改排

原本「年末整理」輸入 2026-12-28，畫面找不到跨年度結束日。現在由[行事曆](../../src/ProductPlanning/DomainCore/ProductPlanning.Rust/src/product_backlog/calendar.rs)以候選副本執行正式排期規則，只帶入現有期間和預設週期。提交時依工作區的實際行事曆修訂重新判定。重疊衝突在桌面指出對方的名稱及期間，HTTP 仍是 409 和原始訊息。用 [SQLite 測試](../../src/Tests/ProductPlanning/ProductPlanning.Tests.Rust/tests/planning.rs)確認預覽不留回條，多期只增加一次行事曆修訂，預覽後遇到競爭會保存拒絕且重送維持同一份結果。

[原生排期表單](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/src/planning/dates.rs)可接續上一期，選開始日會更新星期，改星期會對齊同日或之後第一個符合日。後續名稱可自動接號或個別輸入。調整既有期間時預設只改該期，勾選連動才顯示各期原日期、新日期與產品預設的變化。遇到另一視窗更新，需核對最新修訂並重新選擇連動。表單內可捲動，儲存與取消保留在捲動區外。另以正式字型和間距檢查 1120 × 750、760 × 510、506 × 340 與 380 × 255 四種邏輯尺寸的按鈕範圍。

`usage_check calendar` 以空產品建立 Epic、Feature、Story 和根層 Bug。選 2027-01-10，改為週三和一週，再確認「年度 08」與「年度 09」兩期分別為 01-13 至 01-19、01-20 至 01-26。只把 Bug 加進第二期，另排重疊日期會看到「年度 09」且不能送出。關閉視窗再查得待辦修訂 3、行事曆修訂 1，預設仍是兩週與週一。驗收未變更 Web 或 .NET 預期。

### 已取得回條但尚未讀回

[導覽測試](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/tests/navigation.rs)以暫存庫的觸發器另外留存有效排程，讓成功回條後的第一次查詢無法解碼，再讓第二次查詢只讀到初始修訂。原先畫面僅能重讀待辦，遺失「排程已儲存」的狀態。現在視窗保留操作及回條，顯示已接受的行事曆修訂和重新讀取按鈕，兩次均不重送也不清除意圖。回復原排程後再讀取，確認只存在同一筆操作、同一份回條，重開維持修訂 1，已無待確認。該測試使用 `rusqlite` 開發相依，產品視窗仍只透過組裝與工作區讀寫資料。

## DT-11 核對交付後未關閉的需求

[共用案例](../../src/Tests/Conformance/Delivery/closure-reminders.json)從空庫建立 4 張需求，9 次待辦操作與 31 次交付操作各原樣重送一次。依[交付規格](../specs/portfolio/backlog/lifecycle-and-delivery.spec.md#完整交付後提醒未關閉的需求)核對 25 個檢查點及重開後的完整狀態。Web 入口對兩個實際後端執行同一個 React 產品使用的純函式。Rust 入口用讀取權限取得一致的待辦與交付快照，交由 [Delivery 投影](../../src/Delivery/DomainCore/Delivery.Rust/src/projection.rs)判定。最新讀回必須涵蓋該環境所有部署嘗試，包括收件人篩選所隱藏的失敗。只採用明確連回已簽收交付的成功安裝，依需求與環境識別去重。檢查含補登、延期、部分成果、獨立部署、重試、回復與自訂流程關單及重開，不會寫入需求或改變修訂。

Linux Release [HTTP 測試](../../src/Tests/Conformance/Delivery/run.mjs)對 .NET 與 Rust 均通過，另有 [Rust 測試](../../src/Tests/Delivery/Delivery.Tests.Rust/tests/reminders.rs)及既有 Web 4 項通過。最初的測試資料跳過 Feature 驗收步驟，.NET 依預期拒絕 409，修正輸入後用自訂「驗收中」與「已簽核」驗證分類。工作樹外將「正式站有成功紀錄，但仍讀到舊版」的預期環境從 qa 換成 prod，兩個 HTTP 程序測試均失敗退出 1，Rust 測試退出 101。原始資料未套用這項改動。[重跑方法](../../src/README.md#完整交付後的未關單提醒)。

[桌面控制項驗收](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/tests/support/usage.rs)先取得 QA 的 clinic:2.3.4 讀回，再記正式站的成功嘗試和 clinic:2.3.3 讀回。正式站不再等讀回，仍不能列為已部署。分別從本環境及跨環境的交付提醒回到原卡，關閉後待辦修訂 1、交付修訂 10，無待確認操作。另一案例以兩個同名環境和兩張 Feature 操作，確認延期原因和原交付範圍一致，導覽後逐一核對卡片識別與資料庫快照。

第一輪沒有提醒，新增後測試曾誤點同名的收合鈕和另一張卡的「排除」。現在核對按鈕全名，範圍選項另帶需求名稱、來源版本及識別。Linux Release 兩案連跑十輪均通過，Xvfb 三輪與 Weston 一輪也完成 `usage_check delivery`。

### 從狀態看板核對交付

打開「交付與部署狀態」後，工作執行緒取得[交付與待辦修訂](../../src/Board/Composition/WorkflowBoard.Composition.Rust/src/deliveries.rs)，只保留開啟中的需求識別與交付資料。與當前看板修訂不符就提示重讀，保留各視窗自己的環境及對象選擇。按 F5 會一併重讀。收件人只限制交付欄，已部署欄依環境，未關單提示必須同時滿足兩項。跨環境提醒優先出現在交付追蹤的歷程之前，重開也要標出實際採用的環境。讀回與部署嘗試依發生時間排序，較早的證據可展開。

[導覽測試](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/tests/navigation.rs)涵蓋其他視窗更新、同名環境、延期另一張卡、切換收件人及返回 Feature。另手動推進 Epic 至 Active、Done、Active，查核提醒的出現、消失與恢復，重開後比對完整交付紀錄。共用的 25 個檢查點會將看板使用的簡化查詢與完整快照逐筆核對。

### DT-11 沿用交付範圍

可將狀態卡拖到交付欄或使用鍵盤開啟相同表單，先核對再送出。從交付草案登錄部署時若尚無環境，新增環境後續填原草案。勾選與排除各自保留涵蓋程度、版本和延期原因，既有交付或重試沿用原範圍。是否可改交付版本由 Delivery 判斷，已部署的版本不能在簽收時變更。新登錄部署預設略過不能部署的項目。

檢查 Linux Xvfb 的拖曳與預填版本。無視窗測試新增先部署再簽收、建立環境後續填和保留排除原因。第一次測試在切換排除後找不到延期原因，修正後六個交付操作案例均通過。Release 桌面 72 項、交付 5 項、X11 `usage_check` 兩輪均通過。原有 React 四項與 .NET、Rust 兩個後端各 25 項判定及重啟檢查一致。

### DT-11 不同儲存庫的同號議題

`usage_check observation` 手動記錄兩個儲存庫同名同號的議題，一筆開啟、一筆關閉。以 `#12` 搜尋並分別勾選，核對兩個 v1 後才建立工作流。將部分觀察的可見筆數依序由 2 改成 1、0，仍顯示總數未確認。重啟後兩筆固定選取及其版本、議題狀態、首次歷史一致，本機需求仍開啟，修訂 1。顯示編號供搜尋與辨認，命令仍以儲存庫、議題識別碼及來源版本指定。

首次執行找不到議題編號控制項的無障礙標籤。補上關聯、顯示編號並在核對及衝突時保留識別資訊後，Linux Release 桌面 73 項通過。五個原生情境各驗 X11 三次及 Wayland 一次。

### DT-10 限額檔案系統

Debian 13 x64、bubblewrap 0.12.0。從 [quota-linux.mjs](../../src/Tests/Board/WorkflowBoard.Desktop.Tests.Rust/quota-linux.mjs) 建立獨立網路命名空間及 8 MiB tmpfs，先驗證檔案系統類型、容量和空目錄。保留 32 KiB 讓 SQLite 可以寫入回復日誌，測試首次建庫、從桌面格式 2 升級至 12 時的 `SQLITE_FULL`。桌面升級失敗後主檔位元組與標記不變，API 建庫失敗時不宣告監聽，騰出空間後皆能原路徑啟動。

再用有上限的單一檔案占滿該 tmpfs，另寫一個位元組，核實作業系統回報 `ENOSPC`。桌面確認原接受、原拒絕都不能移除意圖。第三個尚無回條的操作不能改名，三筆意圖全數保留。釋出空間後復原至修訂 3，逐筆重送只得到原結果。Web 以另一個資料庫跑，改名回 503 `storage_unavailable`，無新回條且舊產品與回條可讀。重啟後再送、再重啟查回和重送，修訂為 2。兩個主檔在空間耗盡的操作前後逐位元組相等。

第一次檢查桌面提示只得到「無法存取 SQLite 資料庫」。修正後會提示空間不足及先查回條。驗證時發現另一個衝突代碼經過翻譯會破壞共用案例，已保留工作區對外的 `operation_payload_conflict`。重現方式見[隔離驗收](../../src/README.md#linux-獨立性驗收)。此處量到檔案系統配額，不涉及主機其他資料卷或真實硬體斷電。

已有且可識別的舊庫，在取得寫入權並核對版本後，升級會先確認可用空間至少能記下一張舊的標頭頁（頁面大小加 512 位元組的日誌標頭下限、4 位元組頁號與 4 位元組校驗碼）。[Unix 查詢 statvfs，Windows 查詢 GetDiskFreeSpaceExW](../../src/BuildingBlocks/SqliteSupport.Rust/src/space.rs)，統計呼叫者可用空間。相同格式的開啟和一般查詢不受此門檻阻擋。這只是必要下限，無法預留空間或保證遷移可以完成。

追加的零空間升級測試修正前進入 SQLite 才回 `DiskFull`，現在於執行遷移前回報空間不足，檔案清單與主檔不變。仍另用 32 KiB 觸發 SQLite 交易中的空間不足。Linux 本機通過，Windows GNU 與 macOS ARM64 的 SQLite 支援及桌面測試套件已交叉執行 Clippy，待實機驗收。

## DT-06 重新開啟後的回條核對

[兩個反例](../../src/Tests/Board/WorkflowBoard.Desktop.Tests.Rust/tests/receipts.rs)在程序關閉後把改名回條的「早診」換成「晚診」，把待辦回條修訂 1 改成 20，保持產品及操作識別不變。修正前可讀到這兩個結果。現在[同一個 SQLite 查詢](../../src/ProductPlanning/Infrastructure/ProductPlanning.Sqlite.Rust/src/decision.rs)先核對鍵值、原操作與回條，之後才決定是否為不同內容的重送。若原決定本身不可信，保留待確認意圖，禁止當成操作衝突而清除。

產品登錄檢查接受時的名稱、目標、前後修訂，及拒絕時的操作種類與當時修訂。待辦與行事曆分別檢查當時的預期修訂、結果、狀態及錯誤。沒有以最新名稱、最新修訂或目前仍存在的 Sprint 重新決定。此檢查能辨認矛盾的欄位，不能驗證被一併改寫成自洽結果的整份檔案。

Linux Release 規劃與桌面工作區測試合計 53 項通過。[HTTP 測試庫](../../src/Tests/Board/WorkflowBoard.WebApi.Tests.Rust/storage.mjs)另改動已保存的接受旗標及修訂，查詢與重送都回 503，狀態和主檔不變，放回原回條後可正常重送。PR-01～03、ReadOnly、32 輪跨程序競爭及 DT-10 的舊版資料回復也通過。

外部觀察與交付的共同回條另核對 [Operation 與 Receipt](../../src/BuildingBlocks/BoardOperations.Rust/src/lib.rs) 的目標、原修訂、接受、拒絕及上限邊界。讀回時略過大型 `change` 欄位的物件建立，重送仍須比對完整序列化內容。修正前兩個工作區反例均曝露錯誤修訂，HTTP 收到 200 及修訂 20。修正後 SQLite 及工作區等 78 項、Web 儲存九組、3,047 筆配對回應和交付兩端各 25 個檢查點均通過。

## DT-11 從卡片繼續規劃

[需求的直屬關係](../../src/ProductPlanning/DomainCore/ProductPlanning.Rust/src/product_backlog/relations.rs)透過卡片識別尋找上層和直屬子項，依該項所處的關閉分類統計。關聯的 Bug 保持為根項，已完成的 Task 也不代替 Story 完成。[卡片詳情](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/src/planning/relations.rs)顯示直屬數、已關閉數、階段與 Sprint。可由按鈕往返上層、子項與關聯 Bug，移焦至目標列。僅閱讀，與寫入回條無關。

先在 [usage_check](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/examples/usage_check.rs) 的排程情境要求點擊關聯 Story，原版只顯示文字。改成按鈕後也保留原本的名稱。Linux Release 規劃核心和桌面共 80 項通過，X11 五個情境各兩輪。

[同類型同名卡](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/src/planning/names.rs)採用與 [Web](../../src/Frontend/Web/src/backlog/itemLabels.js) 一致的提示。背景讀取完成時，依第一筆階段歷程的本地建立時間分組，同秒者再依建立修訂排列。僅替重名者保留顯示字串。待辦、階段、排程、關聯與選擇清單用顯示名，輸入欄與寫入仍是原標題。[三張同名卡測試](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/tests/support/tree.rs)原先找不到「同秒第 1 筆」，改後檢查編輯、下移、切換檢視與關閉後重開，原歷程與順序皆可追認。

[拖曳反例](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/tests/support/tree.rs)把 Task 放到 Feature 前面，原先畫面拒絕但 SQLite 有 12 筆操作而非 11 筆。把中間隔有子項的 Story 放在下一個同層 Story 前面也白白推進到修訂 11。現在[規劃核心的排序預覽](../../src/ProductPlanning/DomainCore/ProductPlanning.Rust/src/product_backlog/domain.rs)與正式提交使用同一父項檢查，無效或原地放下不送出，篩選後向右鍵不跳到旁邊的 Story。另驗全部收合、展開及由父項直接新增並定位子項。[直接提出命令](../../src/Tests/ProductPlanning/ProductPlanning.Tests.Rust/tests/planning.rs)仍按契約決定，包含跨父項、找不到目標、自己、往前、往後與末尾八筆，重開後核對決定及原始順序。

待辦空白時可直接新增 Epic、Bug 或連同上層建立 User Story。[狀態看板](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/src/planning/creation.rs)依目前流程的起始階段顯示新增入口。缺 Epic 或 User Story 時先提供建立該父項的選擇。僅有一張適用卡時預選，多張時需先指明父項才可儲存。Linux 由空產品經看板依序建立四種卡並關閉重開，另驗兩張 Epic 選第二張，工作修訂與父項皆相符。桌面仍會請使用者在拖曳後確認轉換，與 Web 一般階段放下即送出的操作步數不同。

### 從需求查看工作

[反查](../../src/WorkflowCollaboration/DomainCore/WorkflowCollaboration.Rust/src/support.rs)由協作讀取目前關聯，依原生卡識別索引。工作標題不當作識別，歷次選取和原始引用不增加計數。查詢限單一產品且需要讀取權，在一次 SQLite 讀取內略過任務、完整證據與舊選取的反序列化，沒有第二份要維護的持久化關聯。

[整合案例](../../src/Tests/WorkflowCollaboration/WorkflowCollaboration.Tests.Rust/tests/selection.rs)使用第二批共用資料，驗兩個同名工作、一個無關聯工作與另一產品。卡片修改不改已存選取，解除後只有另一筆，重新補連才出現來源 2 和工作修訂 3。另驗資料列與內部產品或工作識別矛盾、重複選取時不可顯示部分清單。

[桌面卡片詳情](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/src/product/workflow/support.rs)於選取後才發起查詢。同一份待辦檢視內沿用該產品的讀取結果，重讀或切換產品時丟棄舊通道。同名工作可分別選取。從清單點進工作流會讀取當下的摘要、詳細狀態和已保存版本。若另一個視窗在點擊前已解除，會說明變化，仍可回到原需求。工作流摘要也能到目前卡片，已固定的舊標題和版本仍然可查。[走查](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/tests/support/work.rs)核對兩份同名工作與重讀後的關聯數。

從卡片建立工作流時，自動勾選畫面原本的識別及版本。表單讀取前版本已更新，會顯示先前選取並要求重新核對同一需求。之後才改變，提交時仍由原命令核對。在卡片入口不能清除原選取後誤建無關聯工作。建立結果只顯示工作名稱和關聯數，展開技術資訊可查產品、工作及操作識別。一般工作流入口仍可自行指定工作識別或先建無關聯工作。

先驗證[從卡片出發的案例](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/tests/support/work.rs)原先沒有按鈕。修正後 Linux Release 桌面 84 項與 Clippy 通過。新增 [usage_check links](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/tests/support/usage.rs) 驗返回原卡、重開後僅有一筆工作及原選取，X11 六個情境各兩輪。Wayland 另核對 45 扇頂層視窗，包含六個情境和 32 次開關次窗。

[中斷測試](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/tests/support/work.rs)在第一次寫入工作流前讓 SQLite 中止交易，原意圖仍在，回條不存在。原先重送成功後，同時顯示「已確認」和「確認建立工作流」。如今同一視窗只在提交出錯時留下所送意圖序列化內容的 SHA-256，背景處理原回條或重送時用來辨認待結束的表單。這只是介面關聯，資料庫仍要比對完整意圖和原決定。測試另安排同產品、同名稱但不同操作先被核對，不能結束當前表單。Linux Release 桌面及工作區 126 項與含、無 GUI 的 Clippy 通過。

### 外部需求與歷史選取

[工作流與觀察](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/src/product/workflow/issues.rs)在同一讀取結果內按倉庫與議題識別索引。Project 狀態存在時依狀態分組，無狀態者按 Issue 的開關分組。可從現行議題直接開啟或建立工作流。目前觀察沒有該項目時，另列歷史版本和來源時間，不提供從過去版本新增選取的按鈕。展開外部清單可搜尋，清單的涵蓋程度和筆數只計當前觀察。

先重現缺少 Project 分組。Linux Release 桌面 87 項與 Clippy 通過，同號跨倉庫與原生卡各自建立工作。[版本測試](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/tests/support/work.rs)確認來源已更新至 v2，原關聯與解除仍為 v1。重新開啟後當前觀察零項、歷史兩筆。X11 六個情境各兩輪，Wayland 45 扇視窗。

跨產品統計之前，另將一筆工作流的內嵌產品識別換為另一產品。原本只有卡片反查回報儲存矛盾。現於[完整工作讀取](../../src/WorkflowCollaboration/Infrastructure/WorkflowCollaboration.Sqlite.Rust/src/lib.rs)、[搜尋](../../src/WorkflowCollaboration/Infrastructure/WorkflowCollaboration.Sqlite.Rust/src/query.rs)與輕量活動摘要，同步核對 store、namespace、產品、種類及工作識別。上述五個欄位各自矛盾時，總覽、規劃、指定工作、搜尋與再提交都拒絕，沒有產生另一張回條。另一產品讀取正常。這項檢查只比對已知識別欄位，無法偵測整份庫被一致改寫。

[雙來源原生驗收](../../src/Tests/Board/WorkflowBoard.Desktop.Tests.Rust/examples/selection_window.rs)在加入分組後曾退回只能看到「最新公告」。X11 與 Wayland 都在 `Compare` 階段停止。雖然打開詳情仍有 v3，使用者無法在已固定 v2 的同一頁核對。同一問題也會讓[無視窗導覽測試](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/tests/support/work.rs)找不到「門診輪班 · v1」。

清單現直接列出標題及來源版本，沒有目前觀察時註明「工作流保存」，也可搜尋版本。按鈕保留儲存庫、議題編號和標題的可及名稱。以未修改的 SI 原始資料及 `selection_window` 在 Linux Release 重跑，X11 六次通過，Weston 14 的五項程式共 47 扇視窗通過，含 DT-07 的兩個先後程序。

### 跨產品工作總覽

[桌面總覽](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/src/views/overview.rs)由產品清單開啟，和 HTTP 首頁查詢共用 ProductOverview。先取得目前目錄，每批委派背景工作讀取至多 12 個產品。每個產品各有獨立的 SQLite 讀取交易，整頁的時間點可能不同，可按 F5 更新。切換產品、刷新或關窗後就不再排下一批，原通道的晚到結果也不會套到新畫面。這段查詢不會拖慢開啟單一產品的路徑。

[總覽測試](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/tests/support/work.rs)先確認缺少入口，再核對同名產品的需求及工作流連結、無關聯但有受阻任務與決策的工作、草稿只計入總數、單一產品的內容讀取失敗與修復。另一個案例在讀取 15 個產品前延遲回應，確認切換後停在指定產品。重新載入後能讀完兩批，窄窗返回與 Esc 都回到同一產品。測試不修改其他產品的工作流或回條。

### 工作流生命週期與選取

[工作流清單](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/src/product/workflow/directory.rs)按執行中、草稿、暫停、已完成及已取消分組。每組一頁六筆，以識別碼區別同名工作。清單位置只屬於這次讀取，搜尋或重讀後重建。若換頁或篩選讓原選取離開畫面，連同原本的指令一起隱藏。選取其他工作後先重讀對應修訂，才能顯示執行操作。

`cargo test --release -p board-desktop --test navigation work::workflow_lifecycle` 先觀察缺少執行中分組。[同名工作流](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/tests/support/usage.rs)經由總覽進入五月，暫停後僅搜尋四月、取消，再清除篩選並恢復五月。重開後分別為已取消修訂 2 及執行中修訂 5。另有窄窗 17 筆草稿在第三頁重讀和換頁。Linux Release 桌面 91 項通過。原生 `usage_check` 現有七個情境，X11 各兩輪，[Wayland](../../src/Tests/Board/WorkflowBoard.Desktop.Tests.Rust/wayland-linux.mjs) 共 46 扇頂層視窗（含 32 次開關次窗）。

### 產品清單與並行讀取

本機產品清單需取得完整目錄。原先向同一份庫逐頁請求，一旦超過 100 筆便須取得寫入鎖保存下一個游標。[205 筆測試](../../src/Tests/Board/WorkflowBoard.Desktop.Tests.Rust/tests/directory.rs)原本回傳 `Registry(Busy)`。如今在一次 deferred 讀取裡取得所有已提交的名稱與修訂，不讀取其他連線尚未提交的更新，也不建立游標。重開後與三次公開分頁的排序相同。

HTTP 和 MCP 清單仍以頁長及上一頁的末筆 ID 對應隨機游標。首次建立該對應需要可寫入的空間，已保存者在讀取交易內取回。[四路並行](../../src/Tests/ProductPlanning/ProductPlanning.Tests.Rust/tests/registry.rs)先取得同一游標，再重開並由另一個連線取得寫入鎖。修正前重讀第一頁回傳 `Busy`，現在兩個已建立的游標都能重用，未知游標及不符的頁長仍遭拒絕。上述測試未要求不同頁面的名稱凍結在同一時間點。

### 大量產品、排程與選取

[產品清單](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/src/views/products.rs)顯示可視範圍及上下各一屏，保留鍵盤移動時下一筆的節點。可用 Home、End 和 Page Up、Page Down 導覽。另以 125 個產品在 760 × 510 點驗證連續向下 27 次、首尾、搜尋換行與 160 字長名稱，最後回到搜尋欄。

排程及工作流選取共用分頁控制項，每頁各 10 項。選取使用原生識別、倉庫及議題識別、版本標記。每份讀取內的頁面位置只用於顯示，確認前仍列出所有勾選，達 30 項先取消才可另選。解除時列出的仍是工作流上保存的版本。[分頁與搜尋](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/tests/support/choices.rs)先重現缺少換頁動作。後續驗證跨四頁選取後重開，取消表單沒有業務操作，從排程搜尋並查看另一張卡不改待辦或行事曆修訂。Linux Release 桌面 95 項與 Clippy 通過。另有[排版量測](rust-performance.md#大量產品與表單的排版診斷)。

## DT-10 Linux 安裝升級與移除

從 `src` 執行。只使用自己從相同平台建置、可信的兩份 ZIP。兩個輸出目錄都要是新位置。若沒有本分支的歷史提交，可指定使用舊版資料結構且有本機意圖表及相同登錄格式的已審查版本。

```bash
set -eo pipefail
old=4378d8918b6b2b2eb9faf09013317cb9405682f8
scratch=$(mktemp -d)
git -C .. archive "$old" src LICENSE | tar -x -C "$scratch"
(cd "$scratch/src" && node Tooling/Desktop/rust-package.mjs --output "$scratch/earlier")
node Tooling/Desktop/rust-package.mjs --output "$scratch/newer"
node Tests/Board/WorkflowBoard.Desktop.Tests.Rust/package-linux.mjs "$scratch"/newer/*.zip --upgrade-from "$scratch"/earlier/*.zip --offline
```

[隔離啟動器](../../src/Tests/Board/WorkflowBoard.Desktop.Tests.Rust/package-linux.mjs)仍執行原本的兩個同名產品和排他驗收。[更新案例](../../src/Tests/Board/WorkflowBoard.Desktop.Tests.Rust/package-upgrade.mjs)另開暫存 HOME，用舊版 UI 建立產品。在測試庫攔下清除意圖的交易，待出現核對畫面後終止舊程序，移除測試觸發器才離線複製整個資料目錄。先移除舊程式檔案，解壓新版到原處並由預設位置重開。比對各資料表的列、帳號綁定、檔案權限、原意圖和回條。按 Tab、Enter 核對時只清除該筆意圖。換回舊安裝檔會以退出碼 1 拒絕開啟，資料檔和鎖檔的 SHA-256 均不改變。把舊備份復原到另一個空白目錄，可在原版核對同一操作。最後重裝新版再移除程式，使用者資料和備份都留在程式目錄之外，測試結束才由啟動器清理。

Debian x86_64 以 `4378d89`（桌面 11）與 `bc351b5`（桌面 12）驗證 30 張表，普通 Xvfb、隔離網路和程序的 Xvfb 各通過一次。兩個 ZIP 分別 12,103,570 和 12,363,722 bytes。另一次以開發中留存的桌面 10 測試包重跑兩種環境也通過。這裡的移除指刪除解壓出的程式目錄。沒有安裝系統套件，未驗 Windows 安裝程式、macOS 簽章或系統自動更新。

### 工作區檔案權限

Linux 在 `umask 022` 下新建目錄原為 0700，但 SQLite 主檔可為 0644。先以[既有備份](../../src/Tests/Board/WorkflowBoard.Desktop.Tests.Rust/tests/lifetime.rs)重現，讀回主檔及鎖檔分別為 0644、0664。Unix 現在只在桌面排他啟動、驗證資料空間、結束遷移連線之後，核對裝置與檔案號碼並收窄這兩份檔案的權限。透過檔案描述元操作，禁止跟隨符號連結，不在 SQLite 交易中開關同一檔案，避免釋放程序的範圍鎖。Web 資料、無法識別的資料檔和離線備份不調整。

Linux Release 生命週期 9 項、升版 5 項通過。再以 `umask 022` 從桌面 11 經一般 Xvfb、從桌面 10 經隔離 Xvfb 升至桌面 12，原本的 0644 / 0600 均收窄為 0600 / 0600。另驗排他鎖、使用者識別、未確認操作、拒開 Web 檔不改權限和內容。這裡僅驗 Unix 模式位元。未驗 macOS 實機 ACL 和 Windows 權限繼承。
