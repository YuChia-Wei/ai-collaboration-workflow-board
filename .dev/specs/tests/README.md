# 驗收情境

使用產品可觀察的結果、獨立的預期資料與明確的失敗效果來驗證規格。並行、重啟、斷線與持久化須使用對應的實際執行邊界。

- [跨實作產品登錄](product-registry-conformance.test-spec.md) · 桌面工作區與 Web API 共用的 PR-01～03、入口差異與反例
- [本機服務整合](service-integration.test-spec.md) · 同名產品、雙來源選取、重啟查回與跨入口重送
- [產品與待辦](../local-board.spec.md) · [架構依賴](architecture/dependencies.test-spec.md) · [本機互動效能](performance.test-spec.md)
- [協作命令](collaboration/workflow/commands.test-spec.md) · [不變量](collaboration/workflow/invariants.test-spec.md) · [查詢](collaboration/queries.test-spec.md) · [編碼與協定](collaboration/protocol.test-spec.md)
- [Web 與對話框](board-web/browser.test-spec.md) · [需求與 Sprint](board-web/browser.test-spec.md#ft-u07) · [任務卡](board-web/browser.test-spec.md#ft-u09) · [交付與未關單提醒](board-web/browser.test-spec.md#ft-u11)
- [人工紀錄](board-human/workflow/commands.test-spec.md) · [本機可攜紀錄](local-records/workflow.test-spec.md) · [可攜套件](local-records/portability.test-spec.md) · [ExternalSources 觀察與存檔](source-catalog/catalog.test-spec.md)

[各領域實作與測試對照](internal-mvp.md) · [執行本機驗收](../../../src/README.md)

[Windows 與 macOS 桌面版驗收設計](desktop.test-spec.md)列出目標平台的完整條件。[.NET 桌面測試](../../../src/Tests/Board/WorkflowBoard.Desktop.Tests)已涵蓋部分行為。Rust 桌面與 Web API 各自保留執行結果。


協作情境使用同一測試產品 A、資料空間 local、namespace personal 與 workflow W，使 task、決策及文件的引用帶完整 WorkflowRef。另建產品 B 與同名工作，可核對相同操作 ID 或文件 ID 的範圍隔離。
