# 本機 MVP 驗收對照

從 `src/` 執行 `npm run build`、`dotnet test Board.slnx` 和 `npm run test:acceptance`。也可用 `npm test` 一次執行後兩項。首輪安裝、瀏覽器選擇及 YARP 入口見[本機指南](../../../src/README.md)。

| 使用者要確認的行為 | 判斷成敗的依據 | 可執行的測試 |
| --- | --- | --- |
| 建立產品，重送建立或改名，維持產品隔離 | 兩個獨立 SQLite 連線競爭同一修訂。比較原識別、名稱、勝出修訂與重開資料庫後的回條。 | [產品與規劃 .NET](../../../src/Tests/BoardPlanning.Tests) · [產品 HTTP 與瀏覽器](../../../src/Tests/ProductRegistry/registry.mjs) |
| 編排原生待辦、Bug、Sprint、工作階段與轉換 | 使用給定的父子、同層順序、星期界線與允許轉換。遭拒的編輯須保留先前狀態與歷史。 | [待辦 .NET](../../../src/Tests/BoardPlanning.Tests/ProductBacklog) · [HTTP](../../../src/Tests/ProductBacklog/backlog.mjs) · [瀏覽器](../../../src/Tests/ProductBacklog/browser.mjs) |
| 連結 PBI、建立計畫、承接任務、寫文件及交接 | 依契約固定向量核對原文雜湊、修訂與 ActorRef。讓另一個程序讀取相同 WorkflowRef、回條和版本。過期或撤銷的身分、錯誤的產品或快照應遭拒。 | [WorkflowCollaboration .NET](../../../src/Tests/WorkflowCollaboration.Tests) · [工作詳情與身分](../../../src/Tests/WorkflowCollaboration.Tests/browser.mjs) · [雙向工作關聯](../../../src/Tests/WorkflowCollaboration.Tests/planning-browser.mjs) |
| 交付部分成果，記下部署、重試、回復與環境讀回 | 同一張卡、兩個受領人或環境、事先指定的產物與時間。驗證交付當時的政策和項目版本，僅在環境觀察符合時顯示已部署。 | [Delivery .NET](../../../src/Tests/Delivery.Tests) · [交付操作與回覆遺失](../../../src/Tests/Delivery.Tests/browser.mjs) |
| 編輯人工工作與文件、用本機可攜紀錄交接並還原 | 檢查固定原文位元組與獨立審閱者，竄改套件或中斷還原應保持目的地完整。匯入另一個 SQLite 檔後，重新啟動並繼續執行。 | [WorkRecords .NET](../../../src/Tests/WorkRecords.Tests/WorkRecordScenarios.cs) · [CLI、MCP、瀏覽器、服務中斷與還原競爭](../../../src/Tests/WorkRecords.Tests/gateway.mjs) |
| 讀取外部 PBI 的已知觀察與固定來源目錄 | 兩個儲存庫的同號 Issue 應維持各自識別。固定資料集使用 201 個工作、1,752 個文件及 20 個未記錄狀態。缺來源、已確認空集合、損毀檔與有效位元組各有自己的期望結果。 | [SourceCatalog .NET](../../../src/Tests/SourceCatalog.Tests) · [固定來源經 YARP 讀取](../../../src/Tests/Board.Browser/core.mjs) |
| 保存與發布不可變來源副本 | 從預先提供的原始位元組獨立計算雜湊。檢查錯誤 chunk、競爭、權限、固定舊版、收據復原與實際下載，並從 CLI 及 MCP 讀回同一版任務卡。 | [SourceReplica .NET](../../../src/Tests/SourceReplica.Tests) · [用戶端驗證](../../../src/Tests/SourceReplica.Tests/client.mjs) · [發布、讀回與下載](../../../src/Tests/SourceReplica.Tests/browser.mjs) |
| 從首頁跨產品找工作並讓另一個客戶端接手 | 經 YARP 建立 Bug 及工作，CLI 重送同一命令，獨立 stdio MCP 讀回同一修訂，從首頁循連結開啟同一份詳情。Windows 另由測試專用 Credential Manager profile 檢查權限。 | [跨領域流程](../../../src/Tests/Board.Browser/core.mjs) · [入口與唯讀模式](../../../src/Tests/Board.Browser/smoke.mjs) |

[CLI 與 MCP 契約驗收](../../../src/Tests/Board.Browser/clients.mjs)另透過 YARP 檢查工具探索、權限拒絕、被竄改的收據與重新提交原命令。

外部觀察與來源目錄的測試使用本機提供的固定資料。GitHub Issues、Projects 的遠端寫入、OAuth2、實際部署與環境供應端的驗證，留待 MVP 驗收後進行。
