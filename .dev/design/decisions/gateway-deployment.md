# Gateway 隨部署環境選擇

[桌面與遠端模式](desktop-modes.md) · [選型總覽](rust-desktop.md) · [離線圖集](desktop-atlas.html#G01) · [現行架構](../board-architecture.md)

**建議把入口做成可替換的部署選擇。** Rust 桌面離線時直接呼叫本機核心。桌面連遠端與 React 共用同一個 .NET API 入口。既有開發環境保留 YARP 做對照。新部署優先排除 Nginx。第一個自管 Linux 站台建議先驗 Caddy。若已有合適的雲端入口或叢集控制器，優先沿用。這是待驗提案，尚無 Board 在不同代理下的效能或可用性排行。

專案自行維護的應用程式碼以 Rust、.NET 和 React 前端為範圍。現成伺服器可作獨立產品使用，只維護設定、版本和監控。若某案必須長期自行維護另一種語言的外掛或分支，先列出替代做法和代價。Rust 自研也要計入維護反向代理的成本。

## G01 目前的 YARP 做了哪些事

[本機啟動器](../../../src/README.md)管理三個程序。[Compose](../../../container-compose/README.md) 也只把 YARP 發布到本機，Nginx 在內部提供 React 資產。兩者都假設可信的單人環境。最早評估沿用該容器兼任代理，以減少一跳。本輪優先避開 Nginx，以下候選連靜態服務也一併替換。舊環境未改動。

```mermaid
flowchart LR
    Browser["本機瀏覽器"] --> Edge["YARP · 本機入口"]
    Agent["CLI 與 Agent"] --> Edge
    Edge -->|其餘路徑| Web["React 靜態資產"]
    Edge -->|/api/ 與 /mcp| Api["Board Web API"]
    Api --> Modules["應用層與五組 SQLite 實作"]
    Modules --> Data[("同一本機資料庫")]
```

依 [Gateway 組裝](../../../src/Gateway/WorkflowBoard.Gateway/Program.cs)、[API 驗證](../../../src/Board/Presentation/WorkflowBoard.WebApi/Program.cs)與 [MCP 身分規則](../../../src/BC-Contracts/Board/mcp.md)逐項核對。

| 現況 | 變更入口時必須交代 |
| --- | --- |
| 限本機 Host，非容器檢查 loopback。容器由發布埠限制。只接受設定範圍內的 HTTP 上游。 | 遠端需明定對外主機、TLS 終止點與可信上游。公開網域直接套用現行設定會和 Host、Origin 及上游限制衝突。 |
| 對 API 和 MCP 核對送來的 Origin。移除所有 Cookie，只對 Board 保留 Authorization。 | 保留有效來源判定，不把 Agent 憑證送到靜態站。若改 Cookie 登入，另行決定瀏覽器身分與請求防護。只接受[受信任代理提供的轉送資訊](https://learn.microsoft.com/en-us/aspnet/core/host-and-deploy/proxy-load-balancer?view=aspnetcore-10.0)。 |
| 移除外部傳來的 `X-Board-Gateway-Key`，只對 Board 寫入內部憑證，API 再驗證。 | 代管入口若無法安全覆寫內部標頭，需留一層受信任的轉接，或調整 API 驗證已認證的服務身分。直接連入 API 仍須遭拒。 |
| 目前本機 MCP 省略 bearer 可成為 `local-owner`。工具的讀寫都可走 POST。 | 內部憑證只能識別轉送服務。遠端上線前先建立可信使用者與 Agent 身分、撤權及能力檢查。缺少憑證不能取得本機擁有者權限。業務授權留在 API。 |

因此，即使先保留 YARP，也不能把目前的本機設定直接公開。參見 [MCP 傳輸與 Origin 規則](https://modelcontextprotocol.io/specification/2025-11-25/basic/transports)、[MCP 授權](https://modelcontextprotocol.io/specification/2025-11-25/basic/authorization)和 [Board 的身分工作項目](https://github.com/YuChia-Wei/ai-collaboration-workflow-board/issues/14)。

## G02 每種遠端環境選一條主要入口

圖中的四條路線互為候選。部署時先選一個能完成所需責任的入口。若另加一層代理，須能說明新增的信任或路由責任，並計入延遲、記憶體、失敗及維運成本。

```mermaid
flowchart TB
    W["React 瀏覽器"] --> Public["同一站台的 HTTPS 入口"]
    R["Rust 桌面遠端模式"] --> Public
    M["獲授權的遠端 Agent · 選配"] --> Public
    Public --> Pick{"依部署擇一"}
    Pick -->|自管主機| VM["Caddy"]
    Pick -->|現有 .NET 環境| Dot["YARP 或 IIS 直接裝載"]
    Pick -->|Kubernetes| K["Gateway API 控制器"]
    Pick -->|雲端代管| Cloud["平台入口、ALB 或 Application Gateway"]
    VM --> Routes["共同路由與信任要求"]
    Dot --> Routes
    K --> Routes
    Cloud --> Routes
    Routes -->|靜態內容| Assets["React 資產服務"]
    Routes -->|/api/ 或已開放的 /mcp| API[".NET API · 授權與業務規則"]
```

「共同路由與信任要求」代表所有候選都要滿足的驗收條件，無須為此另開程序。若靜態網站使用獨立來源，另驗瀏覽器跨來源、登入與快取。桌面離線資料不經過此圖。

| 部署條件 | 優先驗證 | 哪些情況會改變選擇 |
| --- | --- | --- |
| 純桌面離線 | 不部署 Gateway，Rust 同程序執行。 | 日後需要另外的本機 CLI 或 MCP 才評估 [stdio 與 IPC](desktop-interop.md)。 |
| 目前本機 Web 或既有 .NET 內網服務 | 保留 YARP 基準。已有 C# 轉送邏輯與驗收，適合需要動態路由和身分轉換的環境。 | 內網仍需身分設計。若僅需固定分流，量測能否移除額外程序和一跳。參考 [YARP 轉送轉換](https://learn.microsoft.com/en-us/aspnet/core/fundamentals/servers/yarp/transforms-request?view=aspnetcore-10.0)。 |
| Windows Server 已有 IIS，僅一個 API | 比較 [IIS 程序內裝載 ASP.NET Core](https://learn.microsoft.com/en-us/aspnet/core/host-and-deploy/iis/in-process-hosting?view=aspnetcore-10.0) 與保留 YARP。若允許同站發布，可由 ASP.NET Core 提供 [React 建置後的靜態檔](https://learn.microsoft.com/en-us/aspnet/core/fundamentals/static-files?view=aspnetcore-10.0)。 | 直接裝載需重新設計入口驗證，保留來源和能力檢查。驗證應用程式集區回收時的斷線、重連與回條。若前後端必須獨立發布，保留分流入口。 |
| 單台 Linux VM 或自管 Compose | 先驗 **Caddy 直接服務 React 建置產物，代理 API**。使用[靜態網站與 API 分流](https://caddyserver.com/docs/caddyfile/patterns)、[自動 HTTPS](https://caddyserver.com/docs/automatic-https) 和[反向代理](https://caddyserver.com/docs/caddyfile/directives/reverse_proxy)，原則上只維護設定。 | 若入口信任邏輯仍需 C#，可保留 YARP 並由 .NET 入口提供 React 靜態檔。避免長期疊兩個做相同分流的程序。內網另核對 CA 與信任分發。 |
| Kubernetes 已有入口 | 用符合條件的非 Nginx [Gateway API](https://kubernetes.io/docs/concepts/services-networking/gateway/) 實作和 [HTTPRoute](https://gateway-api.sigs.k8s.io/guides/user-guides/http-routing/) 做分流。缺少實作時評估 Envoy Gateway。 | Gateway API 是規格，須實測控制器對[逾時](https://gateway.envoyproxy.io/docs/tasks/traffic/http-timeouts/)、[後端 TLS](https://gateway.envoyproxy.io/docs/tasks/security/backend-tls/)、憑證更新和滾動切換的支援。若只跑一台主機，不為入口引入叢集。 |
| 代管平台已提供 HTTPS 入口 | 例如 [Azure Container Apps 內建入口](https://learn.microsoft.com/en-us/azure/container-apps/ingress-overview)。只有一個公開服務時，先驗平台直接導入該服務，省下獨立代理。 | 若 React 和 API 各自部署，確認能否同站分流或接受不同來源。再驗冷啟動、串流時限、切版和私有上游。平台能力不足才加一層。 |
| 雲端已有託管負載平衡 | AWS 驗 [ALB 路徑分流](https://docs.aws.amazon.com/elasticloadbalancing/latest/application/rule-condition-types.html)，Azure 驗 [Application Gateway 串流](https://learn.microsoft.com/en-us/azure/application-gateway/use-server-sent-events)。 | 核對長連線、上傳限制、機密標頭、直連隔離、區域故障與每月費用。無法承接現有服務驗證時，先以受限內部 YARP 銜接並計入第二跳。 |
| 已證實有特殊轉送需求 | 自研首選評估 [Rust Pingora](https://github.com/cloudflare/pingora)。它提供反向代理開發框架，仍需交付自己的服務。 | 先重現現成產品無法滿足的連線、資源或轉送條件。若只是額外的 C# 轉換，先量現有 YARP。Rust 團隊須承擔版本更新、健康檢查、重載、排空、回復和故障定位。 |

### 自管站台如何移除 Nginx

1. **先改靜態服務。** 建置 React 後，先由 Caddy 或 ASP.NET Core 提供靜態資產，保留 YARP 進行入口檢查。驗證深層網址、更新後的資產、快取及錯誤頁。開發用的 React 服務仍可獨立啟動。
2. **再決定是否省去 YARP。** 若由 Caddy 成為唯一入口，API 與 MCP 路徑要優先於單頁應用程式的首頁回退，保留查詢參數及正確的 HTTP 錯誤。確認 G01 的來源、標頭、身分與上游隔離全部由新入口或 API 負責。不要把客戶端傳入的內部憑證當成可信資料。
3. **選維護成本較低的配置。** 單站台固定路由優先 Caddy。若只想維運 .NET，也可由 YARP 站台直接提供靜態檔，移除額外靜態容器。若平台已內建分流，先核對底層產品及維運政策，避免無意間重新引入 Nginx。Caddy 作為現成產品使用，不新增自製 Go 外掛。

### 先跑相同流量，再談誰更快

1. **固定比較基準。** 同一 API、身分、資料、TLS、壓縮、連線重用、CPU 和記憶體限制。分兩輪量測「固定上游只換代理」與「實際部署的完整路線」。只在隔離環境量已授權的 API 內部基準。記錄版本、拓撲、暖身、併發、持續時間與每輪結果。禁止用關閉授權來換分數。
2. **分開短請求和串流。** 首頁、搜尋、雙來源建立、重送及競爭改名沿用 [PF-01 至 PF-07](../../specs/performance.spec.md)。另外驗靜態檔、附件上傳、帶 `?group=delivery` 的 MCP、JSON 與 SSE 回覆、慢速讀取、長時間無資料和中途斷線。長串流量第一筆事件抵達時間和事件間隔，不能只看整體完成時間。
3. **看資源與失敗。** 固定請求速率下量 P50、P95、P99、錯誤率、每千次成功操作的 CPU、閒置與峰值記憶體、每條長連線的增量及重連時間。另測飽和吞吐量。代管服務沒有程序記憶體可讀時，列可取得的指標、費用與缺口。既有[合計配置量](../memory-performance.md)不能單獨歸因於 YARP。
4. **刻意打斷操作。** 在上游提交前後分別終止連線，重載設定、換憑證、停一個後端並恢復。驗既有連線能否排空、失敗多久可復原、回條是否仍可查。禁止代理對業務寫入盲目重試。HTTP 逾時只代表未取得結果。用原身分與原操作核對，再依契約決定是否重送。

**串流與逾時要逐跳檢查。** SSE 路徑要驗即時送達，並核對讀取逾時與重試條件。[Caddy](https://caddyserver.com/docs/caddyfile/directives/reverse_proxy#streaming) 對事件流有立即刷新行為。[YARP](https://learn.microsoft.com/en-us/aspnet/core/fundamentals/servers/yarp/http-client-config?view=aspnetcore-10.0) 的活動逾時和 [AWS ALB 閒置逾時](https://docs.aws.amazon.com/elasticloadbalancing/latest/application/edit-load-balancer-attributes.html) 都會影響長連線。實際設定以選定版本和可接受的最長靜默期驗證。

### 替換和退回的條件

先重跑[架構驗收](../../specs/tests/architecture/dependencies.test-spec.md)、[MCP 入口](../../../src/Tests/Acceptance/Board/mcp-http.mjs)及[跨入口回條](../../specs/tests/service-integration.test-spec.md)。確認來源不符被拒、假冒內部憑證無效、靜態站拿不到身分資訊、查詢參數保留、HTTP 503 和 MCP 工具錯誤語意不變。資料庫故障恢復後，原命令最多生效一次。

在隔離資料上重放寫入案例。正式候選先分流唯讀操作，再按使用者群組切換到唯一寫入路徑，禁止向兩條線路複送真實寫入。若授權、回條、串流或排空任一失敗，停止擴大並切回同一資料權威的上一個合格入口，先核對待確認操作。只有通過正確性檢查且在目標環境反覆量到有用改善，或確實降低維護成本，才建議更換。代理冗餘無法自行解決後端單機資料庫的可用性。
