# 產品與協作工作範圍

目前的產品登錄由 ProductRegistry 提供。建立、改名、分頁、指定產品讀取和操作回條依[Board 契約](../../../../src/BC-Contracts/Board/README.md)；產品名稱可變，產品 ID 穩定。讀待辦時使用同一產品 ID 和獨立的待辦修訂。

協作工作使用包含 store、namespace、project、record kind 與 workflow ID 的完整 WorkflowRef。服務由可信身分解析 owner 與能力。切換產品時，搜尋游標、固定快照、文件原文、決策、草稿與操作回條必須重新核對完整範圍。[協作契約](../../../../src/BC-Contracts/Collaboration/README.md)

- A、B 產品各自有同名的工作與文件。查詢 A 時只得到 A 的資料，B 的 cursor 或 snapshot 用於 A 時拒絕。
- 名稱變更保留工作與文件的 reference。任務認領、文件版本、workflow 修訂和操作結果各依所屬範圍處理。
- 使用者送出 A 的操作後連線中斷。在 A 查回原操作，對照目標、版本及 digest；B 的同名操作無法用來確認 A 的寫入。
- ProjectRef 供定位；可信 owner、store 及能力決定讀寫授權。
