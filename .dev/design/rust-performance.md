# .NET 與 Rust 的本機對照

在相同的 Linux 主機上，兩個 Release 後端在四輪直接 HTTP 和四輪經 YARP 的 PF-01～07 皆符合[提案門檻](../specs/performance.spec.md)。**透過 YARP 時，.NET 的搜尋、交付、人工紀錄及重送 P95 較低，Rust 的首頁、建立雙來源工作及競爭改名 P95 較低。** 在同機的桌面工作區內，Rust 的第一次開啟較快，修改及重送較慢。實作與相依不同，數字僅適用於本組條件。

## 樣本與判定

- 2026-12-29，以 `4818e852a0cdb4a14224e46dccccaa11c68daf73` 的程式與比較器為準。該版 `src` 樹為 `29ddf5ed80ffb525a9dc46c394dd507d03c5e355`。應用端未改動既有 .NET 業務程式碼。下方重算工具後續加入。兩邊分別通過相同的 13 支可替換後端案例，完整 .NET 驗收另有兩支，[適用範圍](rust-board.md)分開看。
- Debian 13 x86_64、Linux 6.18.64、AMD EPYC 7763，容器 CPU 配額 4 核心、記憶體 16 GiB。Rust 1.101.0、.NET SDK 10.0.405／Runtime 10.0.16、Node 24.22.3。兩版用同一 overlayfs 目錄內不同的全新 SQLite，未用 RAM disk。僅有作業系統和容器所見的媒體資料。量測各組循序執行，沒有並行建置或另一組負載。共享主機仍有排程和 I/O 變動。
- 每輪各跑一次 .NET 和 Rust，順序為 AB、BA、AB、BA。每個情境暖身 5 次，記錄 50 次，失敗、逾時或結果錯誤會中止。每輪按最近秩取 P50、P95、P99，再取四輪統計量的中位數。50 筆下的 P99 就是該輪最大值，不足以估計極端尾端。各輪時間可由原始 JSON 核對。
- 本表的「就緒」從父程序啟動到子程序輸出實際監聽位址。「首查」從同一起點到空產品清單已解碼。「重開」為結束程序後沿用原檔再起新程序。「復原」為重開到成功查回最後一筆雙來源工作回條，另確認產品修訂。都是程序啟動，未驅逐磁碟頁面或主機快取。暖身後的操作與啟動分列。
- Linux 由 `/proc` 讀實際服務 PID 的 VmRSS、VmHWM 與 CPU ticks。閒置取就緒當刻。峰值涵蓋啟動、建檔與該輪 PF。CPU 時間為 PF 前後的程序差額，包含暖身、結果核對與間接請求。CPU ms 可以大於經過時間。未把 Node 客戶端或瀏覽器計入 API。Rust 沒有 CLR 的受控配置與 GC 計數器。

## API 與閘道

同一 [fixture](../../src/Tests/Performance/fixture.mjs) 建立 12 個產品，每個 8 張卡片、20 筆來源觀察。兩邊都用本機 Planner，直接 HTTP 附隨機服務間金鑰，經 YARP 由閘道代加。每輪每個後端 350 次計時操作、1,600 個計時請求。目錄依序取清單和每批 6 個的兩批明細。改名同時送兩個請求，核對一成一敗與兩份原回條。整理結果的三個讀取不計入該次延遲或吞吐量分子。吞吐量以該情境的計時請求數除以經過秒數，分母包含樣本間的核對成本，並非飽和 QPS。

| 路徑 | 就緒 ms | 首查 ms | 重開 ms | 復原 ms | API 閒置／峰值 MiB | API CPU ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 直接 .NET | 518.88 | 932.14 | 370.10 | 961.76 | 47.70 / 120.61 | 7230 |
| 直接 Rust | 17.22 | 19.86 | 7.95 | 10.77 | 6.86 / 21.52 | 2395 |
| YARP → .NET | 1028.26 | 1545.29 | 730.67 | 1453.60 | 48.27 / 123.39 | 7480 |
| YARP → Rust | 448.23 | 671.71 | 423.53 | 578.05 | 7.01 / 20.65 | 2300 |

### 直接 HTTP

[直接樣本](rust-samples/direct-http.json)的每列依序列 P50 / P95 / P99。回覆量取四輪所有樣本中單次操作的最大合計 bytes。動態時間的精度與 JSON 編碼會影響位元組數。跨實作測試以解碼後的完整欄位核對，不要求屬性排序相同。

| 操作 | .NET ms | Rust ms | 請求／秒 .NET / Rust | 最大 bytes .NET / Rust |
| --- | ---: | ---: | ---: | ---: |
| PF-01 首頁 | 7.49 / 16.35 / 23.76 | 7.88 / 10.76 / 14.08 | 1463.51 / 1558.93 | 7,364 / 7,364 |
| PF-02 搜尋 | 12.75 / 21.70 / 29.60 | 10.54 / 21.70 / 28.42 | 916.39 / 1080.39 | 162,644 / 160,823 |
| PF-03 交付 | 1.06 / 1.57 / 2.05 | 0.88 / 1.22 / 3.58 | 890.44 / 1055.13 | 679 / 640 |
| PF-04 人工紀錄 | 0.90 / 1.42 / 2.56 | 0.86 / 1.27 / 2.61 | 963.08 / 1077.83 | 1,579 / 1,567 |
| PF-05 雙來源建立 | 7.85 / 13.34 / 15.73 | 4.29 / 6.49 / 9.78 | 111.83 / 218.62 | 604 / 604 |
| PF-06 原樣重送 | 1.02 / 1.80 / 2.86 | 0.96 / 1.31 / 2.09 | 846.24 / 1004.25 | 604 / 604 |
| PF-07 競爭改名 | 156.99 / 165.96 / 282.75 | 7.28 / 13.02 / 13.42 | 12.03 / 171.87 | 548 / 548 |

### YARP HTTP

[閘道樣本](rust-samples/gateway-http.json)的啟動還含原有前端靜態主機與閘道，請求不含 React 繪製。使用 .NET／Rust 後端時，閘道本身閒置 47.57 / 47.58 MiB、峰值 71.88 / 69.54 MiB、PF 使用 CPU 2,695 / 2,360 ms。峰值時刻可能不同，不把兩個程序峰值相加作為同一時間的用量。

