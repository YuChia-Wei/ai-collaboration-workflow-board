# 工作協作規格索引

先選定[產品和工作範圍](queries/project-registry-and-scope.spec.md)。`UC` 與 `CQ` 分別是業務命令及查詢的編號，`FT` 是驗收情境。[契約範例](../../../src/BC-Contracts/Collaboration/examples.json)依訊息類型編號，順序不同。例如補上計畫為 UC-02，對應的訊息是 C07。樣本的產品和修訂須按使用情境替換。

## 寫入

[工作流聚合](workflow/entity/workflow.spec.md)定義哪些資料要一起變更。每次操作都套用 [OP-01 命令接受規則](workflow/behaviors/command-acceptance.spec.md)和[交易與回條](adapters/command-repository.spec.md)，並依[不變量情境](../tests/collaboration/workflow/invariants.test-spec.md)核對拒絕前後的資料。

| 業務動作 | 命令 | 範例 | 驗收 |
| --- | --- | --- | --- |
| [UC-01 建立工作流](workflow/behaviors/create-workflow.spec.md) | `workflow.create` | C01 | [FT-C01](../tests/collaboration/workflow/commands.test-spec.md#ft-c01) |
| [UC-02 修訂計畫或單獨新增任務](workflow/behaviors/revise-plan.spec.md) | `plan.revise` | C07 | [FT-C02](../tests/collaboration/workflow/commands.test-spec.md#ft-c02) |
| [UC-03 追加文件版本](workflow/behaviors/append-document.spec.md) | `document.append` | C08 | [FT-C03](../tests/collaboration/workflow/commands.test-spec.md#ft-c03) |
| [UC-04 啟動工作流](workflow/behaviors/start-workflow.spec.md) | `workflow.start` | C02 | [FT-C04](../tests/collaboration/workflow/commands.test-spec.md#ft-c04) |
| [UC-05 暫停](workflow/behaviors/pause-workflow.spec.md) | `workflow.pause` | C03 | [FT-C05](../tests/collaboration/workflow/commands.test-spec.md#ft-c05) |
| [UC-06 恢復](workflow/behaviors/resume-workflow.spec.md) | `workflow.resume` | C04 | [FT-C06](../tests/collaboration/workflow/commands.test-spec.md#ft-c06) |
| [UC-07 完成工作流](workflow/behaviors/complete-workflow.spec.md) | `workflow.complete` | C06 | [FT-C07](../tests/collaboration/workflow/commands.test-spec.md#ft-c07) |
| [UC-08 取消工作流](workflow/behaviors/cancel-workflow.spec.md) | `workflow.cancel` | C05 | [FT-C08](../tests/collaboration/workflow/commands.test-spec.md#ft-c08) |
| [UC-09 認領任務](workflow/behaviors/claim-task.spec.md) | `task.claim` | C09 | [FT-C09](../tests/collaboration/workflow/commands.test-spec.md#ft-c09) |
| [UC-10 回報進度](workflow/behaviors/report-task-progress.spec.md) | `task.progress` | C10 | [FT-C10](../tests/collaboration/workflow/commands.test-spec.md#ft-c10) |
| [UC-11 釋出並交接](workflow/behaviors/release-task.spec.md) | `task.release` | C11 | [FT-C11](../tests/collaboration/workflow/commands.test-spec.md#ft-c11) |
| [UC-12 回報阻礙並交接](workflow/behaviors/block-task.spec.md) | `task.block` | C12 | [FT-C12](../tests/collaboration/workflow/commands.test-spec.md#ft-c12) |
| [UC-13 解除阻礙](workflow/behaviors/unblock-task.spec.md) | `task.unblock` | C13 | [FT-C13](../tests/collaboration/workflow/commands.test-spec.md#ft-c13) |
| [UC-14 提交成果](workflow/behaviors/complete-task.spec.md) | `task.complete` | C14 | [FT-C14](../tests/collaboration/workflow/commands.test-spec.md#ft-c14) |
| [UC-15 取消任務](workflow/behaviors/cancel-task.spec.md) | `task.cancel` | C15 | [FT-C15](../tests/collaboration/workflow/commands.test-spec.md#ft-c15) |
| [UC-16 提出待決事項](workflow/behaviors/open-decision.spec.md) | `decision.open` | C16 | [FT-C16](../tests/collaboration/workflow/commands.test-spec.md#ft-c16) |
| [UC-17 記錄決定或豁免](workflow/behaviors/resolve-decision.spec.md) | `decision.resolve` | C17 | [FT-C17](../tests/collaboration/workflow/commands.test-spec.md#ft-c17) |
| [UC-18 保存交接](workflow/behaviors/record-handoff.spec.md) | `handoff.record` | C18 | [FT-C18](../tests/collaboration/workflow/commands.test-spec.md#ft-c18) |
| [UC-19 補充觀察與下一步](workflow/behaviors/append-checkpoint.spec.md) | `checkpoint.append` | C19 | [FT-C19](../tests/collaboration/workflow/commands.test-spec.md#ft-c19) |

## 讀取

依[快照與游標](adapters/query-repository.spec.md)區分工作流修訂、任務定義和文件版次。[工作審閱](adapters/workflow-review.spec.md)將多次讀取組成同一份可核對的資料。

| 使用目的 | 查詢 | 範例 | 驗收 |
| --- | --- | --- | --- |
| [CQ-01 查詢能力](queries/capabilities.spec.md) | `capabilities` | Q01 | [FT-Q01](../tests/collaboration/queries.test-spec.md#ft-q01) |
| [CQ-02 搜尋工作流](queries/find-workflows.spec.md) | `workflow.find` | Q02 | [FT-Q02](../tests/collaboration/queries.test-spec.md#ft-q02) |
| [CQ-03 讀取接手資訊](queries/workflow-context.spec.md) | `workflow.context` | Q03 | [FT-Q03](../tests/collaboration/queries.test-spec.md#ft-q03) |
| [CQ-04 取得後續頁](queries/context-page.spec.md) | `context.page` | Q04 | [FT-Q04](../tests/collaboration/queries.test-spec.md#ft-q04) |
| [CQ-05 讀取任務定義與進度](queries/read-task.spec.md) | `task.read` | Q07 | [FT-Q05](../tests/collaboration/queries.test-spec.md#ft-q05) |
| [CQ-06 讀取決策及判定](queries/read-decision.spec.md) | `decision.read` | Q08 | [FT-Q06](../tests/collaboration/queries.test-spec.md#ft-q06) |
| [CQ-07 讀取指定版次原文](queries/read-document.spec.md) | `document.read` | Q05 | [FT-Q07](../tests/collaboration/queries.test-spec.md#ft-q07) |
| [CQ-08 查回原操作](queries/operation-result.spec.md) | `operation.get` | Q06 | [FT-Q08](../tests/collaboration/queries.test-spec.md#ft-q08) |

## 穿越入口時要再核對的事

- 產品建立、改名、查回條依[產品登錄](../../../src/BC-Contracts/Board/product-registry.md)及[協作入口](../../../src/BC-Contracts/Collaboration/README.md)的對應介面。兩個入口都核對同一個產品修訂。關聯需求的來源選取與解除見[工作關聯](../../../src/BC-Contracts/Planning/README.md)。
- 從 HTTP、CLI 或 MCP 交接時，依[存取與恢復](adapters/clients-and-access.spec.md)及[協定測試](../tests/collaboration/protocol.test-spec.md)核對身分與訊息。正式測試設計另含 [FT-Q09 雙工作階段](../tests/collaboration/queries.test-spec.md#ft-q09)、[FT-Q10 遠端結果未知](../tests/collaboration/queries.test-spec.md#ft-q10)、[FT-Q11 多個外部引用](../tests/collaboration/queries.test-spec.md#ft-q11)。
- [本機執行對照](../tests/internal-mvp.md)說明程式入口能支持的判斷。外部平台上的真實 Agent 工作階段與遠端儲存故障須另取證。
