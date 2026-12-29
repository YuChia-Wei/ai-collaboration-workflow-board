# 桌面技術候選與 Web API 效能

[選型總覽](rust-desktop.md) · [離線圖集](desktop-atlas.html#A01) · [同程序與跨語言方案 B01–B12](desktop-interop.md) · [現行架構](../board-architecture.md)

**歷史討論。** A01–A04 保留第一輪桌面候選，C01–C03 保留第三輪 Rust Web API 分析。圖中的箭頭沿用當時的畫法，圖旁補充執行與編譯依賴的差別。這些方案沒有通過 Board 的桌面驗收。

最初的問題是如何利用既有 .NET 10 核心，在 Windows 與 macOS 交付原生桌面程式。兩平台都能實機驗證。後續把本機效能與記憶體效率放在優先位置，因而把 **Rust 本機執行、桌面選連遠端 .NET Web API、React 操作同一遠端服務** 放在一起評估。本機資料庫先考慮 SQLite。遠端連線、離線修改遠端資料及雙向同步各有不同的權限與復原條件，須分開決定。

## A01 全 .NET 原生桌面與本機服務

Windows 用 WinUI 3，macOS 用 AppKit。共用 C# 用戶端，桌面、CLI 與 MCP 都經本機服務執行業務規則。此案要管理服務何時啟動、關窗後是否保留，以及如何識別連入的 Agent。

```mermaid
flowchart TB
    W["Windows<br/>C# + WinUI 3"]
    M["macOS<br/>C# + AppKit"]

    W --> C
    M --> C

    C["共用 C# Desktop Client<br/>ViewModel / API Client"]
    C --> H

    CLI["CLI"] --> H
    MCP["AI Agent / MCP"] --> H

    H[".NET 本機服務<br/>ASP.NET Core"]
    H --> A["Application"]
    A --> D["Domain"]
    A --> I["Infrastructure"]

    I --> DB[("SQLite")]
    I --> EXT["GitHub / Azure DevOps"]
```

圖中 Application 到 Infrastructure 表示執行時透過應用層介面呼叫。既有 .NET 各組儲存專案參考自己的應用層，跨組同一筆交易由 [Board/Composition 組裝](README.md#五組儲存專案如何共用交易)。GitHub 與 Azure DevOps 為整合構想。若只需一個桌面程序，可改成 [B01 直接呼叫應用層](desktop-atlas.html#B01)，省去本機 HTTP。

### 當時比較的兩種部署方式

[Web 本機啟動方式](../../../src/README.md)使用三個程序。

```text
YARP Gateway
    ├── React Web
    └── ASP.NET Core API
            └── SQLite
```

第一輪桌面構想把入口收斂到桌面與本機服務。使用者安裝一個產品，啟動後仍可能有兩個程序。

```text
Workflow Board Desktop
    │
    └── Workflow Board Local Service
            ├── Application / Domain
            ├── HTTP API
            ├── MCP Server
            ├── External Integrations
            └── SQLite
```

移除 Web 前端及 Gateway 時，仍要另行承接可信身分、能力檢查與回條查詢。若安裝包內附 [.NET 執行環境](https://learn.microsoft.com/en-us/dotnet/core/deploying/)，須把更新與磁碟成本計入整個產品。

## A02 Rust 原生桌面連 .NET HTTP 服務

Rust 用戶端在兩平台共用 HTTP 契約，能先比較 UI，保留 .NET 資料遷移、交易與回條。主機放在本機時要計入全部程序的資源，改連遠端時則須清楚標示資料來源、身分與連線狀態。

```mermaid
flowchart TB
    W["Windows<br/>Rust + Windows API"]
    M["macOS<br/>Rust + AppKit"]

    W --> C
    M --> C

    C["共用 Rust Desktop Client"]
    C --> API["HTTP / JSON"]

    CLI["CLI"] --> H
    MCP["AI Agent / MCP"] --> H

    API --> H["既有 .NET 本機服務"]
    H --> D["既有 Application / Domain"]
    H --> I["既有 Infrastructure"]
    I --> DB[("SQLite")]
```

原圖只畫本機服務。若此路徑用於遠端模式，斷線後要保留原端點、產品、操作者、操作識別與原始意圖，回到同一權威查回條。切換成本機資料空間不能把未確認的遠端請求送進本機庫。Rust UI 也可透過 [B03–B05 的跨語言方式](desktop-interop.md)在程序內呼叫 .NET。

## A03 全 Rust 核心與多個入口

本機離線可直接由桌面呼叫 Rust 應用層。替換後須以共同案例證明修訂、事件、拒絕、回條及重開復原行為。圖中 CLI 與 MCP 是擴充候選，啟用前要決定跨程序授權和唯一寫入者。

```mermaid
flowchart TB
    UI["Rust Native Desktop UI"]
    CLI["Rust CLI"]
    MCP["Rust MCP Server"]

    UI --> A
    CLI --> A
    MCP --> A

    A["Rust Application"]
    A --> D["Rust Domain"]
    A --> I["Rust Infrastructure"]

    I --> DB[("SQLite")]
    I --> EXT["GitHub / Azure DevOps"]
```

共用同一套程式碼無法保證多個程序都使用同一位寫入者。[桌面開發提案](../../specs/desktop/rust.spec.md)先驗獨立啟動與雙窗改名，保留後續選擇程序內或獨立服務的空間。跨語言重現舊操作時，除了比較回傳值，還須驗證舊回條仍能辨認同一請求。若要接手舊資料庫，另驗序列化格式、型別識別、升降版及故障復原。

## A04 .NET 主體搭配 Rust 專用元件

若量測指出全文搜尋或大量來源檔案處理消耗過高，可先把能獨立比對結果的工作移到 Rust。索引應可重建，失敗時由原持有者保留完整資料，避免為衍生資料新增第二條業務寫入路徑。

```mermaid
flowchart LR
    UI[".NET Desktop"] --> APP[".NET Application"]
    APP --> DB[("SQLite")]
    APP --> R["Rust 元件"]

    R --> A["全文搜尋索引"]
    R --> B["大型檔案處理"]
    R --> C["雜湊與完整性驗證"]
    R --> D["大量來源資料解析"]
```

圖中指向 SQLite 的線省略了儲存介面與實作。可選 C ABI 或獨立程序連接 Rust。比較時要計入跨語言複製、錯誤與資源釋放，或程序啟動、傳輸和復原的成本。

### 為什麼第一輪偏向 .NET

下表保留當時的主觀評分。每項 1 至 5 分，總分為各項分數乘以權重百分數後加總再除以 5。首輪把現有資產與開發效率合計給了 35%，執行效能與資源只有 15%。四案都沒有桌面實測數據，重新核算只確認算術，不能用這個名次替代新優先順序下的驗證。

| 指標 | 權重 | A01 | A02 | A03 | A04 |
| --- | ---: | ---: | ---: | ---: | ---: |
| 既有資產重用 | 20% | 5 | 4 | 2 | 5 |
| 原生桌面體驗 | 20% | 5 | 4 | 4 | 5 |
| 開發效率 | 15% | 5 | 3 | 2 | 4 |
| 執行效能與資源 | 15% | 3 | 3 | 5 | 4 |
| 長期維護 | 10% | 5 | 3 | 3 | 3 |
| 安裝與發行 | 10% | 3 | 3 | 5 | 3 |
| 未來擴充性 | 10% | 5 | 4 | 5 | 5 |
| **重算總分** | **100%** | **90** | **70** | **71** | **86** |

### 桌面控制項的分歧

[原生版邊界](../product-evolution/web-ui.md#留給本機原生版的設計)要求系統視窗、控制項與平台輸入方式。評估時以同一份四層待辦操作為準，檢查展開、同層排序、鍵盤替代拖放、繁中組字、螢幕閱讀器和雙窗焦點。早期提出的萬筆清單是壓力測試構想，正式平台驗收見[桌面測試規格](../../specs/tests/desktop.test-spec.md)。

| 第一輪候選 | 對產品的意義與限制 |
| --- | --- |
| C# [WinUI 3](https://learn.microsoft.com/en-us/windows/apps/develop/ui/controls/tree-view) 與 [.NET for macOS](https://github.com/dotnet/macios) | 可直接使用平台控制項，業務邏輯可共用，畫面與輸入需分平台維護。 |
| [.NET MAUI](https://learn.microsoft.com/en-us/dotnet/maui/what-is-maui?view=net-maui-10.0) 與 [Eto.Forms](https://github.com/picoe/Eto) | 可嘗試共用 UI。MAUI 標準 macOS 路徑為 [Mac Catalyst](https://developer.apple.com/documentation/UIKit/mac-catalyst)，可用的 AppKit API 有限制。當時 [MAUI AppKit 後端](https://learn.microsoft.com/en-us/dotnet/maui/developer-tools/platform-backends/macos?view=net-maui-10.0)列為實驗性質。Eto 需另驗各平台具體控制項。 |
| Rust [windows-rs](https://github.com/microsoft/windows-rs) 與 [objc2-app-kit](https://docs.rs/objc2-app-kit/latest/objc2_app_kit/struct.NSOutlineView.html) | 兩端可直接使用系統 API，開發者要管理平台事件與物件生命週期。[現有提案](rust-desktop.md)另列 Swift／AppKit 呼叫 Rust 核心。 |
| [native-gui](https://docs.rs/native-gui/1.0.0/native_gui/guide/widget_reference/index.html) 與 [Winio](https://docs.rs/crate/winio/0.12.0) | 共用 Rust UI 候選。native-gui 1.0.0 的 Cocoa 樹使用 NSOutlineView，Win32 以縮排資料列呈現，展開事件未納入共用契約。需測試選取、展開與重排能否保留識別。 |
| [Avalonia](https://docs.avaloniaui.net/docs/fundamentals/cross-platform-architecture) 與 [GPUI](https://github.com/zed-industries/zed/tree/main/crates/gpui) | 自繪控制項。若放寬系統控制項要求，再以輸入與可及性結果重評。 |
| [Tauri](https://v2.tauri.app/reference/webview-versions/)、Blazor Hybrid、Electron | 以 WebView 或瀏覽器承載網頁，超出原生版選擇範圍。 |

## C01 Rust HTTP 與 Tokio 排程

第三輪討論 Rust Web API 的可行性。原圖以四個 worker 示意非同步處理。實際上 Tokio 排程可執行的工作，worker 數量與下游種類無固定對應，Tower 也可套在個別路由。

```mermaid
flowchart TB
    HTTP["HTTP Requests"]
    HYPER["Hyper"]
    AXUM["Axum Router"]
    TOWER["Tower Middleware"]

    HTTP --> HYPER
    HYPER --> TOWER
    TOWER --> AXUM

    subgraph Tokio["Tokio Runtime"]
        W1["Worker 1"]
        W2["Worker 2"]
        W3["Worker 3"]
        W4["Worker 4"]
    end

    AXUM --> W1
    AXUM --> W2
    AXUM --> W3
    AXUM --> W4

    W1 --> DB[("Database")]
    W2 --> API["External API"]
    W3 --> CACHE["Redis"]
    W4 --> MQ["Message Broker"]
```

[Axum](https://docs.rs/axum/latest/axum/) 可搭配 Tokio、Hyper、Tower 與 Serde。同步的 SQLite 呼叫可能占住 worker，可評估以 [spawn_blocking](https://docs.rs/tokio/latest/tokio/task/fn.spawn_blocking.html) 或專用執行緒隔離並限制並發。即使省去追蹤式 GC，排程、鎖與資料複製仍可能拉長尾端延遲。

### 兩種記憶體回收方式

保留最初的簡化流程。.NET 物件失去可達的參考後，實際回收時間由 GC 決定。Rust 的資源釋放受所有權與共享參考影響。兩條路徑都不能直接推論程序會立即把記憶體歸還作業系統。

```text
HTTP Request
    ↓
配置 Managed Objects
    ↓
執行業務邏輯
    ↓
物件不再被引用
    ↓
GC 回收
```

```text
HTTP Request
    ↓
建立具有 Ownership 的資料
    ↓
執行業務邏輯
    ↓
Owner 離開生命週期
    ↓
Drop 釋放資源
```

## C02 用 Rust 表達領域與應用邊界

Web API、MCP、CLI 與桌面是用例的不同入口。圖中虛線指向應用層定義的儲存介面，表示可替換的實作。Redis、GitHub 與 PostgreSQL 只是示例，實際仍由各領域決定需要的介面。

```mermaid
flowchart TB
    subgraph Presentation
        API["Axum Web API"]
        MCP["MCP Server"]
        CLI["CLI"]
        DESKTOP["Desktop UI"]
    end

    subgraph Application
        UC["Use Cases"]
        PORT["Repository Traits"]
    end

    subgraph Domain
        AGG["Aggregates"]
        VO["Value Objects"]
        EVENT["Domain Events"]
    end

    subgraph Infrastructure
        SQLITE["SQLite"]
        PG["PostgreSQL"]
        REDIS["Redis"]
        GITHUB["GitHub Adapter"]
    end

    API --> UC
    MCP --> UC
    CLI --> UC
    DESKTOP --> UC

    UC --> AGG
    UC --> PORT
    AGG --> VO
    AGG --> EVENT

    SQLITE -.-> PORT
    PG -.-> PORT
    REDIS -.-> PORT
    GITHUB -.-> PORT
```

Rust 可用 enum 表達互斥狀態、Result 表達可預期的拒絕、trait 表達儲存能力。授權、操作重播與交易完整性仍需獨立案例驗證。第一輪建議以相同 API 比兩套 UI，第三輪則提出用 ProductRegistry 對照兩套後端。這些比較可分開執行，桌面端可直接跑本機用例，不必為測試業務規則先架設 Axum。

### Rust 工作區初稿

這是早期模組分組草圖。實作前須對照現行五組領域與各自的儲存專案，維持各組獨立的修訂、交易責任與回條。

```text
src/
├── Cargo.toml
│
├── product-planning/
│   ├── domain/
│   └── application/
│
├── workflow-collaboration/
│   ├── domain/
│   └── application/
│
├── delivery/
│   ├── domain/
│   └── application/
│
├── infrastructure/
│   ├── sqlite/
│   ├── postgres/
│   └── github/
│
└── presentation/
    ├── web-api/
    ├── desktop/
    ├── cli/
    └── mcp/
```

## C03 當時的 Board 協作命令寫入路徑

此圖記錄 `a6f81bb` 的 `POST /api/local/collaboration/commands` 成功寫入路徑。換掉 HTTP 入口時，後段的摘要、領域規則和交易仍可能占用大部分時間。圖中省略身分檢查、已知回條、衝突與回滾分支。

```mermaid
flowchart TB
    A["YARP Gateway"]
    B["ASP.NET Core"]
    C["讀取 Request Body"]
    D["JSON 格式與重複鍵驗證"]
    E["JSON 解析"]
    F["Canonical JSON / Digest"]
    G["SQLite Transaction"]
    H["讀取 Aggregate"]
    I["Domain Business Rules"]
    J["序列化狀態"]
    K["寫入 Event / Receipt"]
    L["Commit"]

    A --> B --> C --> D --> E --> F
    F --> G --> H --> I --> J --> K --> L
```

當時以假設值說明端到端延遲。若 HTTP 與 JSON 合計占 10 ms 中的 2 ms，將這部分減半，整體只降到 9 ms。要找到實際原因，應分開量新命令、原操作重送及不同工作流並行時的配置、等鎖和交易耗時。[SQLite 同一資料庫同時只有一位寫入者](https://sqlite.org/isolation.html)。後續 Board 已拆分五組 SQLite 專案，現況以[架構圖](../board-architecture.md)與[本機配置量及延遲紀錄](../memory-performance.md)為準。

### 公開測試一　HTTP、JSON 與 SQLite

[原始結果與測法](https://github.com/ismkdc/http-framework-benchmark#results)以 M4 Pro MacBook Pro 上的 Docker 容器分別跑 Axum 0.8.9 與 ASP.NET Core Minimal API 10.0.12。每個容器限 4 CPU、2 GiB。k6 在同機模擬 50 位使用者，每輪 8 秒，取三輪中位數。每格依序列出 **每秒請求數 / P99 毫秒 / 容器記憶體取樣峰值 MiB**。

| 請求 | Rust Axum | ASP.NET Core 10 |
| --- | ---: | ---: |
| 純文字 | 73,838 / 1.13 / 5.2 | 51,877 / 1.93 / 120.2 |
| GET JSON | 74,098 / 1.16 / 6.3 | 51,486 / 1.82 / 39.8 |
| POST JSON | 68,604 / 1.31 / 9.2 | 49,179 / 1.94 / 53.0 |
| SQLite 查一筆 | 53,838 / 1.51 / 12.7 | 42,451 / 2.16 / 61.8 |
| SQLite 連查十筆 | 19,441 / 44.40 / 15.5 | 34,252 / 2.86 / 54.2 |
| 五類等比例混合 | 59,630 / 1.45 / 17.6 | 40,996 / 2.19 / 54.6 |

Axum 的容器記憶體取樣值較低，連查十筆時 ASP.NET Core 的吞吐量與 P99 較好。資料表只有 1,000 筆，能放入快取。兩者分批測量，壓測端也會競用 CPU。容器數據無法直接推估桌面待機、雙窗或整機耗電。

保留原討論的吞吐量示意。單位為每秒請求數，精確數字及尾端延遲以上表為準。

```text
GET JSON

Rust    ██████████████████████████████  74,098
.NET    █████████████████████           51,486

POST JSON

Rust    ████████████████████████████    68,604
.NET    ████████████████████            49,179

SQLite 單筆查詢

Rust    ██████████████████████          53,838
.NET    █████████████████               42,451

SQLite 十筆查詢

Rust    ████████                        19,441
.NET    ██████████████                  34,252

混合流量

Rust    ████████████████████████        59,630
.NET    █████████████████               40,996
```

### 公開測試二　PostgreSQL REST API

[NpgsqlRest 2026 年 11 月測試](https://npgsqlrest.github.io/blog/benchmarks-2026-11/tables.html)在相同 SQL 函式下比較服務。查詢基於 50 萬筆資料，新增測試每次先清空表。下表為 50 位並行使用者時的每秒請求數。

| 操作 | Axum 0.8 | Actix Web 4.20 | .NET 10 搭配 Npgsql |
| --- | ---: | ---: | ---: |
| 主鍵查一筆 | 41,821 | 41,541 | 47,370 |
| 分頁查 20 筆 | 31,642 | 31,039 | 36,363 |
| 新增並回傳一筆 | 32,789 | 31,955 | 27,501 |

兩項查詢由 .NET 領先，新增則由 Axum 領先。這份[測試資料與方法](https://npgsqlrest.github.io/blog/benchmarks-2026-11/data.html)保留了各自的驅動與程式差異。在固定使用者數下，吞吐量也可能受壓測端或請求節奏影響。兩組公開數字只用來挑選值得重現的情境，不能推定改寫 Board 後的速度或記憶體節省比例。

對 Board 的比較要維持相同資料、操作序列和預期結果，分開記錄本機直接呼叫與遠端 HTTP。既有 [Web 量測方法](../../specs/tests/performance.test-spec.md)可提供工作量與正確性對照。桌面另量冷啟動、關窗後常駐、所有必要程序的記憶體、雙窗反應和重開復原，保留測試平台與建置模式。