| 操作 | .NET ms | Rust ms | 請求／秒 .NET / Rust | 最大 bytes .NET / Rust |
| --- | ---: | ---: | ---: | ---: |
| PF-01 首頁 | 11.33 / 20.07 / 29.97 | 10.66 / 16.61 / 21.78 | 1075.13 / 1141.66 | 7,364 / 7,364 |
| PF-02 搜尋 | 16.67 / 27.26 / 39.69 | 14.61 / 28.94 / 33.24 | 722.44 / 783.80 | 162,643 / 160,823 |
| PF-03 交付 | 1.53 / 2.23 / 4.26 | 1.42 / 3.41 / 4.47 | 622.84 / 619.87 | 679 / 640 |
| PF-04 人工紀錄 | 1.25 / 1.63 / 3.85 | 1.40 / 2.60 / 4.06 | 759.53 / 655.83 | 1,579 / 1,567 |
| PF-05 雙來源建立 | 8.26 / 11.69 / 13.93 | 4.77 / 7.40 / 8.70 | 117.39 / 185.18 | 604 / 604 |
| PF-06 原樣重送 | 1.39 / 2.27 / 4.70 | 1.63 / 2.57 / 2.86 | 641.30 / 573.81 | 604 / 604 |
| PF-07 競爭改名 | 157.39 / 199.76 / 240.61 | 8.41 / 15.53 / 24.57 | 11.90 / 136.51 | 548 / 548 |

### API 與閘道的配置計數

`ffb1928` 在同一 Linux 主機、磁碟與工具版本，沿用 `board-local-v2` 的資料與驗證。[直接量測](rust-samples/direct-allocations.json)和[經 YARP 量測](rust-samples/gateway-allocations.json)各四輪，按 AB、BA、AB、BA 交錯。每次啟動全新服務、資料庫及連接埠。在前述正常計時之外，兩版每輪另對 350 次操作、1,600 份 HTTP 回覆取樣。共 5,600 個操作和 25,600 份正式回覆。全部通過請求數、回條、工作與修訂核對。同期沒有其他建置或負載測試。

[測試主機](../../src/Tests/Performance/Board.Performance.Rust/examples/api-allocations.rs)直接組裝正式 Rust API 路由，與桌面共用測試計數器。.NET 參考 API 和兩邊的 YARP 使用原 [StartupHook](../../src/Tests/Performance/Board.Performance/StartupHook.cs)。標準串流以 B、E 界定單一區間。由送出第一筆前，到讀完全部回覆及解讀 JSON，涵蓋程序全部執行緒、測試通訊與背景工作。多請求批次算一次操作。PF-07 的三筆核對讀取在區間之外。暖身 5 次、正式 50 次。另於區間外取 H 讀值，含 .NET 強制回收後的存活量或 Rust 配置減去釋放的用量。所有空白區間讀到 0 bytes，未作扣除。一般產品的正常相依樹不得連入此計數器。

表中每欄為 50 次 B/op 平均值的四輪中位數，兩個數字依序對應 .NET 與 Rust 後端。API 兩欄分別為 .NET 受控配置與 Rust System 要求的位元組，兩者都未計入 SQLite 的原生配置。YARP 兩項皆為相同 .NET 程序類型。不同計數器測得的值不相加，不以這些儀器的耗時評斷延遲。

| 操作 | 直接 API 之 .NET / Rust | 經 YARP 之 API .NET / Rust | YARP 自身的 .NET 受控配置 |
| --- | ---: | ---: | ---: |
| PF-01 | 720,636.80 / 1,355,397.28 | 724,436.48 / 1,355,108.28 | 83,229.44 / 88,682.08 |
| PF-02 | 1,483,393.68 / 2,940,606.75 | 1,490,674.96 / 2,941,372 | 88,025.76 / 85,497.52 |
| PF-03 | 56,208 / 50,774 | 56,636 / 50,833 | 6,768.24 / 6,884 |
| PF-04 | 28,260.32 / 38,340 | 28,692.32 / 38,807 | 6,583.28 / 6,676 |
| PF-05 | 308,658.16 / 146,165.64 | 309,229.36 / 150,478.24 | 7,471.92 / 7,564.08 |
| PF-06 | 44,056.32 / 44,800.70 | 44,522.56 / 47,549.22 | 7,470.40 / 7,574.40 |
| PF-07 | 114,420.56 / 53,966.97 | 115,292.16 / 60,718.86 | 13,974.72 / 13,941.12 |

PF-02 直接 HTTP 的 Rust 版每次約有 30,308 份新配置和 1,027 次重配。每批可能有六個並行查詢，SQLite 全程序的區間最大值為 1,051,232 bytes。正常計時的程序峰值涵蓋所有配置來源，和上述兩種讀值均不可互換。每輪 API 和閘道各自的存活量、工作集、世代計數、暫停、Rust 釋放量和 SQLite 峰值保留於原檔。另以 `node Tests/Performance/run.mjs` 跑原有 .NET 基準，`exceeded` 和 `allocations.exceeded` 都是空陣列。

### 減少規劃與首頁的複製

2026-12-29 的 `33b10aed5324bd8df300e17724e5c6bc27067eec` 沿用同一台機器及前述程序。從這個提交建置測試主機，依次量[直接 HTTP](rust-samples/direct-allocations-56e496d.json)與[經 YARP](rust-samples/gateway-allocations-56e496d.json)，各四輪 AB、BA、AB、BA。量測期間沒有並行編譯與另一組測試。5,600 次操作、25,600 份正式回覆都通過，空白區間為 0。原始資料可以用 `node Tests/Performance/pairs.mjs ../.dev/design/rust-samples/direct-allocations-56e496d.json` 重算，第二份將檔名前綴換成 `gateway`。

改動集中於 Rust 讀取路徑。規劃頁直接序列化有型別的結果，單次查詢以產品識別讀回兩份獨立的待辦和行事曆快照。已擁有的歷史、交接及證據移入回覆，不再複製整份工作。首頁只取工作摘要及觀察狀態，仍核對來源卡片的欄位和型別。兩條路徑都查驗 SQLite 文字的 UTF-8。沒有改動交易同步設定、回條語意或暖身條件。

| 操作 | 直接 API B/op .NET / Rust | Rust 直接相對於 `ffb1928` | 經 YARP 的 API B/op .NET / Rust | YARP 自身 B/op .NET / Rust |
| --- | ---: | ---: | ---: | ---: |
| PF-01 | 719,276.64 / 374,984.64 | −72.33% | 723,997.04 / 374,696.28 | 85,339.36 / 87,064.40 |
| PF-02 | 1,482,498 / 1,286,682.20 | −56.24% | 1,489,240.32 / 1,287,238 | 83,914 / 85,316.48 |
| PF-03 | 56,203.04 / 43,821 | −13.69% | 56,632 / 43,880 | 6,784.08 / 6,872 |
| PF-04 | 28,260.32 / 38,340 | 0.00% | 28,692.32 / 38,807 | 6,584 / 6,668.64 |
| PF-05 | 308,468.16 / 126,691.64 | −13.32% | 309,218.40 / 133,473.84 | 7,471.84 / 7,574.32 |
| PF-06 | 44,032.32 / 44,764.70 | −0.08% | 44,517.28 / 48,830.34 | 7,470.40 / 7,574.40 |
| PF-07 | 114,407.28 / 53,893.95 | −0.14% | 115,196.80 / 60,235.43 | 13,937.12 / 13,946.24 |

