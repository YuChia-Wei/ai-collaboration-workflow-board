# 桌面程式如何沿用 .NET 業務核心

[選型總覽](rust-desktop.md) · [離線圖集](desktop-atlas.html#B01) · [現行架構](../board-architecture.md) · [桌面開發提案](../../specs/desktop/rust.spec.md)

**Rust 畫面可以在同一程序呼叫 C# 的 Application 與 Domain。** 桌面程式可以直接發送用例命令，省下 HTTP 伺服器與本機連接埠。若連資料存取也交給 Rust，先看 B07 至 B09 的交易。一次修改待辦，可能在交易裡多次穿越語言邊界。

以下按原順序保存第二輪討論的 12 張圖。B01 至 B06 比較組裝方式，B07 至 B09 展開同一筆修改，B10 至 B12 處理其他入口。圖中實線主要表示執行期呼叫，虛線 `implements` 表示實作介面。圖上的外部平台及候選元件表示設計範圍，尚無桌面打包或效能驗證。以 Rust 在本機自行執行規則、連線時呼叫遠端 .NET API 的方向，另見[選型總覽](rust-desktop.md)。

## B01 全 .NET 桌面程式在程序內呼叫用例

```mermaid
flowchart TB
    subgraph Process["Workflow Board — Single Process"]
        UI["Presentation<br/>WinUI 3 / AppKit / WinForms"]
        APP["Application<br/>C#"]
        DOMAIN["Domain<br/>C#"]
        PORT["Repository Interfaces<br/>C#"]
        INFRA["Infrastructure<br/>C#"]

        UI --> APP
        APP --> DOMAIN
        APP --> PORT
        INFRA -.->|implements| PORT
        INFRA --> DOMAIN
    end

    INFRA --> DB[("SQLite")]
    INFRA --> EXT["GitHub / Azure DevOps"]
```

以桌面啟動程式組裝 [ProductBacklogService](../../../src/ProductPlanning/DomainCore/ProductPlanning.Applications/ProductBacklog/ProductBacklogService.cs) 與儲存實作，即可直接讀取待辦。Windows 可選 WinUI 3 或 WinForms，macOS 可用 AppKit。省去現有 Web 入口後，仍須由可信的本機入口決定操作者、可執行動作與資料範圍。這是比較程式碼重用成本的基準。

## B02 Rust 負責介面與儲存，C# 保留業務核心

```mermaid
flowchart TB
    subgraph Process["Workflow Board — Single Process"]

        subgraph RustUI["Rust"]
            UI["Presentation<br/>Native Desktop UI"]
        end

        subgraph Dotnet[".NET 10 / C#"]
            APP["Application"]
            DOMAIN["Domain"]
            PORT["Repository Interfaces"]
        end

        subgraph RustInfra["Rust"]
            INFRA["Infrastructure"]
            SQLITE["SQLite Adapter"]
            GIT["Git Integration"]
            FS["File System / Search"]
        end

        UI -->|FFI| APP
        APP --> DOMAIN
        APP --> PORT
        PORT -->|FFI Adapter| INFRA
        INFRA --> SQLITE
        INFRA --> GIT
        INFRA --> FS
    end

    SQLITE --> DB[("SQLite")]
```

```text
Rust → C# → Rust
```

FFI 是跨語言函式呼叫。上下兩次跨界分別處理畫面命令與儲存操作。若只想驗證 Rust 的原生互動，可先保留 C# 儲存實作，讓一筆命令只跨越 UI 與核心之間的邊界。換掉 SQLite 驅動的效益須用相同資料、交易及耐久性設定量測。

## B03 由 .NET 啟動，再載入 Rust 動態函式庫

```mermaid
flowchart TB
    subgraph Process["WorkflowBoard.exe / WorkflowBoard.app"]
        MAIN["C# Main<br/>Composition Root"]
        CLR[".NET Runtime"]
        UI["Rust Native UI<br/>Dynamic Library"]
        APP["C# Application"]
        DOMAIN["C# Domain"]
        ADAPTER["C# Infrastructure Adapter"]
        INFRA["Rust Infrastructure<br/>Dynamic Library"]

        MAIN --> CLR
        MAIN -->|P/Invoke| UI
        UI -->|Callback| APP
        APP --> DOMAIN
        APP --> ADAPTER
        ADAPTER -->|P/Invoke| INFRA
    end

    INFRA --> DB[("SQLite")]
```

.NET 自含式發行可隨包攜帶執行環境，保留 JIT。由 C# 主程式透過 [P/Invoke](https://learn.microsoft.com/en-us/dotnet/standard/native-interop/pinvoke) 呼叫 [Rust cdylib](https://doc.rust-lang.org/reference/linkage.html#linkcdylib)，Windows 使用 `.dll`，macOS 使用 `.dylib`。圖中的 CLR 表示由 .NET 主機準備好的執行環境，進入 `Main` 時已可執行 C#。

先確認 UI 框架能從函式庫啟動，並在 macOS [主執行緒處理 AppKit 事件](https://developer.apple.com/library/archive/documentation/Cocoa/Conceptual/Multithreading/ThreadSafetySummary/ThreadSafetySummary.html)。關窗時須停止新回呼、處理未完成工作，再釋放回呼與視窗資源。若混合版的首要目標是保留現有 .NET 行為，這條路可先避開 AOT 移植工作。

### 自含式安裝包的目錄示意

Windows 與 macOS 原始草圖只列主要元件。實際目錄還需依平台驗證函式庫載入位置、簽章與相依檔。

```text
WorkflowBoard/
├── WorkflowBoard.exe
├── Board.Application.dll
├── Board.Domain.dll
├── Board.NativeBridge.dll
├── board_ui.dll
├── board_infrastructure.dll
└── .NET Runtime 相關檔案
```

```text
WorkflowBoard.app/
└── Contents/
    ├── MacOS/
    │   └── WorkflowBoard
    ├── Frameworks/
    │   ├── libboard_ui.dylib
    │   └── libboard_infrastructure.dylib
    └── Resources/
```

## B04 Rust 主程式載入 .NET Native AOT 函式庫

```mermaid
flowchart TB
    subgraph Process["WorkflowBoard — Native Process"]
        MAIN["Rust main()"]
        UI["Rust Presentation"]
        INFRA["Rust Infrastructure"]

        subgraph NativeLibrary["Board.Core.dll / libboard_core.dylib"]
            BRIDGE["C ABI Exports"]
            APP["C# Application"]
            DOMAIN["C# Domain"]

            BRIDGE --> APP
            APP --> DOMAIN
        end

        MAIN --> UI
        MAIN --> INFRA
        UI -->|FFI| BRIDGE
        APP -->|Callback / FFI| INFRA
    end

    INFRA --> DB[("SQLite")]
```

由 Rust 管理視窗與生命週期，另建 C# 轉接組件，透過 `UnmanagedCallersOnly` 與具名 `EntryPoint` 匯出可由 C ABI 呼叫的方法。ABI 約定函式參數、回傳值及二進位布局。[Native AOT 函式庫](https://learn.microsoft.com/en-us/dotnet/core/deploying/native-aot/libraries)可自含執行所需元件，仍有受管理記憶體與 GC。要核對[匯出限制](https://learn.microsoft.com/en-us/dotnet/core/deploying/native-aot/interop)、裁剪、反射、JSON 序列化與 SQLite 原生依賴，分平台實際打包。

### 橋接組件與最小發行示意

第一張只列出橋接組件的邏輯依賴。第二張示意 Rust 主程式載入 AOT 函式庫，並未保證整個安裝包只有兩個檔案。

```text
Board.NativeBridge
    ├── Application
    └── Domain
```

```text
WorkflowBoard/
├── WorkflowBoard.exe       ← Rust
└── Board.Core.dll          ← C# Native AOT
```

## B05 Rust 主程式透過 hostfxr 載入 .NET

```mermaid
flowchart TB
    subgraph Process["Single Process"]
        RUST["Rust Main"]
        UI["Rust Native UI"]
        HOST["nethost / hostfxr"]
        CLR[".NET Runtime"]
        APP["C# Application"]
        DOMAIN["C# Domain"]
        INFRA["Rust Infrastructure"]

        RUST --> UI
        RUST --> HOST
        HOST --> CLR
        CLR --> APP
        APP --> DOMAIN
        APP -->|FFI| INFRA
    end
```

Rust 透過 `nethost` 找到 `hostfxr`，載入 .NET 後取得指向受管理方法的函式指標。這條路可保留 JIT，但 [Microsoft 的原生主機 API](https://learn.microsoft.com/en-us/dotnet/core/tutorials/netcore-hosting)只支援依賴已安裝框架的部署。若安裝時要求免備 .NET，優先比較 B03 和 B04。

| 封裝問題 | 判準 |
| --- | --- |
| 是否單一程序？ | 桌面 UI 與核心是否在同一個程序內呼叫。B01 至 B05 都可以。 |
| 是否自含？ | 使用者是否要另裝相容的執行環境。B05 需要額外處理。 |
| 是否單一檔案？ | 原生函式庫可能另行散布或在啟動時解開。要以各平台的實際發行物確認。[.NET 單檔發行](https://learn.microsoft.com/en-us/dotnet/core/deploying/single-file/overview) |

## B06 如何讓 Rust 接手 IProductBacklog

```mermaid
flowchart TB
    APP["ProductBacklogService<br/>C# Application"]
    PORT["IProductBacklog<br/>C# Interface"]
    ADAPTER["RustProductBacklogAdapter<br/>C#"]
    FFI["C ABI"]
    REPO["ProductBacklogRepository<br/>Rust"]
    DB[("SQLite")]

    APP --> PORT
    ADAPTER -.->|implements| PORT
    ADAPTER --> FFI
    FFI --> REPO
    REPO --> DB
```

[IProductBacklog](../../../src/ProductPlanning/DomainCore/ProductPlanning.Applications/ProductBacklog/IProductBacklog.cs) 定義 `Get`、`FindReceipt` 與 `Execute`。C# Adapter 實作該介面，再把呼叫轉成 Rust 可接收的資料。保留原介面時，轉接層負責把回傳資料還原成 .NET 型別。

| 跨語言交換內容 | 候選方式與代價 |
| --- | --- |
| 固定欄位、狀態碼 | C ABI 純量或固定布局結構。約定欄寬、對齊及版本。 |
| 命令、查詢與複雜結果 | UTF-8 JSON 緩衝區加長度，可重用契約向量。若量到序列化瓶頸，再比較 Protobuf。 |
| 交易、工作階段 | 以不透明控制代碼引用，由建立端管理有效期、限定使用範圍並驗證失效狀態。 |
| 大量原始文件 | 共用或借用緩衝區須界定可讀期限。由配置端提供配對的釋放操作。 |

不把 CLR 物件、Rust 內部布局、panic 或例外傳過 ABI。錯誤需轉成可判讀結果，區分已拒絕、可重試及尚未確認。詳見[語言邊界](../../specs/desktop/rust.spec.md#語言邊界)。

例如 Rust 送入 UTF-8 請求時，C# 僅在借用期間讀取資料。若要交給非同步工作，先複製到接收端擁有的記憶體。

```text
Rust Vec<u8>
    ↓
FFI (pointer + length)
    ↓
C# ReadOnlySpan<byte>
    ↓
Application Service
```

## B07 一次 .NET 待辦修改的交易

```mermaid
sequenceDiagram
    participant A as Application
    participant I as Infrastructure
    participant DB as SQLite
    participant D as Domain

    A->>I: Execute(operation)
    I->>DB: Begin Transaction
    I->>DB: 查詢既有操作回條
    I->>DB: 讀取 Backlog
    I->>D: backlog.Apply(...)
    D-->>I: 新的 Backlog
    I->>DB: 儲存 Backlog
    I->>DB: 儲存操作回條
    I->>DB: Commit
    I-->>A: 回傳結果
```

本圖保留當時的新操作成功路徑。現行 [SqliteProductBacklog](../../../src/ProductPlanning/Infrastructure/ProductPlanning.Sqlite/ProductBacklog/SqliteProductBacklog.cs) 由 ProductPlanning 持有。若已找到同一操作的相符回條，就直接回復原結果。新操作才在交易中執行 `backlog.Apply`。若領域確定拒絕，保留拒絕結果而不推進修訂。回條寫入失敗時，原本的待辦修改也不能提交。

## B08 Rust 儲存在交易中回呼 C# Domain

```mermaid
sequenceDiagram
    participant UI as Rust UI
    participant A as C#35; Application
    participant I as Rust Infrastructure
    participant D as C#35; Domain
    participant DB as SQLite

    UI->>A: FFI 呼叫 Application
    A->>I: FFI 呼叫 Repository
    I->>DB: Begin Transaction
    I->>DB: Read Aggregate
    I->>D: FFI 回呼 Domain.Apply
    D-->>I: 回傳新狀態
    I->>DB: Save + Receipt
    I->>DB: Commit
    I-->>A: FFI 回傳結果
    A-->>UI: FFI 回傳結果
```

沿用 B07 的責任分配會讓 Rust 在持有交易時回呼 C#。圖上省略了授權與回條查詢，實作仍須在套用新意圖前查核。需要驗證重入、失敗回滾、原生緩衝區釋放，以及已提交卻未能回覆 UI 的復原。若跨界往返拉長持鎖時間，就比較 B09。

## B09 C# 安排交易順序，Rust 管理實際資料存取

```mermaid
flowchart TB
    UI["Rust Presentation"]

    subgraph Dotnet["C#"]
        APP["Application Service"]
        DOMAIN["Domain Aggregate"]
        UOW["Transaction Coordinator"]
        PORT["Persistence Ports"]
        BRIDGE["Native Adapter"]
    end

    subgraph Rust["Rust Infrastructure"]
        TX["Transaction"]
        REPO["Repository"]
        DRIVER["SQLite Driver"]
    end

    UI -->|FFI| APP
    APP --> DOMAIN
    APP --> UOW
    UOW --> PORT
    BRIDGE -.->|implements| PORT
    BRIDGE -->|FFI| TX
    TX --> REPO
    REPO --> DRIVER
    DRIVER --> DB[("SQLite")]
```

C# 以同一個交易控制代碼查回條、載入快照、執行領域規則，再要求 Rust 一起保存新狀態與回條。若要保持 Application 原樣，編排可留在 B06 的 C# Adapter。若移到應用層，須另外檢視現有介面及依賴方向。跨組寫入依[五組儲存共用交易的決策](README.md#五組儲存專案如何共用交易)核對，不能讓各組自行提交。

舊待辦回條的請求摘要包含 .NET 變更型別名稱與序列化結果。若新版本宣稱能接手，應以舊資料重開後原樣重送、改內容重送及中斷回復分別驗證。可攜[協作編碼向量](../../../src/BC-Contracts/Collaboration/vectors.json)只涵蓋其所屬契約，不能據此推論整個 SQLite 檔案可互換。

下列是可供橋接的儲存操作清單。執行時先查回條，成功提交與失敗回滾只選其一。

```text
begin_transaction()
load_backlog()
find_receipt()
save_backlog()
save_receipt()
commit()
rollback()
```

## B10 Agent 以 MCP stdio 啟動子程序

```mermaid
flowchart LR
    AGENT["AI Agent"] -->|stdio| MCP["Board MCP Host"]
    MCP --> APP["Application"]
    UI["Desktop UI"] --> APP
    APP --> DB[("SQLite")]
```

原圖的 Application 表示可共用的程式碼，通往 SQLite 的線省略儲存介面。MCP 子程序與桌面主程序有各自的記憶體。若兩者並行，須像 B11 那樣把命令送到同一位寫入者，避免各自開啟桌面資料庫。現行 [Board MCP](../../../src/BC-Contracts/Board/mcp.md) 的 stdio 用戶端路徑仍依賴既有服務。桌面首階段尚未納入 MCP。

## B11 桌面程式透過本機 IPC 服務外部用戶端

```mermaid
flowchart LR
    CLI["CLI"]
    MCP["MCP stdio"]
    UI["Desktop UI"]

    CLI --> IPC["Named Pipe / Unix Domain Socket"]
    MCP --> IPC

    subgraph Desktop["Workflow Board Process"]
        IPC --> APP["Application"]
        UI --> APP
        APP --> DOMAIN["Domain"]
        APP --> INFRA["Infrastructure"]
    end

    INFRA --> DB[("SQLite")]
```

圖中的桌面 UI 直接呼叫同程序的應用層，外部用戶端才走程序間通訊。可比較 Windows 具名管線與 macOS Unix domain socket。若需要關窗後繼續工作，要明定使用者如何辨認背景執行、授權對端、停止程序及重連後查回原操作。當 UI 可完全退出而 Agent 還需工作，再重評獨立服務。

## B12 各入口沿用同一份 .NET 業務核心

```mermaid
flowchart TB
    WEB["Web<br/>React"]
    API["ASP.NET Core"]
    WIN["Windows Desktop"]
    MAC["macOS Desktop"]
    RUST["Rust Desktop"]
    CLI["CLI"]
    MCP["MCP"]

    WEB --> API
    API --> CORE
    WIN --> CORE
    MAC --> CORE
    RUST -->|FFI| CORE
    CLI --> CORE
    MCP --> CORE

    CORE["Shared .NET Application"]
    CORE --> DOMAIN["Shared .NET Domain"]
    CORE --> PORT["Infrastructure Ports"]

    PORT --> SQLITE["SQLite"]
    PORT --> RUSTINFRA["Rust Native Adapters"]
    PORT --> REMOTE["Remote Adapters"]
```

這張圖總結當時想沿用 **同一份 C# 程式碼** 的選項。各發行版本可選自己的入口和配接器，最後三條線表示執行期選用的實作。若本機記憶體預算與冷啟動量測支持純 Rust 核心，則改以[共同情境與平台驗收](../../specs/tests/desktop.test-spec.md)維持與遠端 .NET 相同的業務結果。只有實際交付跨語言版本、通過相容性及資源量測後，才有依據比較維護兩份實作和保留 FFI 的成本。

### 三種自含式桌面組合

**全部由 .NET 處理。** 直接在桌面程序內組裝用例和儲存實作。

```text
Presentation       C# / WinUI 3 / AppKit
Application        C#
Domain             C#
Infrastructure     C#
Database           SQLite
Deployment         Self-contained Desktop
Communication      In-process
```

**只將 UI 改為 Rust。** 交易期間不必回呼另一種語言，適合先比較介面成本。

```text
Presentation       Rust
Native Bridge      C ABI
Application        C#
Domain             C#
Infrastructure     C#
Database           SQLite
Deployment         Self-contained Desktop
Communication      In-process FFI
```

```text
Rust Presentation
        ↕
       FFI
        ↕
.NET Application
.NET Domain
.NET Infrastructure
```

**UI 和儲存都改為 Rust。** 需處理第二個跨語言邊界及 B08、B09 的交易取捨。

```text
Presentation       Rust
Native Bridge      C ABI
Application        C#
Domain             C#
Persistence Bridge C ABI
Infrastructure     Rust
Database           SQLite
Deployment         Self-contained Desktop
Communication      In-process FFI
```
