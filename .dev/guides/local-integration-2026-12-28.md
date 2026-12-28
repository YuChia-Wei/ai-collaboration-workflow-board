# .NET 本機整合驗收紀錄

2026-12-28　Windows x64，隔離資料。驗收對象為 `92390d4e5198fb81798e431e94d1d91eb556d887`，`src` 的 Git tree 為 `00d08748a45dd8ab887c1a0eac8c8801853c05f9`。本頁記錄合併前的結果。後續版本應重新核對來源與實際執行結果。

## 範圍與條件

[系統規格](../specs/system.spec.md)與[七個使用情境](../../Docs/scenarios.md)定義產品行為。[整合案例](../specs/tests/service-integration.test-spec.md)另測兩個同名產品在重啟與跨入口重送後的結果。驗收使用合成資料，沒有連接舊站、D1、GitHub 工作項目或部署目標。

從 Git 匯出乾淨快照，在 RAM disk 隔離程式、套件、暫存、瀏覽器資料與 SQLite。使用 Node.js 22.14.0、npm 11.16.0、.NET SDK 11.0.101、ASP.NET Core 與 .NET runtime 10.0.16。從 `src` 依[驗證指南](../../src/README.md#驗證)依序執行。

| 步驟 | 觀察結果 |
| --- | --- |
| `npm ci` 與 `npm --prefix Frontend/Web ci` | 鎖定安裝通過。npm 提醒 esbuild 的安裝腳本尚未列入允許清單，未變更政策。 |
| `npm run build` | 前端和 .NET 方案建置通過，方案 0 警告、0 錯誤。 |
| `npm test` | 297 項 .NET、44 項 Node 全數通過且無略過，29 個專案通過架構檢查，14 支入口腳本依序成功。Node 22 的 SQLite 測試工具出現實驗性功能提示。 |
| `node Tooling/Architecture/probe.mjs <暫存根目錄>` 及 Release 架構檢查 | DateTimeOffset 正例可編譯，TimeProvider 反例觸發 APDDD1031。方法檢查只涵蓋具對應角色及目標的型別。 |
| `npm run --silent test:performance -- --enforce --retention` | 7 個情境與同步配置檢查通過。另取得 2,000 次唯讀操作的 10 個檢查點。 |

## 哪些業務結果有直接證據

| 範圍 | 實際驗證的結果 | 入口 |
| --- | --- | --- |
| SYS-01 | 同名產品切換、跨入口競爭改名、部分產品總覽失敗、唯讀與 bearer 限制。 | [產品登錄](../../src/Tests/Acceptance/ProductRegistry/registry.mjs)、[首頁及查詢](../../src/Tests/Acceptance/Board/core.mjs)、[MCP](../../src/Tests/Acceptance/Board/mcp-http.mjs)、PF-07 |
| SYS-02 | 待辦與行事曆修訂分開、建立含父項的 Story，改排及調整期間保留卡片指派。 | [排程](../../src/Tests/Acceptance/ProductBacklog/calendar-browser.mjs)、[待辦瀏覽器](../../src/Tests/Acceptance/ProductBacklog/browser.mjs) |
| SYS-03、SYS-08 | 過期公告使整批連結失敗。成功後重啟，CLI 經 MCP 重送取得原回條，來源已到 v3，選取仍為 v2。解除後另一產品、人工紀錄、交付與待辦未變。另驗實際回覆中斷、回條寫入失敗與重試。 | [SI-01 至 SI-03](../../src/Tests/Acceptance/Board/service-integration.mjs)、[瀏覽器](../../src/Tests/Acceptance/WorkflowCollaboration/planning-browser.mjs)、[儲存失敗](../../src/Tests/Acceptance/Board/mcp-http.mjs) |
| SYS-04 | FT-C02 保留已取消任務。FT-P03 區分省略與 null。FT-Q05 保留 A 的進度及 B 的成果。FT-Q11 以不同 CLI 程序讀回兩份工作的原始引用與唯一缺漏。 | [命令、協定與交接對照](../specs/tests/internal-mvp.md) |
| SYS-05 | 需求狀態、交付、部署嘗試及各環境版本分開，重載後核對原草案。 | [交付](../../src/Tests/Acceptance/Delivery/browser.mjs)、[提醒](../../src/Tests/Delivery/Web/closure-reminders.test.mjs) |
| SYS-06 | 人工紀錄與可攜紀錄獨立，兩個實體庫間轉交一個 namespace，原憑證無效，新身分續寫。 | [工作紀錄](../../src/Tests/Acceptance/WorkRecords/gateway.mjs)、[封裝驗收](../specs/tests/local-records/portability.test-spec.md) |
| SYS-07 | 觀察與存檔各有修訂，驗證固定版本、原文、部分解讀與發布後查回。 | [來源存檔](../../src/Tests/Acceptance/SourceArchive/browser.mjs)、[副本讀回](../../src/Tests/ExternalSources/SourceArchive.Tests/ReplicaRoundTripTests.cs) |

開發期間另做兩項查核。第一項在 `4ff0829` 提交前的隔離案例中，初次重存 JSON 改動時間戳，於準備資料時收到 400。改為只變更預期版本的一個字元後，SI-02 在 v2 與 v3 比對處按預期失敗，還原資料後三段通過。第二項以 `6693dd2` 的服務執行[說明書](../../Docs/system.md)中的預設入口、產品清單和 `context --all`。原路徑重啟及停機備份副本都讀回修訂 5，唯讀副本可核對原回條並拒絕改名。這兩項補充查核的程式與情境資料在上述驗收對象中維持相同。

## 本機效能

使用 `board-local-v2` 與 Release、Server GC。12 個產品各有 8 張卡與 20 筆觀察。每項暖身 5 次，計時與記憶體各取 50 個樣本。資料量為單次操作回覆本文合計的最大值，配置為 API 與 Gateway 每次操作合計的平均值。

| 情境 | P95（ms） | 提案上限（ms） | 最大回覆（B） | 配置（KiB/op） | 提案上限（KiB/op） |
| --- | ---: | ---: | ---: | ---: | ---: |
| PF-01 首頁 | 9.59 | 500 | 7,364 | 793.7 | 1,024 |
| PF-02 搜尋 | 13.27 | 750 | 162,636 | 1,537.2 | 2,048 |
| PF-03 單卡交付 | 1.48 | 150 | 679 | 61.9 | 80 |
| PF-04 人工紀錄 | 2.22 | 150 | 1,579 | 34.4 | 48 |
| PF-05 建立雙來源工作 | 5.09 | 250 | 604 | 309.2 | 400 |
| PF-06 原樣重送 | 1.41 | 150 | 604 | 50.7 | 64 |
| PF-07 競爭改名 | 183.31 | 500 | 548 | 126.6 | 160 |

- 本次 `exceeded` 為空。裝箱再拆箱對照為 24 B/op，單獨拆箱與指定的名稱驗證均為 0 B/op。滿頁 100 筆登錄與協作清單分別為 26,880 與 176,576 B/op。六個受查組件仍有 38 個靜態 IL 位置，不能把它們當成執行次數，也不能推論整個產品沒有裝箱。
- 記憶體輪的搜尋在 API 記錄到 Gen 0、1、2 各 4、2、2 次，其他情境與 Gateway 的該項計數均為零。另起服務重複 2,000 次唯讀操作，API 回收後存活量增加 134.7 KiB，工作集增加 80.55 MiB。Gateway 分別增加 235.3 KiB 和 6.07 MiB。最後三個檢查點兩端的回收後存活量均持平。工作集包含受控存活物件以外的開銷，短期觀察無法判定長期洩漏。
- 這是一次驗收讀值。使用[提案門檻](../specs/performance.spec.md)，未測瀏覽器繪製、遠端網路與長期多人負載。變更前後的六組成對比較與延長讀取見[既有量測](../design/memory-performance.md)，不把這次重跑當成新的前後比較。

## 證據界線

- [AICF v0.25.3](https://github.com/YuChia-Wei/ai-collaboration-framework/releases/tag/v0.25.3) 為查核當時最新正式版，來源 `1370fe425e88cb5d15d8f25671bd84170a37e85f`。核對官方發布內容 412 項及 29 個引擎檔案。官方 `inspect` 顯示 `managed-bytes-consistent`，253 個受管檔案無漂移。官方 reader 讀回 96 個資源、0 個綁定。這項結果不評斷各份規格的業務語意。
- 已核對規格的內部連結、19 個命令、8 個查詢的編號與契約樣本。測試只證明上表列出的實際入口與資料，未逐一窮舉所有拒絕變體。[瀏覽器剩餘情境](../specs/tests/board-web/browser.test-spec.md#測試入口與尚待核對的變體)、[真實 Agent 工作階段](../specs/tests/collaboration/queries.test-spec.md#ft-q09)及[遠端供應端中斷](../specs/tests/collaboration/queries.test-spec.md#ft-q10)未在這輪驗證。
- 未執行舊站資料移轉、外部登入、GitHub Actions 或線上部署。[Rust 桌面案例](../specs/tests/desktop.test-spec.md)僅為設計。實際使用者對操作方式的驗收另行進行。
