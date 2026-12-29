# 讓 Rust 桌面與 .NET Web API 共用業務規則

[選型總覽](rust-desktop.md) · [離線圖集](desktop-atlas.html#S01) · [操作與復原](desktop-modes.md) · [本機 FFI 量測](ffi-probe.md) · [Gateway 選擇](gateway-deployment.md)

**優先驗證同一份 Rust 規則原始碼。** 桌面直接呼叫，遠端 .NET Application 經由一個介面取得判定，實作透過 C ABI 呼叫 Rust。兩端各自負責取得可信輸入和落實結果。最值得共用的是會改變業務結果的決策，包括目前分散在不同層的純判斷。效能取決於呼叫粒度和資料轉換。此案尚未改動產品。

## S01 同一份規則，兩個執行位置

虛線表示同一份原始碼的兩種建置結果，實線表示寫入時的呼叫方向。桌面選擇團隊站台時直接呼叫遠端服務，最終判定只屬於遠端。各領域分別維護自己的規則，圖中的函式庫可以一次封裝多個模組。

```mermaid
flowchart TB
    Rules["各領域的 Rust 規則與純決策"] -.->|編入桌面| LocalRules["本機 Rust 規則"]
    Rules -.->|經 C ABI 匯出| Lib["伺服器原生函式庫"]
    UI["原生桌面"] -->|本機| Local["Rust Application"]
    UI -->|遠端 HTTPS| API[".NET Web API"]
    Browser["React"] -->|HTTPS| API
    Local --> LocalRules
    Local --> LStore["本機儲存實作"]
    LStore --> SQLite[("SQLite")]
    API --> App[".NET Application"]
    App -->|決策介面| Adapter[".NET 轉接器"]
    Adapter -->|同程序 FFI| Lib
    App --> Store[".NET 儲存實作"]
    Store --> Pg[("PostgreSQL")]
```

**先找出規則在哪裡。** 以目前的 Board 原始碼為例，將所有 `.Domains` 專案翻譯成 Rust，仍會漏掉後面兩列的判斷。

| 現有位置 | 應共用的判定 | 仍由各執行端負責 |
| --- | --- | --- |
| [Product.ValidateName 與 Rename](../../../src/ProductPlanning/DomainCore/ProductPlanning.Domains/ProductRegistry/Product.cs) | 去除首尾空白、名稱最多 160 個 Unicode 純量、合法改名後的修訂 | 將輸入轉為受限制的資料、顯示錯誤、保存結果 |
| [ProductRegistryService.Decide](../../../src/ProductPlanning/DomainCore/ProductPlanning.Applications/ProductRegistry/ProductRegistryService.cs) | 建立已存在產品、改名時產品不存在、預期修訂不符的錯誤優先次序 | 由可信身分決定可見範圍，取得當下資料、回條及交易 |
| [WorkflowLinks.Select](../../../src/WorkflowCollaboration/DomainCore/WorkflowCollaboration.Applications/WorkflowLinks.cs) 與 [ApplyPlanning](../../../src/WorkflowCollaboration/Infrastructure/WorkflowCollaboration.Sqlite/SqliteCollaboration.Planning.cs) | 重複選取、來源版本衝突、能否解除舊關聯、產生哪些歷史 | 在同一交易讀取並保護來源版本，寫入關聯、歷史與回條 |

例如對不存在的產品以修訂 5 要求改名，應回 `product_not_found`。如果一端先比修訂就會回 `revision_conflict`，即使兩端都已共用名稱驗證，使用者仍會得到不同的復原提示。

**界線建議。** Rust Domain 保留各領域不變條件。用例才有的純判斷可放在同一批發行的 Rust 決策函式，保留原權責。規則接受命令、必要快照、可信能力、已取得的時間或識別，回傳拒絕原因或待寫入的變更與事件。它不載入資料、不自行取時、不直接寫庫，亦不反向呼叫 .NET。實際登入、權限資料、交易、重試、通知和 UI 仍有兩套接法。遠端不接受桌面送來的已授權結論。

.NET Application 定義按業務命名的決策介面。原生函式庫的載入、記憶體與錯誤轉換集中在外層，由組裝入口注入。保留現有單一交易與各領域寫入權。只讀的產品目錄可以直接用查詢模型，涉及可執行動作的判斷再整批呼叫共同規則。

## S02 一次改名如何跨過 FFI

可從[產品登錄交易](../../../src/ProductPlanning/Infrastructure/ProductPlanning.Sqlite/ProductRegistry/SqliteProductRegistry.cs)的決策回呼開始。以下是遠端新操作的建議順序，桌面將 FFI 換成本地函式呼叫、資料庫換成自己的 SQLite。圖中主機包含應用層與儲存轉接器。

```mermaid
sequenceDiagram
    participant A as .NET 主機
    participant R as Rust 規則
    participant DB as PostgreSQL
    A->>A: 驗身分、權限與命令範圍
    A->>R: 按入口契約先驗名稱
    R-->>A: 驗證結果
    A->>DB: 通過才開始交易，辨認原操作
    alt 既有操作
        DB-->>A: 同內容回原回條，異內容拒絕
        A->>DB: 結束交易
    else 新操作
        A->>DB: 讀取並保護當前產品版本
        DB-->>A: 當前快照或不存在
        A->>R: 提交命令與必要快照
        R-->>A: 接受的變更或確定拒絕
        alt 併行條件仍成立
            A->>DB: 依結果一次提交變更與適用回條
        else 併行寫入失敗或已知未提交
            A->>DB: 回滾，重新核對或回報失敗
        end
    end
```

以決策為呼叫單位。現有 `Change` 會在查回條前驗證名稱，另一個 `Register` 入口由外層持有交易和回條。保留各自的驗證順序與操作識別，避免為減少一次呼叫改變錯誤語意。已提交但回覆中斷時，先依原身分查原回條，不能假定回滾或另發新操作。

### 效能取決於資料怎麼傳

在 Windows x64 上用 .NET 10.0.16 呼叫 Rust 1.101.0，對同一批 256 筆固定大小資料檢查修訂及啟用狀態。下表為三個獨立程序之輪次中位數再取中位數。完整方法及三次結果見[量測紀錄](ffi-probe.md)。

| 路徑 | 每批經過時間 | 每批呼叫端受管理配置 |
| --- | ---: | ---: |
| C# 直接計算 | 236.78 ns | 0 B |
| 每筆呼叫 Rust，整批只固定一次記憶體 | 635.60 ns | 0 B |
| Rust 一次借用整批 | 148.95 ns | 0 B |
| 先新建陣列、複製再整批呼叫 | 270.64 ns | 3,096 B |

**這組結果支持減少跨界次數和副本。** 即使整批方案在這個短迴圈較快，一次複製就讓優勢消失。編譯器對迴圈的最佳化也影響數字，不能據此推估真實 API 的吞吐量、延遲或常駐記憶體。未量 JSON、字串、資料庫、網路、完整業務物件或 macOS。

對 Board 更值得注意的是[待辦交易](../../../src/ProductPlanning/Infrastructure/ProductPlanning.Sqlite/ProductBacklog/SqliteProductBacklog.cs)會還原並保存整個 BacklogState。若為了呼叫 Rust 再把整份狀態轉成 JSON，可能同時保留 C# 物件、UTF-8 位元組、Rust 物件和回傳副本，延長交易持鎖時間。先傳足以證明不變條件的資料，例如移動卡片時的父層、祖先、相關同層次序與修訂，實際所需範圍由規則決定。批次回傳變更即可。

### 記憶體、穩定度與部署成本

- **記憶體。** .NET 執行環境仍在。原生程式碼、堆積及轉換尖峰都算進 API 程序。小型固定欄位可用明確寬度與布局。可變長資料優先限長、同步借用，不能讓原生端保留已解除固定的指標。Rust 配置的結果由配對的 Rust 函式釋放，拒絕、取消及轉換失敗也須處理。參考 [.NET 原生互通](https://learn.microsoft.com/en-us/dotnet/standard/native-interop/best-practices)。
- **故障。** 區分業務拒絕、介面版本不符與原生故障。禁止 panic 越過 C ABI。[catch_unwind](https://doc.rust-lang.org/std/panic/fn.catch_unwind.html) 只能處理可展開的 panic。原生崩潰或 abort 可造成整個 API 程序退出。主機重啟後按回條核對。若必須隔離崩潰，才比較獨立服務及其通訊成本。
- **發行。** Rust 桌面直接連結規則 crate。伺服器用 [cdylib](https://doc.rust-lang.org/reference/linkage.html) 配合 .NET 的 `LibraryImport`，一般 .NET 10 Web API 即可。無須 .NET Native AOT、額外 HTTP 服務或線上安裝 Rust 編譯器。每個實際支援的 [RID](https://learn.microsoft.com/en-us/dotnet/core/rid-catalog) 隨包附對應的原生檔及系統相依項，例如 `linux-x64` 的 .so 和 `win-x64` 的 .dll。ARM64、glibc 與 musl 各驗對應產物。[NuGet 的原生資產配置](https://learn.microsoft.com/en-us/nuget/create-packages/native-files-in-net-packages)可把檔案放在 `runtimes/{rid}/native/`。
- **版本。** 啟動時核對 ABI 版本、業務規則版本與已知最小案例。若不符，停止接收流量。API 與原生庫配套部署和退回，另查儲存格式與既有回條相容性。桌面可能晚升級，顯示可用能力並由遠端重新判定，避免靜默改用舊 C# 規則。歷史操作須依原摘要格式識別，不能因 .NET 型別名稱變更導致重送被拒。

**採用條件。** 先在同一 .NET 主機與同一資料庫比較純 C#、Rust FFI，固定資料、權限及命令序列。再改儲存引擎或 Gateway，分開歸因。記錄轉換耗時、每次跨界位元組、交易持鎖時間、P95/P99、受管理配置、原生配置與程序尖峰及穩態記憶體。若規則簡單、變更少、封裝成本高，可保留 C# 與 Rust 雙實作對照。若差異主要來自決策分散，先共用產品登錄，再擴至工作流關聯。

## S03 遠端選 PostgreSQL，離線保留 SQLite

Board 的主要問題是多個人同時操作有修訂、階層、關聯和歷史的工作。遠端優先使用 PostgreSQL，桌面獨立空間使用 SQLite。兩端只共用需要一致的結果與規則，不開同一個資料庫檔案。

```mermaid
flowchart TB
    Command["以兩份來源建立工作流"] --> TX["同一資料庫交易"]
    TX --> Receipt{"有相同範圍的回條？"}
    Receipt -->|有| Replay["核對內容，重播或拒絕"]
    Receipt -->|無| Versions["保護兩份來源版本與目標修訂"]
    Versions --> Check["Rust 判定兩份選取是否有效"]
    Check -->|有效| Save["工作流、關聯、歷史與成功回條"]
    Check -->|過期| Reject["依契約保存拒絕，工作流不變"]
    Save --> Commit["提交後才回覆"]
    Reject --> Commit
```

| 資料 | 建議起點 | 需要避免的問題 |
| --- | --- | --- |
| 產品、待辦、Sprint、工作流與關聯 | 正規化資料表、外鍵、修訂欄位、同層次序。樹用父項識別與[遞迴查詢](https://www.postgresql.org/docs/current/queries-with.html)。 | 相同名稱或相同外部識別不代表同一份資料。可替換的觀察與固定副本分別管理。 |
| 回條、事件與歷史 | 依各契約定義非空範圍鍵與操作識別的[唯一約束](https://www.postgresql.org/docs/current/ddl-constraints.html)。原結果和必要變更同交易落地。 | 操作識別不能一律全站唯一。兩個交易都查無時仍可能競爭，唯一性衝突後須重新辨認同一操作。 |
| 外部來源、延伸欄位與原文 | 可查詢內容選用 [jsonb](https://www.postgresql.org/docs/current/datatype-json.html)。要求逐位元組保留的內容可用 [bytea](https://www.postgresql.org/docs/current/datatype-binary.html)。 | jsonb 不保留重複鍵及原始鍵順序。先依[協作契約](../../../src/BC-Contracts/Collaboration/vectors.json)驗證與規範化。禁止用 jsonb 重新輸出的文字代替原請求摘要。 |

**併行寫入是移植的重點。** [SQLite 的單一寫入者](https://sqlite.org/isolation.html)無法代表遠端的競爭行為。PostgreSQL 預設 Read Committed 下，多次查詢可能看到不同的資料版本。普通改名可用預期修訂作條件更新並核對影響筆數。雙來源選取要在同一交易以一致順序保護會被相關更新者修改的版本列，或針對該操作評估 [Serializable](https://www.postgresql.org/docs/current/transaction-iso.html)。發生 `40001` 時[有限次重跑整筆交易](https://www.postgresql.org/docs/current/mvcc-serialization-failure-handling.html)，重新讀取並交 Rust 判定，保持原命令、操作識別及預期修訂。提交結果未知時先查回條。

**什麼時候考慮其他類型。** 四層需求樹和少數跨工作流關聯先用關聯式資料庫。多跳依賴追蹤成為主要負載，且遞迴查詢與索引仍不達預算時，再比較圖資料庫的唯讀投影。文件內容彈性高可先用 jsonb。全文與模糊搜尋先測 [pg_trgm](https://www.postgresql.org/docs/current/pgtrgm.html)，特別保留繁中短字詞的命中率及延遲。搜尋服務與分析庫都可先從交易主庫重建，避免同一命令同步寫入兩個權威資料庫。若產品規模始終是單人離線使用，直接用 SQLite 即可。

## S04 macOS 用 Swift 還是 Rust 操作 AppKit

兩條路都使用系統控制項以及同一個 Rust 核心。比較 Swift 和 Rust 介面時，固定使用 [NSOutlineView](https://developer.apple.com/documentation/appkit/nsoutlineview)、相同列表更新策略與資料。若改用 SwiftUI 或自繪框架，就另外量測。

```mermaid
flowchart TB
    Views["同一組 AppKit 控制項與工作情境"]
    Views -->|方案一| Obj["Rust 透過 objc2 操作 AppKit"]
    Views -->|方案二| Swift["Swift 操作 AppKit"]
    Swift -->|每頁或每次動作| Bridge["C ABI 連結 Rust staticlib"]
    Obj --> Core["同版 Rust 桌面用例與領域規則"]
    Bridge --> Core
    Core --> DB[("相同 SQLite 測試資料")]
```

Rust 可以用 [objc2-app-kit](https://docs.rs/objc2-app-kit/latest/objc2_app_kit/struct.NSOutlineView.html) 操作原生控制項。Swift 也可透過[匯入 C 函式](https://developer.apple.com/documentation/swift/using-imported-c-functions-in-swift)連結 [Rust 靜態函式庫](https://doc.rust-lang.org/reference/linkage.html#linkstaticlib)。兩種選項都能在同一程序執行。Swift 方案多維護一種語言、橋接標頭與輸出生命週期。Rust 方案需正確管理 Objective-C 物件、委派與主執行緒。

**目前無法給可信的百分比。** 兩者都要付出 AppKit 排版和繪製成本。改用 Swift 的增量來自改變的介面邏輯、跨界與資料轉換，再扣掉原 Rust 介面的相應成本。假設原本一次操作 50 ms，其中可改變的介面邏輯占 5 ms，這一段若增加 20%，整體多 1 ms，另加橋接差額。這只是敏感度試算。前面的 Windows FFI 數字不能代入 Swift。

**效能與記憶體如何判定。** 同一台 MacBook、相同 CPU 架構與系統、最佳化建置、同版核心和相同資料，交替執行並分開冷暖啟動。量啟動到可編輯、萬筆四層樹展開和捲動卡頓、雙窗改名 P95、閒置與峰值 physical footprint、關窗後保留量。使用 [XCTest](https://developer.apple.com/documentation/xctest/xctapplicationlaunchmetric) 搭配 [Instruments](https://developer.apple.com/documentation/xcode/gathering-information-about-memory-use)，另驗繁中組字、焦點、拖曳、VoiceOver 和休眠後復原。

盡量只保存可見資料與穩定識別，按頁或增量傳回變更。避免每個儲存格回呼 Rust，或 Swift 與 Rust 分別常駐完整看板副本。若實測相近，依維護語言數與平台整合成本決定。優先驗 Rust，原生互動缺口或維護成本明顯時再選薄 Swift 介面。
