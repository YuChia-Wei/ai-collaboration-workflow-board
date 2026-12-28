# 協作客戶端與存取

工作協作的 HTTP、CLI 與 MCP 共用同一套產品範圍、命令接受與查詢語意。工具的可用清單依服務端實際支援與目前權限產生。精確 envelope、容量、DTO 及錯誤以[協作契約](../../../../src/BC-Contracts/Collaboration/README.md)為準。

## 身分、範圍與恢復

服務端由可信身分取得 owner、ActorRef 與能力。顯示名稱、session 標籤和 tool arguments 皆無法授予權限。每次讀寫、重送及讀回 receipt 時重新驗證權限。停用或失效的憑證須拒絕，查詢其他 owner 或其他產品不得洩漏受保護資料。任務寫入還須檢查有效 assignment 的 actor、generation 和 task 定義版次。

用戶端在送出前留存完整 WorkflowRef、原 operation ID、expected revision 與 payload。收到回條、頁面、文件或 task 時，先核對目標、快照、revision 與 hash。遇到網路中斷、回應格式錯誤、版本不符時保持結果未知；查原操作確認後，必要時重送原請求。revision conflict 後先重讀，再由使用者決定是否提出新操作。

## 客戶端操作

| 入口 | 可驗收行為 |
| --- | --- |
| HTTP | 驗證 UTF-8 JSON、期限、容量、指定欄位與瀏覽器 origin。拒絕重複鍵及 caller 自填可信身分。傳輸錯誤與已保存的業務拒絕分開呈現。 |
| CLI | 可讀 capabilities、專案、find、context、page、task、指定版本的文件、decision 與操作結果，也能送出獲授權的命令或來源副本。查詢與恢復操作不自動認領任務。程序退出碼能區分成功、輸入不合法、權限或確定性拒絕，以及結果未知。 |
| Windows 憑證設定 | 依使用者選定的 profile 讀取受保護憑證，僅將所需資料提供給子程序。命令輸出、錯誤、版本控制檔與追蹤記錄排除機密。輪替後可延續服務端綁定的 actor。 |
| MCP | 交握、探索與列舉工具後，使用與 HTTP 相同的 DTO 呼叫。名稱、參數與實際命令需一致。不能呼叫未授權工具；業務拒絕和 JSON-RPC 方法或參數錯誤分開傳達。結果可提供可讀文字與結構化內容。 |

驗收時由一個用戶端提交工作、寫入文件與交接；獨立 session 經另一入口以相同產品與 WorkflowRef 取得精確版本、快照、回條及下一步。讀取本身不會取得執行權。

## CLI 讀回與結束碼

help 與 version 可離線執行。連線範圍包含 endpoint、store、personal namespace 與選定產品，送出資料與目前選擇不符時先在客戶端拒絕。redirect 不轉送憑證。context --all 只合併同一快照的頁面；query、submit 接受完整的查詢或命令檔。提交前查原目標回條，即使取得回條，仍以原命令確認 digest。若送出後失去可驗證回覆，再查回條作為協調資料，維持 unknown 到原請求能被確認。

JSON 模式的 stdout 單獨輸出結構化結果，診斷使用 stderr，敏感字串遮蔽時給出 redacted 標示。退出碼 0 表示查詢成功或命令接受，2 為輸入或設定錯誤，3 為協定或連線無法驗證，4 為權限或業務拒絕，5 為操作結果未知。成功查回已拒絕的回條時，查詢回 0 並保留 rejected outcome。Windows profile 的 configure、status、run、remove 限於目前 OS 使用者。run 限該次子程序使用秘密並保留業務退出碼。
