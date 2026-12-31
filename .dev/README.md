# 開發文件

[開發與設計紀錄規範](standards/development.md) · [Git 提交規範](standards/git.md) · [AICF 與 ArchPrecept 回饋](standards/framework-feedback.md)

[AICF 選配、Python 環境與維護](../FRAMEWORK-INSTALLATION.md) · [歷次安裝與升級紀錄](guides/framework-installation-history.md)

[產品規格索引](specs/README.md) 收錄產品規劃、工作協作、交付、來源閱讀及可攜資料的行為契約。實際測試路徑見 [MVP 驗收對照](specs/tests/internal-mvp.md)。

[本機系統規格](specs/system.spec.md) · [系統說明書](../Docs/system.md) · [七個使用情境](../Docs/scenarios.md) · [服務整合測試](specs/tests/service-integration.test-spec.md)

- [桌面工作區、Azure 移動操作與待驗證項目](guides/sprint-workspace.md)
- [Framework SQLite 唯讀副本、合成練習區與三平台驗收](guides/framework-workspaces.md)
- [.NET 跨平台桌面基礎版](design/desktop-baseline.md) · [自含式封裝](design/desktop-publishing.md) · [桌面效能基準](design/desktop-performance.md)
- [Rust 交付狀態與實機接手](guides/rust-development.md#交付狀態與實機接手) · [Rust 建置及啟動](../src/README.md#rust-對照版) · [Rust Web API 與原生桌面開發交接](guides/rust-development.md) · [受託執行與獨立審閱](guides/desktop-participants.md) · [設計與平台紀錄](design/rust-board.md) · [Windows x64 與 Azure Sprint 驗收](design/rust-windows.md) · [Apple Silicon 桌面驗收](design/rust-macos.md) · [兩套 Release 實測](design/rust-performance.md) · [跨實作共同驗收](specs/tests/product-registry-conformance.test-spec.md)
- [設計討論、候選方案與技術選型](design/decisions/README.md)
- 原生桌面提案 · [Rust 可行性評估](design/decisions/rust-desktop.md) · [離線與遠端、UX 和業務一致性](design/decisions/desktop-modes.md) · [Gateway 選型](design/decisions/gateway-deployment.md) · [離線架構圖集](design/decisions/desktop-atlas.html)
- [Rust 共用業務規則、PostgreSQL 與 macOS](design/decisions/shared-rust-domain.md) · [.NET 呼叫 Rust 的量測](design/decisions/ffi-probe.md)
- [桌面開發規格](specs/desktop/rust.spec.md) · [平台驗收設計](specs/tests/desktop.test-spec.md) · [桌面與 Web API 候選](design/decisions/desktop-options.md) · [跨語言與交易圖](design/decisions/desktop-interop.md)
- [五個領域的分工與 ExternalSources 兩個限界上下文](design/decisions/external-sources.md)
- [架構圖（HTML）](design/board-architecture.html) · [Mermaid 原稿](design/board-architecture.md)
- [七個互動流程（HTML）](design/board-journeys.html) · [時序與分支圖原稿](design/board-journeys.md)
- [.NET 開發與審查](standards/development.md#net-開發與審查) · [架構驗收](specs/tests/architecture/dependencies.test-spec.md) · [建置與測試](../src/README.md#驗證)
- [Web 介面設計與審查](standards/development.md#web-介面設計與審查) · [產品設計與原生版邊界](design/product-evolution/web-ui.md) · [離線互動原型](design/product-evolution/web-ui.html)
- [產品設計](design/product-evolution/README.md)
- [DDD、BDD、TDD 與實例化規格的實作案例](design/engineering-practice.md)
- [Rust 開發與審查](standards/development.md#rust-開發與審查) · [從 Rust 與 .NET 對照留下的開發經驗](design/rust-lessons.md) · [AICF 回饋草案與傳遞方式](standards/framework-feedback.md#rust-對照實作給-aicf-的建議)
- [Stryker.NET 試行紀錄、存活變異與判讀](design/mutation-testing.md)
- [本機互動效能提案](specs/performance.spec.md) · [量測方法](specs/tests/performance.test-spec.md) · [配置量與延遲比較](design/memory-performance.md) · [拆分前後的觀察](design/performance.md)
- [驗收情境](specs/tests/README.md)
- [2026-12-28 本機整合驗收紀錄](guides/local-integration-2026-12-28.md)
- [第一個有界任務](guides/first-task.md)
