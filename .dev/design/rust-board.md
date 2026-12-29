# Rust 版開發與驗收紀錄

[開發交接](../guides/rust-development.md) · [共用案例](../specs/tests/product-registry-conformance.test-spec.md) · [資料歸屬](../specs/domain-map.md)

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

每次新連線核對 application_id 和 user_version，兩入口使用不同識別。第一次建立或升版在同一筆 immediate 交易中執行，拒絕其他應用、較新版本及已有資料表的未知庫。預設回滾日誌，synchronous FULL，忙碌最多等三秒。產品 ID 和操作 ID 組成回條鍵。先比對原始結構化請求，再看目前狀態。保存未修剪名稱能辨認只差空白的請求，也代表資料檔含原始輸入，請限本人存取。狀態及拒絕或接受回條在同一交易提交。清單另存綁定頁長、末筆 ID 的不透明游標，不改業務修訂。

## 第一批實測

從 src 跑 `cargo test --workspace`，七項通過。planning-tests 的 pr_01_02_03 由空庫建立歷史，兩個執行緒競爭，重開時先查原操作，再逐一重送。隔離副本只將 recovered.revision 改成 4，查回時得到 3 而失敗，原檔重跑通過。鎖定、回條寫入錯誤、升級中斷、錯誤資料庫、Unicode 邊界各有額外檢查。這些結果不涵蓋磁碟斷電或作業系統安裝。

## 桌面選型與實測

選擇 eframe 0.33／egui（MIT 或 Apache-2.0），winit 建立平台視窗，glow 繪製文字、清單、按鈕與對話框。這些是自繪元件。Win32 和 AppKit 的原生控制項會直接沿用較多系統鍵盤、讀屏及文字服務，但要維護兩份表格、階層、拖曳及自動化。iced 也可共享 Rust 自繪 UI，這次選 egui 是因為能以同一表單函式同時測試 RawInput、原生多視窗和獨立狀態，且具備捲動、拖曳、AccessKit 及鍵盤焦點介面。啟動與記憶體需實測。若輸入法組字或可及性無法達標，重評平台繫結。Windows 使用微軟正黑體，macOS 嘗試 PingFang，Linux 使用 Noto CJK，缺字型需安裝。發佈前分別查核 MSVC runtime、簽章安裝包與 macOS .app 公證。

工作區以 OS 檔案鎖限制單程序，使用者私有目錄內的 SQLite 同時保存業務狀態與待確認意圖，三次提交依序為意圖、業務與回條、確認後清理。每窗獨立持有選取與表單，單一背景執行緒依序執行，單次回覆通道隨視窗釋放。視窗關閉仍會完成已排入的工作，沒有收到結果時可查回。請關閉全部視窗再備份整個資料夾。

Linux Debug 實際開窗，Ctrl+N、Ctrl+Enter 建立兩個 Clinic，次窗改為 Early，主窗以舊修訂送 Late，保留輸入及最新名稱，取消後重啟仍為 Early 修訂 2。另跑 window_check，兩個原生視窗讀到空工作區，單次 236 ms（程序內起算，非 Release 效能基準）。X11 工具只辨識視窗，讀屏和繁中輸入法未驗。未執行 Windows 或 macOS 實機。

## 同一產品內的桌面動線

以「請把週日排班和目前公告交給下一位同事，公告更新後再找出當時採用的版本」作為不提示按鈕名稱的走查題。工作區左側保留產品名稱和短識別，右側由需求規劃切換到工作流、交付、工作紀錄和來源。可另開一窗比對，頁籤內的草稿互相獨立。從交付返回需求時要能定位原卡。切換產品或關閉有未送草稿的視窗時可取消或捨棄。

工作流先列出本機需求與人工觀察，勾選後列明兩張卡的標題、來源與版本，再確認建立。部分觀察不推論為沒有工作。另窗改掉公告時，原窗應顯示衝突和取回最新資料的動作，保留工作名稱和目的，舊選取不能自動換成新版。歷史顯示原本固定的版本與解除時間。成功與拒絕分別用文字標明，視窗關閉前未核對的寫入可由待確認清單查回，查無回條時才提供原樣重試。

以 Tab 移動焦點，Enter 或空白鍵操作按鈕，文字仍在組字時避免送出。以明示的按鈕提供拖曳與快速鍵的替代途徑。需選檔案時由系統選擇器取得路徑。匯入預先展示來源、目標、範圍、截止序號及新綁定，取消不寫入。單一本機帳號不允許用改名代替第二位審閱者。

## DT-07 雙來源驗收

以 `cargo test -p desktop-tests --test selection` 從桌面 Workspace 載入原始 selection-recovery.json，包括同名產品、同識別人工紀錄、交付環境、外部觀察被替換、寫入前及通知前兩次重啟、拒絕與成功回條、同期最新 v3 和解除歷史。另在工作樹外複製這個測試與資料，僅將 expected.recovered.linked[1].source_version 改為 v3，歷史選取比對得到 v2 而失敗，原檔重跑通過。這項 Linux 測試不啟動圖形視窗。

## DT-09 單一 namespace 交換

Linux Debug 各以全新目錄跑 .NET API → Rust API、反向、.NET API → Rust Desktop Workspace、反向，四個方向通過。桌面僅使用測試專案的 desktop-transfer 範例逐次啟動，沒有本機 HTTP 或測試專用產品命令。兩個 API 用不同 bearer，桌面在資料空間初始化時產生綁定，不能自行核准。第一次執行桌面匯出方向時，測試端把不存在的來源 bearer 作為 undefined 傳入，觸發 Node 的預設目的憑證，events 回 200。改傳來源公開 principal 驗證 401，原本的 API 方向仍測失效來源 bearer。重跑四方向全過。

共用序號 9007199254740993、混合換行、二進位附件、原始回條與七個重新計算摘要的篡改反例。來源停止並移開後，目的端能繼續寫入。桌面套件上限 30,000,000 位元組，另測還原回條寫入失敗全數回滾、二者競爭空庫及重開復原。這些測試未覆蓋 D1、跨系統安裝、獨立第二位本機審閱者或整庫轉移。