直接請求時，Rust 首頁的新配置次數由約 11,409 降至 2,313，搜尋由 30,308 降至 11,264。搜尋 SQLite 峰值卻由 1,051,232 升到 1,068,944 bytes，經 YARP 的 API 重送配置量也增加 2.69%。這兩組是不同時段的量測，不能把細小差異完全歸因於程式變更。上表百分比只比較同一個 Rust 計數器。無法據此推論整體記憶體改善幅度或操作延遲。

### 名稱驗證與協作清單

[第一次量測](rust-samples/directory-b6d3bc1.json)用 `ffa0a60`，[移除重複投影後](rust-samples/directory-4faa503.json)用 `d5ba5e8`。兩次皆在上述 Linux 主機。每次執行[四輪配對](../../src/Tests/Performance/compare-directory.mjs)，每個子程序用單獨的 SQLite 建立 100 個相同產品，每輪由 1 到 12 再到 100 筆，頁面上限均為 100。每種清單各先查 200 次，另測七組各 200 次。每次都檢查筆數，另比對身分、順序、修訂、中文名稱、游標及結束後的資料庫。每個程序取七組 B/op 的中位數，表格再取四輪中位數。

| 產品數 | 登錄 .NET | 登錄 Rust 前後相同 | 協作 .NET | 協作 Rust 原值 | 協作 Rust 修改後 |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 1,808 | 726 | 26,368 | 3,673 | 2,195 |
| 12 | 4,600 | 1,456 | 43,064 | 32,607 | 14,871 |
| 100 | 26,880 | 8,064 | 176,576 | 264,847 | 117,047 |

兩版均以 160 個 🧪 檢查名稱，每組 10,000 次，驗證配置為 0 B/op。.NET 停用分層編譯，用 `GC.GetAllocatedBytesForCurrentThread`，裝箱正對照為 24 B/op，讀取既有值為 0。IL 檢查涵蓋六個組件，共列 39 個裝拆箱位置。Rust 使用 System 分配計數，`Box<u32>` 正對照為 4 B/op，讀取既有值為 0。這些只用於檢驗計數，Rust 不執行 CLR 指令。

Rust 版的 `project.list` 原先已有 JSON 列，組回覆時又轉換整頁。改成[移交列與名稱](../../src/Board/Composition/WorkflowBoard.Composition.Rust/src/workflows.rs)後，滿頁每次用量減少 55.81%，新配置由 3,420 次降至 1,619 次，SQLite 峰值均為 174,888 bytes。原先四輪都超過 176 KiB 提案，修改後兩版均無超過值。這裡的 Rust 配置與 .NET 受控配置涵蓋範圍不同。不能把比較結果當成全程序記憶體或 API 延遲。

### 大量資料與重複查詢

- 直接 HTTP 另起新程序與新庫，依序建立 1,000 張 Epic，每次都核對成功及修訂。單筆完整建立 P95 為 .NET 21.06 ms、Rust 11.26 ms。前 100 筆各為 11.38 / 5.10 ms，後 100 筆各為 22.86 / 14.83 ms。包含網路、業務、序列化、交易及持久化。內部使用快照的改寫成本隨卡片數增加。
- 清單逐次核對 1,000 個 ID 與標題及修訂。查詢 P50 / P95 / P99 分別為 .NET 11.87 / 20.72 / 23.41 ms、Rust 8.28 / 20.76 / 24.92 ms。平均回覆 499,909 / 482,118 bytes。
- 再以另一個固定資料庫做 2,000 次唯讀操作、14,000 個請求，保留十個檢查點。起訖 RSS 為 .NET 102.77 → 106.54 MiB，Rust 17.14 → 19.09 MiB。這些是程序工作集，不能判斷個別物件存活或推論洩漏。


### 逐批觀察唯讀請求

`5e74851` 的[直接 HTTP 原始資料](rust-samples/direct-allocations-e5a169f.json)與[經 YARP 原始資料](rust-samples/gateway-allocations-e5a169f.json)沿用相同主機、SQLite 目錄、建置和四輪順序，依次執行。每次跑完七項配置測量都關閉程序，再由空白資料庫建立相同資料。新程序先跑 PF-01～04 五次，記下基準，接著每批 50 組讀取。兩種路徑各八個程序組，合計 32,000 次唯讀操作、224,000 個正式回覆，另有配置輪的 5,600 次操作及 25,600 個正式回覆。沒有混入延遲樣本。原始 JSON 記錄每批的計數、本文量、程序讀值及空白校正，每一方可由 `pairs.mjs` 重算各檢查點的四輪中位數。

| 路徑及程序 | 存活 bytes，起點 → 第 2,000 次 | 工作集 MiB，起點 → 第 2,000 次 |
| --- | ---: | ---: |
| 直接 .NET API | 6,214,292 → 6,590,260 | 98.14 → 110.53 |
| 直接 Rust API | 1,593,181 → 1,634,583.5 | 17.14 → 19.12 |
| YARP → .NET API | 6,176,784 → 6,417,404 | 98.44 → 111.63 |
| YARP → Rust API | 1,509,719 → 1,509,822.5 | 17.12 → 18.39 |
| 接 .NET 的 YARP | 1,635,816 → 2,037,064 | 69.09 → 81.01 |
| 接 Rust 的 YARP | 1,831,000 → 1,894,368 | 63.38 → 80.75 |

讀值可能有小數，因為兩個中間讀值取平均。直接 Rust API 在第 600 次後，開啟描述元的中位數保持 22，活躍配置在 14,134～14,137.5 個區塊之間。經 YARP 的 Rust API 各檢查點皆為 16 個描述元。兩種路徑的 Rust 程序在 88 個觀察點的 SQLite 使用量皆為 0，期間仍有 SQLite 配置，峰值見各操作的 `sqlitePeakBytes`。工作集仍然增加，尤其直接 Rust 的首尾相差約 1.98 MiB。配置器保留區、原生依賴、執行緒與連線壽命都可能影響工作集，這些數字不足以歸因。

