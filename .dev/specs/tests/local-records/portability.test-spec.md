# Local Records 匯出與還原 正式測試規格

## 測試資料

這是另一個 workflow-record context，states planned/active/blocked/completed 等以本機 validation 為準；不要套 Boardtaskassignment 語意。.NET、Git、YARP loopback HTTP 與 SQLite，CLI/MCP 使用獨立子程序。測試每次產生個別 token、產品、資料庫與 namespace。角色 writer/read/export、reader/read、reviewer/approve 與 principal 分開；沒有線上登入、externalwriter 或真實資料 migration 授權。

每列使用獨立匯出套件與新的還原目標。目標由部署、產品和 namespace 識別，原有資料一律保留。FT-X05 使用不同的實體資料庫與新 binding。FT-X06、FT-X07 分別驗證首次發布的競爭與中斷。

## GWT 情境與具體斷言

### FT-X01

**Given**：namespace demo 含 WF/events/operations/blobs/rolemapping。

**When**：export。

**Then**：manifest counts 與 payload 對應、payload hash 正確；無 writer/reader token、binding credentials；external_effects_enabled=false。

### FT-X02

**Given**：FT-X01 package，各列篡 package hash/blob/relationship/revision/operationpayload hash/unsafe external flag；必要時重算 outer hash。

**When**：preflight。

**Then**：六列 Fault；不能只靠 outer hash 接受內部不一致；不寫 target。

### FT-X03

**Given**：篡 receipt accepted/ID/principal/hash/revisionbool、eventcommandnamespace/WF/operation/revision、missingroles/forgedapproval/divergentsnapshot/client 各列。

**When**：preflight/restore。

**Then**：Fault；target 不存在；history/command/receipt/principal/role 須對應；重算 hash 不能洗白錯誤歷史。

### FT-X04

**Given**：status 未知/非 string、revisionbool、required_documentsnull、stepstateinvented。

**When**：restore；命令 expected_revision=true 另列。

**Then**：拒絕 invalidlifecycle/types；不創 target；bool 不當 integer。

### FT-X05

**Given**：匯出 pack valid；target 不存在；新 bindings 新 token；原 HTTP／DB 可讀；restore 完成後，continuation 前關閉原 HTTP 並將原 DB 移出可用 path。

**When**：restore 至新 store → 關閉原來源 → 新 store 續寫（有意 cutover sequence）。

**Then**：workflows/events/operations/blobs 與原 pack 完全相等；oldtoken 401、新 token 可讀寫、newlogevent+1；existingtarget 拒絕、不覆寫；emptybindings 失敗且 target 不存在。

### FT-X06

**Given**：目標產品已登錄，同名 namespace 尚未發布。兩個獨立 HTTP session 同時對該目標發出有效還原。

**When**：兩個還原同時競爭第一筆提交。

**Then**：恰一個還原成功，另一個收到 409；可讀資料完整符合成功發布的套件。既有目標與其中的位元組不被覆寫或刪除。

### FT-X07

**Given**：還原進入 SQLite 寫入交易，測試在新增回條時讓交易停留，以另一連線確認 namespace 尚未發布。

**When**：終止持有交易的 API 程序，重開此實體資料庫，再向同一個目標送出原套件。

**Then**：其他連線在交易期間和程序終止之後都讀不到部分還原。重試成功，匯出內容與套件一致，能以新身分接續追加事件。
