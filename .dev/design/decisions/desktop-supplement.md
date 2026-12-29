# 本機與遠端架構補圖

[選型總覽](rust-desktop.md) · [離線圖集](desktop-atlas.html#H01) · [共用領域](shared-rust-domain.md)

H01 至 H04 保留資料位置、部署、UX 及離線行為比較，H05 至 H13 收錄共用領域、部署、兩種 AppKit 方案及可省去 Nginx 的架構。這些是歷次評估，後續決定和現行程式分別以選型總覽及產品規格為準。

## H01 桌面依資料位置選擇執行路徑

桌面本機與遠端模式的早期分工。只有開啟遠端空間才走 HTTPS，兩者不自動同步。

```mermaid
flowchart TB
    subgraph Desktop["Desktop"]
        UI["Rust Native UI"]
        MODE{"資料位置"}

        UI --> MODE

        MODE -->|Local| APP["Rust Application"]
        APP --> DOMAIN["Rust Domain"]
        APP --> INFRA["Rust Infrastructure"]
        INFRA --> SQLITE[("SQLite")]

        MODE -->|Remote| CLIENT["Rust HTTP Client"]
    end

    subgraph Web["Web"]
        REACT["React"]
    end

    subgraph Server["Remote Deployment"]
        GW["Gateway / Managed Ingress"]
        API[".NET 10 Web API"]
        NETAPP[".NET Application"]
        NETDOMAIN[".NET Domain"]
        NETINFRA[".NET Infrastructure"]
        DB[("Remote Database")]

        GW --> API
        API --> NETAPP
        NETAPP --> NETDOMAIN
        NETAPP --> NETINFRA
        NETINFRA --> DB
    end

    CLIENT -->|HTTPS| GW
    REACT -->|HTTPS| GW
```

## H02 早期考慮合併反向代理與靜態服務

歷史候選。當時為了減少一個轉送程序，曾評估沿用 Compose 的 Nginx。後續優先避開 Nginx，請以 [G02](desktop-atlas.html#G02) 的分流和信任條件為準。

```mermaid
flowchart LR
    subgraph Current["目前部署"]
        A["Client"] --> B["YARP"]
        B --> C["Nginx / React"]
        B --> D[".NET API"]
    end

    subgraph Proposed["自管 Linux 候選"]
        E["Client"] --> F["Nginx"]
        F --> G["React Assets"]
        F --> H[".NET API"]
    end
```

## H03 同一份操作規格在三種介面呈現

流程、狀態、設計原則及使用情境共同約束三個入口。圖中只展開前兩類連線，完整對照與改名衝突示意見 [D02](desktop-atlas.html#D02)。

```mermaid
flowchart TB
    UX["共同 UX 規格"]

    UX --> FLOW["操作流程"]
    UX --> STATE["畫面狀態與錯誤處理"]
    UX --> DESIGN["色彩、資訊階層、用語"]
    UX --> ACCEPT["共同使用情境與驗收"]

    FLOW --> WEB["React Web"]
    FLOW --> WIN["Rust Windows"]
    FLOW --> MAC["Rust macOS"]

    STATE --> WEB
    STATE --> WIN
    STATE --> MAC

    DESIGN --> WEB
    DESIGN --> WIN
    DESIGN --> MAC
```

## H04 雙實作如何對照結果

原本預計以各自的領域實作執行同一套案例。改為共用 Rust 規則後，仍可用此方法比對兩個主機的交易與回條。

```mermaid
flowchart TB
    SPEC["共同業務規格"]
    CASE["共同測試情境與資料"]
    EXPECT["獨立定義的預期結果"]

    SPEC --> CASE
    SPEC --> EXPECT

    CASE --> RUST["Rust Application / Domain"]
    CASE --> NET[".NET Application / Domain"]

    RUST --> RDB[("SQLite Test DB")]
    NET --> NDB[("API Test DB")]

    RDB --> VERIFY{"行為一致性驗證"}
    NDB --> VERIFY
    EXPECT --> VERIFY

    VERIFY -->|通過| PASS["共同功能驗收"]
    VERIFY -->|失敗| FAIL["修正實作或釐清規格"]
```

## H05 兩個程序各自使用共用領域原始碼

指向共用 Domain 的線表示程式碼重用。桌面與遠端各有自己的執行個體，並依各自的交易與權限操作。

```mermaid
flowchart TB
    subgraph Desktop["Desktop"]
        UI["Rust Native UI"]
        RA["Rust Application"]
        RI["Rust Infrastructure"]
        SQLITE[("SQLite")]

        UI --> RA
        RA --> RI
        RI --> SQLITE
    end

    subgraph Remote["Remote"]
        WEB["React"]
        GW["Gateway"]
        API["ASP.NET Core 10"]
        CA["C# Application"]
        CI["C# Infrastructure"]
        PG[("PostgreSQL")]
        FFI["C# Native Adapter"]

        WEB --> GW
        GW --> API
        API --> CA
        CA --> CI
        CI --> PG
        CA --> FFI
    end

    subgraph Shared["Shared Rust Domain"]
        DOMAIN["Domain Aggregates"]
        VO["Value Objects"]
        RULE["Business Rules"]
        EVENT["Domain Events"]
        POLICY["Domain Policies"]

        DOMAIN --> VO
        DOMAIN --> RULE
        DOMAIN --> EVENT
        DOMAIN --> POLICY
    end

    RA -->|Native Call| DOMAIN
    FFI -->|C ABI| DOMAIN
    UI -->|Remote Mode| GW
```

## H06 由應用層定義判定介面

虛線為介面實作。應用層可以沿用業務詞彙，原生轉接器才負責跨語言資料與記憶體管理。

```mermaid
flowchart TB
    API["ASP.NET Core"]

    subgraph Application["C# Application"]
        UC["RenameProductUseCase"]
        PORT["IProductDecision"]
        REPO["IProductRepository"]
    end

    subgraph Infrastructure["C# Infrastructure"]
        ADAPTER["RustProductDecisionAdapter"]
        DBADAPTER["PostgreSQL Repository"]
    end

    subgraph Native["Rust Native Library"]
        EXPORT["C ABI Exports"]
        DOMAIN["Product Domain"]
    end

    API --> UC
    UC --> PORT
    UC --> REPO

    ADAPTER -.->|implements| PORT
    DBADAPTER -.->|implements| REPO

    ADAPTER -->|FFI| EXPORT
    EXPORT --> DOMAIN

    DBADAPTER --> DB[("PostgreSQL")]
```

早期程式示意只說明呼叫界線。真實用例須依 [S02](desktop-atlas.html#S02) 補上授權、回條、交易及版本保護。

```csharp
public interface IProductDecision
{
    ProductDecision Rename(
        ProductSnapshot current,
        RenameProductCommand command);
}
```

```csharp
var current = await repository.GetAsync(command.ProductId);

var decision = productDecision.Rename(current, command);

if (decision.IsRejected)
    return decision.Error;

await repository.SaveAsync(decision.Product);
```

```rust
impl Product {
    pub fn rename(
        &self,
        name: ProductName,
        expected_revision: u64,
    ) -> Result<Product, DomainError> {
        if self.revision != expected_revision {
            return Err(DomainError::RevisionConflict);
        }

        Ok(Product {
            name,
            revision: self.revision + 1,
            ..self.clone()
        })
    }
}
```

## H07 逐一跨界的成本

此圖為反例。逐屬性或逐規則跨越 ABI，會放大轉換成本，也讓兩端容易改變判定次序。

```mermaid
sequenceDiagram
    participant A as C#35; Application
    participant R as Rust Domain

    A->>R: ValidateName
    R-->>A: Result
    A->>R: ValidateRevision
    R-->>A: Result
    A->>R: ValidateStatus
    R-->>A: Result
    A->>R: ValidatePermission
    R-->>A: Result
    A->>R: ApplyChange
    R-->>A: Result
    A->>R: GetDomainEvents
    R-->>A: Events
```

## H08 以完整業務決策為一次呼叫

成功路徑省略了驗證、重播與失敗分支。若既有入口要求先驗證名稱，保留該步驟。

```mermaid
sequenceDiagram
    participant A as C#35; Application
    participant R as Rust Domain
    participant DB as PostgreSQL

    A->>DB: 取得必要資料與修訂
    DB-->>A: Snapshot

    A->>R: Execute Command + Snapshot

    Note over R: 驗證業務規則
    Note over R: 判定狀態轉換
    Note over R: 產生 Domain Events

    R-->>A: Decision + Changes + Events

    A->>DB: 原子保存狀態、事件與回條
    DB-->>A: Commit
```

以下為 4,096 筆合成資料的每批時間。重現方式及三次程序結果見 [FFI 量測](ffi-probe.md)。

```text
純 C#
███████████████                         3.66 μs

Rust FFI 逐筆
████████████████████████████████████████ 10.17 μs

Rust FFI 整批
█████████                               2.17 μs

Rust FFI 複製後整批
███████████████                         3.91 μs
```

## H09 跨界序列化可能留下哪些副本

各階段的壽命有可能重疊。需量測同時存活量，無法由方塊數推算尖峰。

```mermaid
flowchart TB
    A["C# Aggregate"]
    B["UTF-8 JSON Buffer"]
    C["Rust Aggregate"]
    D["Rust Result Buffer"]
    E["C# Result Object"]

    A --> B
    B --> C
    C --> D
    D --> E
```

### 發行物及儲存初稿

Windows API、Linux 容器、直接連結的桌面及 NuGet 打包方式如下。這些草圖只列關鍵元件，實際發行仍需核對原生相依、平台及 ABI。

```text
WorkflowBoard.WebApi/
├── WorkflowBoard.WebApi.exe
├── WorkflowBoard.Application.dll
├── WorkflowBoard.Infrastructure.dll
├── WorkflowBoard.DomainAdapter.dll
├── board_domain.dll
└── appsettings.json
```

```text
/app/
├── WorkflowBoard.WebApi.dll
├── WorkflowBoard.Application.dll
├── WorkflowBoard.Infrastructure.dll
├── WorkflowBoard.DomainAdapter.dll
├── libboard_domain.so
└── appsettings.json
```

```text
WorkflowBoard.exe
    ├── Native UI
    ├── Rust Application
    ├── Rust Domain
    ├── Rust Infrastructure
    └── SQLite
```

```text
WorkflowBoard.Domain.Native/
├── lib/
│   └── net10.0/
│       └── WorkflowBoard.DomainAdapter.dll
└── runtimes/
    ├── win-x64/native/
    │   └── board_domain.dll
    ├── linux-x64/native/
    │   └── libboard_domain.so
    └── linux-arm64/native/
        └── libboard_domain.so
```

PostgreSQL 早期概念分組如下。單機 SQLite 與遠端 PostgreSQL 的並行差異見 [S03](desktop-atlas.html#S03)。

```text
PostgreSQL
├── Product Planning
│   ├── Products
│   ├── Product Backlogs
│   ├── Backlog Items
│   └── Sprints
│
├── Workflow Collaboration
│   ├── Workflows
│   ├── Workflow Links
│   └── Workflow History
│
├── Delivery
├── Work Records
├── External Sources
│   ├── Relational Metadata
│   └── JSONB Documents
│
└── Operation Receipts
```

曾比較 SQL Server、MongoDB、Neo4j、DuckDB 與 Redis。已有 SQL Server 維運環境時可重評關聯式主庫。文件、圖查詢、單機分析和快取各有適用負載，先證明實際缺口再新增服務。

## H10 Rust 透過 objc2 使用 AppKit

直接連結同程序 Rust 核心。仍需驗證原生物件的生命週期、主執行緒與輸入法。

```mermaid
flowchart TB
    UI["AppKit Native Controls"]
    OBJC["objc2"]
    RUI["Rust Presentation"]
    APP["Rust Application"]
    DOMAIN["Rust Domain"]
    INFRA["Rust Infrastructure"]
    DB[("SQLite")]

    UI --> OBJC
    OBJC --> RUI
    RUI --> APP
    APP --> DOMAIN
    APP --> INFRA
    INFRA --> DB
```

## H11 Swift 操作 AppKit 並連結 Rust

保留相同 AppKit 控制項與 Rust 核心，再比較 Swift 介面的維護成本與資料橋接。沒有相同負載的 Mac 實驗前，不預設速度差距。

```mermaid
flowchart TB
    UI["AppKit Native Controls"]
    SWIFT["Swift Presentation"]
    FFI["C ABI"]
    APP["Rust Application"]
    DOMAIN["Rust Domain"]
    INFRA["Rust Infrastructure"]
    DB[("SQLite")]

    UI --> SWIFT
    SWIFT --> FFI
    FFI --> APP
    APP --> DOMAIN
    APP --> INFRA
    INFRA --> DB
```

## H12 Caddy 提供靜態檔與反向代理

固定分流的自管部署候選。先落實 [G01](desktop-atlas.html#G01) 的入口驗證，再考慮替換既有 YARP。

```mermaid
flowchart TB
    BROWSER["React Browser"]
    DESKTOP["Rust Desktop"]
    AGENT["Authorized MCP Client"]

    BROWSER --> CADDY
    DESKTOP --> CADDY
    AGENT --> CADDY

    CADDY["Caddy"]

    CADDY -->|Static Files| REACT["React Assets"]
    CADDY -->|API / MCP| API["ASP.NET Core 10"]

    API --> APP["C# Application"]
    APP -->|FFI| DOMAIN["Rust Domain"]
    APP --> INFRA["C# Infrastructure"]
    INFRA --> PG[("PostgreSQL")]
```

## H13 單站台由 ASP.NET Core 同時提供靜態檔

適合評估只有一個 API 的部署。圖中的資料庫連線省略儲存介面。此候選不影響離線桌面直接呼叫 .NET 用例。

```mermaid
flowchart TB
    CLIENT["React / Rust Desktop"]
    HOST["ASP.NET Core Host"]

    CLIENT --> HOST

    HOST --> STATIC["React Static Files"]
    HOST --> API["Web API"]
    HOST --> MCP["MCP Endpoint"]

    API --> APP["C# Application"]
    MCP --> APP

    APP -->|FFI| DOMAIN["Rust Domain"]
    APP --> PG[("PostgreSQL")]
```