.NET 與 YARP 只列回收後受控資料。直接 .NET API 四輪中位數在第 1,000～2,000 次仍由 6,510,840 增至 6,590,260 bytes。這批沒有物件根或配置堆疊。應用程式仍健康，不能從單一統計量確定成因。後續可用同主機較長的相同唯讀情境，另行擷取測試程序的記憶體診斷，不混入這組樣本。

## 桌面

[工作區樣本](rust-samples/workspace.json)與[視窗樣本](rust-samples/window.json)沿用 `board-desktop-v1`。每個工作區有 12 個產品、每產品 8 張卡。比較器逐一以唯讀連線檢查 32 份 SQLite。計時與第二輪寫入庫各有 151 筆待辦和 122 筆登錄回條，留存量與視窗庫各 96 和 12，全部零待確認且 `quick_check` 通過。

| 測點 | .NET | Rust |
| --- | ---: | ---: |
| 空工作區開啟 ms | 210.02 | 9.41 |
| 2,000 次固定讀取前後工作集 MiB | 67.77 → 68.30 | 8.52 → 8.53 |
| 工作區程序峰值 MiB | 68.62 | 8.53 |
| 計時後主資料檔 bytes | 475,136 | 552,960 |
| 新視窗程序到可操作 ms | 2,108.08 | 210.80 |
| 視窗初始／110 次操作後工作集 MiB | 158.96 / 175.73 | 121.54 / 121.83 |
| 視窗程序峰值 MiB | 177.43 | 122.75 |

| 操作 | .NET P50 / P95 / P99 ms | Rust P50 / P95 / P99 ms |
| --- | ---: | ---: |
| 工作區產品清單 | 0.12 / 0.20 / 0.34 | 0.34 / 0.57 / 0.78 |
| 工作區單一產品 | 0.62 / 0.94 / 1.01 | 0.67 / 0.92 / 1.00 |
| 修改待辦 | 4.37 / 6.32 / 7.82 | 7.98 / 12.31 / 21.59 |
| 原樣重送 | 1.21 / 1.54 / 1.67 | 5.40 / 9.28 / 10.05 |
| 兩窗改名請求 | 6.75 / 11.89 / 37.75 | 14.22 / 18.52 / 20.44 |
| 視窗切換產品 | 41.26 / 65.12 / 99.81 | 9.59 / 11.98 / 19.99 |
| 視窗篩選待辦 | 20.55 / 34.55 / 41.64 | 4.71 / 5.23 / 5.88 |

- 工作區含排隊、實際 SQLite 與待確認處理。每輪有 55 次修改和 55 次重送。兩個視窗的改名請求先排入相同工作區，兩者持相同修訂。重開後核對全部 110 個原結果及待辦內容。Rust 四次重開到第一個讀取的中位數為 2.80 ms。.NET 在這個階段核對相同結果，未單列這段時間。
- [.NET 待確認紀錄](../../src/Board/Presentation/WorkflowBoard.Desktop/Workspace/PendingJournal.cs)以暫存檔、落盤、改名及刪除處理。[Rust 工作區](../../src/Board/Presentation/WorkflowBoard.Desktop.Rust/src/workspace.rs)分別提交意圖、業務結果、確認清理。應以相同恢復條件對照。不能把時間差全歸因於語言或單一 SQL 語句。主資料檔大小不含檔案系統目錄及鎖。
- 桌面在 Linux Xvfb 1440×960、24 位元、軟體 OpenGL 下開原生視窗。父程序量新程序到首個產品可互動的通知。兩版都確認產品、卡片、可操作控制項。[Avalonia](../../src/Tests/Performance/Board.Desktop.Performance/WindowSample.cs)觀察視窗和動畫影格，[egui](../../src/Tests/Performance/Board.Desktop.Performance.Rust/src/window.rs)由量測驅動程式要求重繪，檢查 AccessKit 輸出並提供下次事件。這段不保證實體螢幕已完成掃描。兩者介面密度、重繪節奏、測試驅動方式不同，仍需實機走查。
- 後續將大量卡片載入、跨欄拖曳、從點選到輸入法可以打字的時間分開記。使用同樣的 1,000 張卡及流程，紀錄拖曳開始、放開、確認送出、顯示新狀態及重開後的修訂。若一方只有選單命令，僅比較命令後半段。另在相同的 Chromium、YARP 及 React 下以頁面可操作狀態量整條 Web 路徑，保持首訪與暖快取獨立。此次未用瀏覽器驗收總耗時代替這些指標。

### 桌面工作區的配置與留存

以 `26084b1` 的[獨立量測程式](../../src/Tests/Performance/Board.Desktop.Performance.Rust/examples/desktop-allocations.rs)再跑[四輪配對](rust-samples/desktop-allocations.json)。同一 Linux 主機與磁碟，AB、BA、AB、BA，12 個產品各 8 張卡。兩邊都先跑一次完整流程，再用新目錄量配置，第三個目錄量留存。服務和 GUI 均未啟動。24 份工作區資料庫通過唯讀核對和 `quick_check`，全部沒有待確認操作。每次重開核對 110 個改名結果、修訂、標題與卡片數。

在工作排入前開啟計數區間，取回結果後就停止，之後才驗證業務結果。操作完成後仍持有的回傳物件可能在區間外釋放。每項暖身 5 次，50 個正式樣本，合計 2,000 個樣本。表中每操作值是四輪平均值的中位數。SQLite 欄取全部區間內同時持有的最大值。

| 工作區操作 | .NET 受控 B/op | Rust 配置 B/op | Rust 新配置／重配次數 | Rust 版 SQLite 峰值 bytes／區塊 |
| --- | ---: | ---: | ---: | ---: |
| 產品目錄 | 4,936 | 4,289.04 | 42.02 / 15 | 176,808 / 487 |
| 讀一份產品 | 45,508.48 | 30,852.08 | 281.04 / 31 | 181,816 / 490 |
| 修改待辦 | 78,024 | 41,985.08 | 330.04 / 73 | 192,656 / 496 |
| 原樣重送 | 13,416 | 10,315.08 | 77.04 / 60 | 180,216 / 489 |
| 排入兩份競爭改名 | 29,529.44 | 15,090.12 | 114.06 / 90 | 189,552 / 494 |

- .NET 沿用 `GC.GetTotalAllocatedBytes(true)`，只涵蓋受控物件。各輪 50 組改名區間的 Gen0、Gen1、Gen2 次數中位數分別為 1、1、0，GC 暫停時間合計的中位數為 9.4 ms。世代次數可能重疊。
- Rust 測試程式以 `stats_alloc` 觀察全程序的 System 配置要求，包含擴充時的增加量，縮小量計在釋放端。不含配置器預留空間、原生函式庫自行配置的記憶體。每輪先驗一次 8,192 bytes 配置、擴充到 16,384、全數釋放。10,000 個空白區間沒有 Rust 配置，平均每區間耗時的四輪中位數為 56 ns，包含計數器讀取和核對，沒有扣除。
- Rust 測試另以 `sqlite3_status64` 在每次操作前只重設高水位，保留已用量，分開讀取目前與峰值。控制庫寫入 65,536 bytes，四輪峰值均為 158,880 bytes。這些峰值不能與每操作累計配置相加。未在 .NET SQLite 函式庫裝入相同計數器。兩邊的配置值無法代表相同範圍的總用量，也無法由配置量預測操作延遲。正式產品、一般計時與配置量測分開建置。
- 每方每輪再以相同工作區重複查詢目錄與快照，記錄基準與十個檢查點，共 2,000 次讀取。四輪起、終點的中位數分別為 .NET 強制回收後 1,250,564 → 1,275,356 bytes，Rust 配置減去釋放 175,915 → 176,059 bytes。Rust 四輪後十個檢查點介於 175,963 與 176,059 bytes，44 個檢查點都讀到 4 個檔案描述符及零 SQLite 使用量。存活量包含測試本身和工作執行緒，這個結果只代表固定讀取，另見[原生視窗診斷](rust-board.md#dt-06-資源診斷)。

### 平台程序讀值

[桌面與 API 共用的測試計數器](../../src/Tests/Performance/Board.Performance.Rust/src/process.rs)只讀自己的程序。Linux 讀 `VmRSS` 與 `VmHWM`，從 KiB 轉 bytes。Windows 用 `GetProcessMemoryInfo`、`GetProcessHandleCount`。macOS 用 `PROC_PIDTASKINFO` 和 `getrusage`，Darwin 的 `ru_maxrss` 單位是 bytes。無峰值或控制代碼計數時保留 `null`。每輪都必須有有效的目前用量。原摘要在 JavaScript 中把 `null` 除以 1,048,576 得到 0，已由反例捕捉並修正。舊版 Linux 樣本重算數字不變。

Linux 原生通過。Windows GNU x64 在隔離的 Wine 10 中完成配置、2,000 次讀取與 110 次視窗互動。工作集及峰值有讀值，控制代碼數無有效讀值。該輪同時建置其他目標，僅驗證計數介面。macOS arm64 通過交叉檢查，未在該平台執行。各 OS 的記憶體統計與共享頁計價方式不同，應在同一實機、同一作業系統成對比較。

### 跨欄拖曳的獨立樣本

以桌面產品 `f7aaaf5` 及本次加入的[量測程式](../../src/Tests/Performance/Board.Desktop.Performance.Rust/src/window/drag.rs)在同一 Linux Xvfb 跑一輪。兩個產品各 1,000 張 Epic，從第一個產品的第一張開始。每次按下標題、逐影格移動六次到另一欄、放開，取得相符的標題和目標階段再按「確認轉換」。五次暖身後記錄 50 次，以[完整樣本](rust-samples/drag.json)重算。按下到確認框含放開到確認框，兩段不相加。

| 時段 | P50 / P95 / P99，毫秒 |
| --- | ---: |
| 按下至確認框 | 59.50 / 79.09 / 121.10 |
| 放開至確認框 | 7.28 / 11.29 / 11.72 |
| 確認至原卡出現在目標欄且修訂可見 | 60.27 / 80.14 / 88.12 |

重開後核對待辦修訂 1,055、行事曆 0，第一張依序在 Active、Done 之間轉換，結束於 Active。其餘 999 張、第二個產品、待確認清單均未異動。這是注入 egui 事件到觀察 AccessKit 輸出的時間，不包含裝置、人工反應或螢幕掃描。[Avalonia 狀態看板](../../src/Board/Presentation/WorkflowBoard.Desktop/Planning.cs)由按鈕開啟待辦，無同樣的跨欄拖曳，不能作為語言比較。完成下節建置後，在同一個 `dir` 下另跑 `xvfb-run -a -s '-screen 0 1440x960x24 -nolisten tcp' "$desktop" --data-root "$dir" --board`。這項保留新建的資料目錄以便複核，單方結果不用成對統計工具。

## React 與 Chromium 整合量測

後加的 [board-browser-v1](../../src/Tests/Performance/browser.mjs) 在服務啟動後先透過 YARP 建立相同規模的 12 個產品。每個後端每輪使用全新 Chromium 程序及設定檔，1440 × 960、zh-TW。以頁內單調時鐘計時，程式碼只安裝測試觀察器，使用正式 React 資源和真實按鍵及按鈕。畫面有完整結果後再經兩次 `requestAnimationFrame`，給瀏覽器一次繪製機會，未量到顯示器或使用者反應。每項另暖身 5 次再取樣 50 次，每次都驗證結果與實際請求。測試選擇器、啟動瀏覽器、建立資料及事後核對不計入單次延遲。

| 項目 | 起點與畫面終點 | 各次經 YARP 的 API 請求 |
| --- | --- | --- |
| 首次首頁及重新載入 | 從導覽起點到工作首頁有 12 個產品、12 份執行中工作和完整目錄。首次進站另列。 | 存取權、目錄、12 次總覽，共 14 筆 |
| 跨產品搜尋 | 從 Ctrl + K 鍵盤事件到顯示找到 360 筆。另輸入「時段 8」核對 12 筆結果後關閉。 | 目錄、12 次規劃，共 13 筆 |
| 改名 | 從提交事件到對話框關閉且標頭已顯示新名稱。 | 一次寫入及一次自動重讀。後者可晚於畫面更新，兩者都必須在下一次操作前核對完成。 |

每次改名從真實請求核對原操作、前一修訂、成功新修訂及名稱，再透過獨立請求查回相同回條，最後讀到修訂 56。正式樣本各 700、650、100 筆前端 API 請求，不含額外核對。摘要拒絕不完整配對、不同瀏覽器版本、樣本不足、請求數或修訂不符的資料。這三項包含瀏覽器渲染、閘道及網路排程，另列於直接 HTTP 和僅經 YARP 的 PF 測量之外。後端與閘道的程序用量未包含 Chromium 子程序或靜態伺服器。

2026-12-29，`075084b` 的兩版產品，使用 Chromium 156.0.8078.79 和本節比較器。[四輪原始觀測](rust-samples/browser.json)依 AB、BA、AB、BA 排列。首次首頁列四輪的中位數，其餘為每輪 P50 / P95 / P99 的中位數，單位皆為 ms。

| 後端 | 首次進站 | 重新載入首頁 | 搜尋 | 改名 |
| --- | ---: | ---: | ---: | ---: |
| .NET | 619.90 | 124.85 / 182.70 / 253.35 | 71.30 / 91.90 / 142.35 | 43.55 / 45.30 / 62.85 |
| Rust | 395.90 | 128.25 / 167.25 / 329.60 | 73.60 / 90.40 / 167.40 | 43.30 / 46.45 / 65.90 |

合計 1,200 份正式互動樣本。首次進站前服務已啟動、已寫入準備資料，並未測量冷開機。Rust 首次首頁中位數較低，重新載入首頁的 P99 則較高。搜尋與改名 P95 差距都在 2 ms 內，小於一次典型 60 Hz 影格間隔。本機四輪資料不足以判斷人能否感受到差別。另一次與 Memcheck 同時進行的單邊試跑僅用於校驗工具，未列入表格。

## 直接重跑

先在 `src` 依[建置與驗收說明](../../src/README.md)備好客戶端、前端與 .NET。以下為 Linux Bash，使用同一個可寫目錄。在一般桌面可省略 `xvfb-run`。若只測 Rust 直接 HTTP，僅需 Node 與 API 執行檔，去掉 `--reference`。單邊原始報告不可交給成對統計程式。

```bash
set -euo pipefail
dotnet build Board.slnx -c Release
cargo build --release --locked --workspace --features desktop-performance/window
cargo build --release --locked -p desktop-performance --example desktop-allocations
cargo build --release --locked -p board-performance --example api-allocations --example directory-allocations
instrumented="$PWD/target/release/examples/api-allocations"
api="$PWD/target/release/board-api"
reference="$PWD/Board/Presentation/WorkflowBoard.WebApi/bin/Release/net10.0/WorkflowBoard.WebApi"
desktop="$PWD/target/release/desktop-performance"
avalonia="$PWD/Tests/Performance/Board.Desktop.Performance/bin/Release/net10.0/Board.Desktop.Performance"
dir="$(mktemp -d "$PWD/target/compare.XXXXXXXX")"
options=(--scratch "$dir" --rounds 4)
node Tests/Performance/compare.mjs --api "$api" --reference "$reference" "${options[@]}" --large --retention > "$dir/direct-http.json"
node Tests/Performance/compare.mjs --api "$api" --reference "$reference" "${options[@]}" --gateway > "$dir/gateway-http.json"
node Tests/Performance/compare-memory.mjs --api "$instrumented" --dotnet "${options[@]}" --retention > "$dir/direct-allocations.json"
node Tests/Performance/compare-memory.mjs --api "$instrumented" --dotnet "${options[@]}" --retention --gateway > "$dir/gateway-allocations.json"
node Tests/Performance/compare-directory.mjs --core "$PWD/target/release/examples/directory-allocations" --dotnet "${options[@]}" > "$dir/directory.json"
# 與 Web 驗收使用同一個 BOARD_BROWSER_PATH 或預設 Chromium 通道
node Tests/Performance/compare.mjs --api "$api" --reference "$reference" "${options[@]}" --browser > "$dir/browser.json"
node Tests/Performance/compare-desktop.mjs --allocations --desktop "$PWD/target/release/examples/desktop-allocations" --reference "$avalonia" "${options[@]}" > "$dir/desktop-allocations.json"
export LIBGL_ALWAYS_SOFTWARE=1
xvfb-run -a -s '-screen 0 1440x960x24 -nolisten tcp' node Tests/Performance/compare-desktop.mjs --desktop "$desktop" --reference "$avalonia" "${options[@]}" > "$dir/workspace.json"
xvfb-run -a -s '-screen 0 1440x960x24 -nolisten tcp' node Tests/Performance/compare-desktop.mjs --desktop "$desktop" --reference "$avalonia" "${options[@]}" --window > "$dir/window.json"
xvfb-run -a -s '-screen 0 1440x960x24 -nolisten tcp' node Tests/Performance/compare-desktop.mjs --desktop "$desktop" --reference "$avalonia" "${options[@]}" --large-window > "$dir/large-window.json"
for file in "$dir"/*.json; do node Tests/Performance/pairs.mjs "$file"; done
```

後續新增的 `large-window` 是另一組資料量，不能與本頁先前的 `window` 樣本混算。兩邊都用正式工作區逐張建立兩個產品、每產品 1,000 張 Epic。卡片及操作識別採相同公式，序號為產品序號乘以每產品 1,000 再加上卡片順序，避免跨產品選取連動。父程序核對順序、識別、標題、待辦修訂 1,000、行事曆修訂 0，確定持久化後另開量測程序。每次切換核對產品、第一列和清單總數，每次輸入最後一張完整標題或清除篩選後等到正確的 1 或 1,000 列。清除後 Avalonia 保留第 1,000 張選取。早期試跑要求首列仍可見，於第二次篩選逾時，可見的是第 992～1,000 張。現核對所選列號與實際顯示的末張標題。Rust 未自動選取，核對虛擬清單可見的首兩列和末列不會同時出現。程序關閉後，兩邊各產品都要有 1,000 筆待辦回條，登錄共 2 筆，沒有待確認。資料建置與事後查庫不計入啟動或互動。

初次把每產品 8 張直接擴為 1,000 張仍採間距 100。第二次切回第一個產品時，Avalonia 在 5 秒內找不到首列。另一次記下已載入 1,000 張、選取索引 100、可見標題為第 93～101 張。可用兩個產品分別建立卡片 101～1,100 及 201～1,200 重現。從第二個產品的第 1 張選回第一個產品，[清單選取邏輯](../../src/Board/Presentation/WorkflowBoard.Desktop/Planning.cs)沿用了識別 201。這符合切換後選取第 101 張的觀察，未觀察到跨產品寫入。失敗試跑未計入統計，原 8 張案例未變更。

以 `node Tests/Performance/pairs.mjs ../.dev/design/rust-samples/direct-http.json` 可重算已保存的一組。指令依序執行。每輪用新目錄，關閉程序後移除自建資料庫。建置、重跑、收集與摘要都需要檢查退出狀態。既有 `npm run test:performance` 保留為含受控探針的 .NET 測試。

## 建置與封裝

在另一個乾淨的 Git 原始碼快照，先還原 .NET，Cargo 使用已下載的鎖定套件。設定 `DOTNET_PROCESSOR_COUNT=4`、`CARGO_BUILD_JOBS=4`，循序各量一次 Bash `time` 的 real 秒。全新輸出資料夾不代表機器冷快取。僅改單一入口檔案的註解以觸發重建，不等於修改核心公開型別或大量相依。

| Release 動作 | .NET 秒 | Rust 秒 |
| --- | ---: | ---: |
| 無先前產物 | 33.471 | 254.099 |
| 不變重跑 | 4.009 | 0.332 |
| 僅改 Web API 入口註解後重跑 | 5.997 | 2.503 |

```bash
# 自 repository 根目錄執行。只在剛建立的副本改註解。
set -euo pipefail
bench="$(mktemp -d)"
git archive 4818e85 src | tar -x -C "$bench"
cd "$bench/src"
export DOTNET_PROCESSOR_COUNT=4 CARGO_BUILD_JOBS=4
dotnet restore Board.slnx --configfile NuGet.Config
time dotnet build Board.slnx -c Release --no-restore --nologo
time dotnet build Board.slnx -c Release --no-restore --nologo
printf '\n// Rebuild the HTTP entry point.\n' >> Board/Presentation/WorkflowBoard.WebApi/Program.cs
time dotnet build Board.slnx -c Release --no-restore --nologo
time cargo build --workspace --release --locked --offline
time cargo build --workspace --release --locked --offline
printf '\n// Rebuild the HTTP entry point.\n' >> Board/Presentation/WorkflowBoard.WebApi.Rust/src/main.rs
time cargo build --workspace --release --locked --offline
```

.NET 方案編譯了測試、工具與閘道。Cargo 的 `build` 不會編譯僅有整合測試的目標，測試須另跑。Rust 建置時另從 PATH 移除 .NET 與 Node。以上是各自常用的建置範圍，無法直接換算編譯器效率。

Linux x64 實測檔案大小如下。以相同 `src` 版本的 .NET 自含式目錄和 Rust 可執行檔核對，API 另保留上面僅註解的改動。目錄只加總一般檔案。桌面以單獨的封裝命令建置，和全 Workspace 編譯時的 feature 組合不同。兩個 ZIP 都以 `unzip -t` 核對。沒有簽署或對外發佈。

| 入口 | .NET | Rust |
| --- | ---: | ---: |
| API | 自含式 367 檔，115,770,919 bytes | 單一執行檔 15,769,816 bytes |
| 桌面目錄 | 自含式 247 檔，110,247,534 bytes | 執行檔、授權及清單 3 檔，31,330,442 bytes |
| 桌面 ZIP | 48,086,139 bytes | 10,647,465 bytes |

.NET 使用 `node Tooling/Desktop/publish.mjs --rid linux-x64 --output target/dotnet-zip`，API 用 `dotnet publish Board/Presentation/WorkflowBoard.WebApi -c Release -r linux-x64 --self-contained true -o target/dotnet-api -p:PublishSingleFile=false -p:PublishTrimmed=false -p:DebugType=None -p:DebugSymbols=false`。自含式 API 通過 PR 及 ReadOnly。Rust 使用 `node Tooling/Desktop/rust-package.mjs --output target/rust-zip`，保留程式及第三方授權資料。當時 Linux 清單有 20 個套件須再審核授權檔，不可當正式散布包。兩邊仍依賴平台視窗、字型、圖形及系統函式庫。API 執行檔未計入散布用的法律文件。

此處是第一次完整配對的歷史結果，保留在原提交的條件下解讀。`1960cf9` 另在既有檔案開啟時檢查主檔，防止誤選其他資料庫導致日誌復原。若要評估後續變更，應重跑相同命令，避免把舊樣本套用到新版本。

### 後續桌面封裝驗證

在 `4ec6ebb` 桌面程式加上[授權來源對照](../../src/Tooling/Desktop/notices/sources.json)後，以同一封裝命令和 `--target x86_64-pc-windows-gnu` 重測。檔案來源包括 Cargo 產物對應的已還原套件、內附字型及專案根目錄的上游文字。清單包含巨集和建置工具。

| 目標 | 程式 bytes | ZIP bytes | 相依套件 | 自動檢查待補文字 |
| --- | ---: | ---: | ---: | ---: |
| Linux x64 | 30,912,312 | 10,708,637 | 288 | 0 |
| Windows GNU x64 | 29,309,424 | 10,507,025 | 204 | 0 |

兩個 ZIP 通過完整性檢查。Linux 解壓後通過獨立 X11 鍵盤操作、排他與重啟驗收。Windows 僅交叉編譯並檢查 PE 的 GUI 子系統與空白 CLR 目錄。在 Linux 以 Cargo 鎖檔列出 macOS arm64 相依時，另有 8 個套件附上上游對 Apple SDK 衍生內容的說明，`dispatch 0.2.0` 只有套件聲明，9 項均保留人工審查。沒有建置 macOS 套件。此處檢查檔案有無與來源一致性，授權義務、簽章與公證仍待處理。

## 開發規模與維護取捨

在 `src` 執行 `node Tooling/Architecture/footprint.mjs`。須先 `dotnet restore Board.slnx` 並備好鎖定的 Cargo 套件。只統計 Git 追蹤的 `.cs`、`.axaml`、`.rs` 非空白實體行，含註解。Rust 行內測試模組、範例與視窗驅動程式計入測試。語言共用的 Node、React、契約、資料、組態及產生檔不計。以下為量測點，後續改動請分開重算。

| 範圍 | .NET 專案／行 | Rust crate／行 |
| --- | ---: | ---: |
| 業務核心、支援、基礎設施及組裝 | 19 / 12,154 | 15 / 9,985 |
| Web API | 1 / 1,094 | 1 / 2,169 |
| 桌面 | 1 / 3,164 | 1 / 8,330 |
| 上述產品合計 | 21 / 16,412 | 17 / 20,484 |
| 領域與程式測試 | 7 / 9,240 | 6 / 5,688 |
| 量測 | 2 / 626 | 1 / 627 |
| 既有 YARP 與工作紀錄用戶端 | 2 / 1,835 | 沿用既有實作 |

NuGet 的 `net10.0` 還原圖與 Cargo 當前主機的正常及建置相依，均以不同套件名加版本去重。API 為 28 / 153，桌面為 39 / 288。包含分析器、程序巨集等建置成本，未把 .NET 共用框架算成 NuGet 套件。兩生態的拆包粒度和標準庫不同，這個數字不能用來推算安全性或交付體積。

| 維護面向 | 觀察與回歸風險 |
| --- | --- |
| 規則和交易 | 兩版都須保留七個擁有者、獨立修訂和同交易回條。Rust 以模組、型別及 port 限縮責任，跨域操作借用同一交易。反序列化歷史快照要另外驗證舊格式和操作範圍。 |
| HTTP 和錯誤 | ASP.NET Core 的路由繫結及 MCP 套件提供很多預設。Rust 額外處理錯誤狀態、JSON、工具描述、授權篩選與兼容行為。每次擴增需兩邊跑相同命令與邊界資料。 |
| UI 和自動化 | 自繪 egui 的選取、樹狀清單、輸入法、多窗與回覆生命週期佔相當篇幅。共用業務驗收仍需搭配 Avalonia、egui、平台輸入三種層級的測試。功能覆蓋與畫面密度有差異，不能用行數估人工時。 |
| 建置及散布 | Rust 桌面需 C 編譯與平台圖形相依，API 可排除 GUI。自含式 .NET 帶執行階段。兩邊都需維護作業系統矩陣、授權、簽章、更新、備份與使用者資料隔離。 |

### 交付版規模與樣本版本

`356162d` 對應本輪最後一份產品原始碼。上述開發規模屬於早期量測，以下在交付前以相同入口 `node Tooling/Architecture/footprint.mjs` 重算。兩個欄位各列專案數與非空白實體行數，未計 JavaScript 驗收程式。自繪控制項、跨平台適配及桌面功能的覆蓋範圍均有差異，行數不能當作開發工時。

| 範圍 | .NET | Rust |
| --- | ---: | ---: |
| 核心、共用支援、資料存取及組裝 | 19 / 12,154 | 15 / 12,323 |
| Web API | 1 / 1,094 | 1 / 2,846 |
| 桌面 | 1 / 3,164 | 1 / 13,907 |
| 上述產品合計 | 21 / 16,412 | 17 / 29,076 |
| 測試 | 7 / 9,240 | 6 / 15,170 |
| 量測 | 2 / 644 | 2 / 1,747 |

Linux 上 NuGet / Cargo 依套件與版本去重後，API 28 / 155，桌面 39 / 291。Release 工作區建置的 Rust API 為 16,365,528 bytes。單獨建置的桌面測試包內執行檔 34,015,680 bytes，Linux x64 ZIP 12,384,147 bytes，授權清單 291 項，自動檢查無待補文字。這次沒有重跑正式計時。先前四輪的原始值對應各節列出的程式快照。

整理提交時逐份核對原始 Git 檔案樹。下列原始檔名或 JSON 中的短碼維持採集時的值，重跑請使用右欄的提交。兩者對應同一份檔案樹。

| 樣本 | 原始標記 | 可從交付分支取得的提交 |
| --- | --- | --- |
| HTTP 配置量 | `56e496d` | `33b10ae` |
| 反覆讀取 | `e5a169f` | `5e74851` |
| 目錄配置量 | `b6d3bc1` / `4faa503` | `ffa0a60` / `d5ba5e8` |
| 桌面排版 | `c7db5c4` / `8d63a0b` | `e5b96ac` / `bc351b5` |

## 大量產品與表單的排版診斷

在 `src/` 執行 `cargo run --locked --release -p desktop-performance --features window --example desktop-layout`。這個 [Rust 專用診斷](../../src/Tests/Performance/Board.Desktop.Performance.Rust/examples/desktop-layout.rs)可在沒有顯示器的主機執行，使用系統暫存區內自建的 SQLite。存入 1,000 個產品，其中第一個有 1,000 張未排期的 Epic。每個項目暖身五次，再保留五十次，結束前重讀全部產品、待辦版本與未決操作。不要與建置或其他量測並行。

- `directory` 直接量 Workspace 目錄查詢，不含結果驗證。
- `backlog`、`calendar` 和 `selection` 分別量 1,280 × 800 點下的待辦清單、排程及新增工作流的來源選擇。待 SQLite 回應後再開始。每次由相同的 egui 入口建立一幀，開啟 AccessKit 並計入曲面細分。計時不含資料建立、繪圖驅動、OS 視窗、驗證或使用者輸入。
- `maxAccessibleNodes` 是單次回覆中節點數的最大值，僅用來確認畫面是否仍在產生視窗以外的控制項。此項未量讀屏品質、操作延遲或 .NET 相對成本。

### 同機交錯四輪

[原始 1,600 筆與執行順序](rust-samples/desktop-layout.json)取自同一台 Debian x86_64 主機，四輪中的奇數輪先跑 `e5b96ac`，偶數輪先跑 `bc351b5`，每次新程序和新資料庫。兩版使用同一份量測程式。下表先在每輪取最近秩分位數，再取四輪的中位數。單位為毫秒，節點為各輪最大值，四輪一致。

| 階段 | 變更前 P50 / P95 / P99 | 變更後 P50 / P95 / P99 | 節點前後 |
| --- | ---: | ---: | ---: |
| 目錄查詢 | 0.735 / 0.875 / 0.975 | 0.747 / 0.870 / 0.992 | 不適用 |
| 待辦畫面（含產品列） | 4.160 / 4.670 / 5.121 | 0.443 / 0.506 / 0.658 | 3,262 → 313 |
| 排程 | 11.126 / 12.026 / 14.957 | 0.305 / 0.375 / 0.417 | 9,088 → 204 |
| 工作流來源選取 | 6.813 / 8.461 / 9.871 | 0.311 / 0.393 / 0.498 | 4,101 → 179 |

變更後產品只建立鄰近可視範圍的控制項，排程和來源選取每頁顯示十列。兩者都要另驗換頁、鍵盤搜尋與跨頁選取。這些數字未反映使用者操作次數的變化。每輪只有 50 次，P99 等於該輪最大值。目錄讀取 P50 略升，不能推論查詢變快。

```bash
# 由 src/ 重現，先建好兩份執行檔，再分別用新的 SQLite 工作區跑八次。
set -eo pipefail
out=$(mktemp -d)
for rev in e5b96ac3fef0a4b8ce9a6f2a99c9a9419796355d bc351b534e5d07dbf7996799dfe16e854484b81f; do
  mkdir "$out/$rev"
  git -C .. archive "$rev" src LICENSE | tar -x -C "$out/$rev"
  (cd "$out/$rev/src" && cargo build --locked --release --target-dir "$out/target" -p desktop-performance --features window --example desktop-layout)
  cp "$out/target/release/examples/desktop-layout" "$out/${rev:0:7}"
done
for round in 1 2 3 4; do
  if (( round % 2 )); then order="e5b96ac bc351b5"; else order="bc351b5 e5b96ac"; fi
  for rev in $order; do "$out/$rev" > "$out/$round-$rev.json"; done
done
```
