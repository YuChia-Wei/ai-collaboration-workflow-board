# 變異測試試行紀錄

2026-12-12 · [重跑方式](../../src/README.md#選用的變異測試) · [測試設計方法](engineering-practice.md) · [驗收對照](../specs/tests/internal-mvp.md)

本輪要確認兩個問題。既有 Sprint 排程測試能否發現只放寬一邊的日期判斷？協作案例若總是授予所有權限，能否發現命令授權被放寬？

只變異 [Sprint.cs](../../src/ProductPlanning/DomainCore/ProductPlanning.Domains/ProductBacklog/Sprint.cs) 和 [CollaborationWorkflow.Rules.cs](../../src/WorkflowCollaboration/DomainCore/WorkflowCollaboration.Domains/CollaborationWorkflow.Rules.cs)。兩個檔案分開執行，同一輪先確認原始測試通過，才解讀變異結果。範圍限於各自的 .NET 測試專案。瀏覽器、CLI、MCP 以及其他測試專案不參與判分。

## 觀察結果

工具為 [Stryker.NET 5.2.0](https://www.nuget.org/packages/dotnet-stryker/5.2.0)。使用 Windows、.NET SDK 11.0.100、net10.0 與兩個平行測試工作階段。分數依[工具定義](https://stryker-mutator.io/docs/mutation-testing-elements/mutant-states-and-metrics/)計算，逾時列入偵測，未覆蓋列入分母。表內另列各種狀態，避免把逾時誤讀成某個斷言抓到錯誤。

| 目標與階段 | 原始測試數 | 偵測 Killed | 存活 | 未覆蓋 | 逾時 | 編譯失敗 | 忽略 | 分數 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Sprint，補測前 `b7d95c1` | 70 | 40 | 9 | 4 | 0 | 2 | 2 | 75.47% |
| Sprint，反向邊界 `db9d9e5` | 72 | 41 | 8 | 4 | 0 | 2 | 2 | 77.36% |
| Sprint，補齊其餘規格邊界 `9116a6c` | 77 | 47 | 6 | 0 | 0 | 2 | 2 | 88.68% |
| 協作規則，補測前的命令案例 | 76 | 78 | 74 | 41 | 1 | 80 | 31 | 40.72% |
| 協作規則，分權案例 `9541eb3` | 79 | 100 | 52 | 41 | 1 | 80 | 31 | 52.06% |
每列從 JSON 報告的目標檔統計。整個程序集可能另有被篩選的檔案或無法編譯的變異，不能把主控台的全專案略過數直接填入此表。補測前在 Git 隔離快照放入相同工具清單與設定。協作前後使用相同的測試專案參考與變異範圍。兩組結果不合併推算整站分數。

## 案例一　從既有 Sprint 往前補排

以下保留試行時的共用待辦修訂。[行事曆分離](product-evolution/native-scrum-backlog.md#sprint-節奏與工作歸屬)後，這兩個案例應核對行事曆修訂，待辦修訂維持原值。表中的分數只涵蓋當時的程式版本。

[規則](../specs/portfolio/backlog/native-backlog.spec.md)要求首尾日都算在期間內。先建立 2026-12-28 至 2027-01-10 的 Sprint，接著改成一週。下列兩列各自依開始日設定正確的起始星期，避免因星期不符而意外通過拒絕測試。

| 補排期間 | 必須觀察到的結果 |
| --- | --- |
| 12 月 21 日至 27 日 | 成功。重開後有兩期，原期間排在後面，待辦修訂為 3。 |
| 12 月 22 日至 28 日 | 衝突 409。重開後只保留原期間，待辦修訂仍為 2。 |

將 `s.StartDate <= end` 變成 `s.StartDate < end` 只會漏掉其中一種相等邊界。既有測試從較晚的日期排入，碰觸的是另一端。原始 70 項規劃測試全部通過時，這個錯誤仍能存活。加入[反向排程測試](../../src/Tests/ProductPlanning/ProductPlanning.Tests/ProductBacklog/BacklogSprintBoundaryTests.cs)後，報告將此變異標為 `Killed`，`killedBy` 指向 `Should_allow_an_earlier_sprint_only_when_it_ends_before_the_existing_start`。

第一輪報告也指出重複識別、名稱與最大日期的缺口。依[待辦契約](../../src/BC-Contracts/Board/product-backlog.md)補上空字串、160 與 161 字的對照。重用識別時特別選不重疊的新一期，防止日期檢查代替身分檢查。另以 9999-12-25 起七天核實最後有效日期仍可用。

最後六個存活變異都把例外訊息換成空字串。已核對拒絕狀態和資料效果，訊息是否必須非空可再按呈現契約審查。此處沒有將它們標記為等價，也沒有要求測試逐字比對文案。

## 案例二　同一個人具備身分，不一定具備權限

原有 [WorkflowScenarios](../../src/Tests/WorkflowCollaboration/WorkflowCollaboration.Tests/WorkflowScenarios.cs) 使用全權限來走完多步操作，能驗證正常歷程。若把命令要求的權限從規劃改成管理，全權限呼叫者仍會成功。這類錯誤在第一輪存活。

- 建立及修訂計畫只授予 read、plan。啟動工作改用 read、manage，認領改用 read、execute。每次用不足的權限嘗試，再以正確權限完成操作，核實拒絕不會提前產生工作或承接。
- 保留相同的有效承接。原承接者若只剩讀取權限，釋出或阻擋都應失敗，原承接仍有效。另一位具有管理權的人能完成操作。釋出回到 pending，阻擋進入 blocked。
- 指定的人符合決策者身分、只有規劃權時仍應被拒絕。授予決策權後才可成功。這與先前檢查「具備決策權但身分不符」的方向互補。

判準來自[命令授權](../specs/collaboration/workflow/behaviors/command-acceptance.spec.md)、[釋出](../specs/collaboration/workflow/behaviors/release-task.spec.md)、[阻擋](../specs/collaboration/workflow/behaviors/block-task.spec.md)及[決策規則](../specs/collaboration/workflow/behaviors/resolve-decision.spec.md)。上述測試直接進入領域命令，無法單獨證明 HTTP 憑證綁定或儲存層隔離。

### 協作結果怎麼讀

比對兩份報告中同位置、同替換內容的變異，共 22 個由存活改為偵測。其中包括把建立工作一律改用管理權、反轉解析決策命令的判斷、把管理者例外條件的 `&&` 換成 `||`，以及移除必要的授權檢查。另將 `result.Count < 32` 改成 `<= 32` 的變異在前後兩輪均由[待決阻擋測試](../../src/Tests/WorkflowCollaboration/WorkflowCollaboration.Tests/SqliteCollaborationTests.Decisions.cs)偵測。

剩餘 52 個存活變異中有 35 個字串變異，涵蓋命令名稱及欄位等，不能一律歸為文案。下次優先檢查任務相依與輸入、修訂上限及取消和解除阻擋的權限。須先確認變異能透過既有契約觸發，以及是否已有其他層級的測試保護。

兩輪同在 `Demand` 內移除拋出例外語句時逾時。無法由逾時推論是哪個斷言偵測到錯誤。規則檔另有 80 個編譯失敗變異，日誌顯示 Stryker 在 `ValidateDag` 遇到編譯問題時撤回了整個方法的變異。這個分數無法證明依賴環檢查有效，仍保留原來的循環計畫拒絕案例。

## 試行中的技術取捨

- **明確指定專案和目標框架。** 共用建置設定提供 net10.0。這台 Windows 主機上的 Stryker 初次經 Visual Studio MSBuild 分析時無法自行辨識 SDK。指定框架後可完成分析。協作測試也要直接參考領域專案，只有間接參考時工具找不到變異目標。
- **先建置，兩個目標依序執行。** 全新目錄未建置時，變異編譯無法解析 ArchPrecept 參考。兩案同時分析也曾刪除共用編譯所需的參考組件。兩個獨立入口都先還原工具並建置。[共用指令](../../src/package.json)循序執行，避免在同一份工作目錄互相影響。
- **分開報告成本。** 此次最終單項 Stryker 執行約 58 秒與 3 分 20 秒，另有工具還原和建置成本。這是在本機觀察到的耗時，沒有推算 CI 預算。工具分析警告、原始測試失敗、變異編譯失敗與存活變異應分別回報。每次都應從 JSON 確認選中的檔案及實際測試數。

## 後續如何選擇測試

1. 先找高風險的相等邊界、拒絕條件、版本或權限。記下允許與拒絕兩種操作，再寫出哪些可觀察狀態不能改變。預期結果來自規格和具體算例。
2. 用相同版本的工具、目標檔和測試邊界比較前後結果。比對變異時使用原運算式、位置、替換方式和偵測到它的測試。變異編號只用來定位當次報告。
3. 分辨真正的判別缺口、無法從公開入口觸發的路徑、等價變異、沒有覆蓋及需要補充的規格。對同一錯誤已有充分保護時，不必為每個變異建立一個測試。
4. 工具遇到無法編譯的變異，可能一併略過同方法的其他變異。逾時或測試主機故障要人工複核。若初始測試沒有執行、目標檔沒有任何變異或選錯程序集，這輪不能作為有效結論。
5. 把單項試行放在有疑慮的改動旁。保留日常測試速度，累積數次穩定結果及成本後再評估排程或門檻。只為提高分數而改動產品、略過檔案或排除所有字串變異都會失去本輪比較基準。

## 給 AICF 的採用依據

[AICF #178](https://github.com/YuChia-Wei/ai-collaboration-framework/issues/178) 已選定 Stryker.NET 的方向，並由下游決定套件、設定與門檻。歷史上另有[變異測試角色](https://github.com/YuChia-Wei/ai-collaboration-framework/blob/5a802e58a1473aae8cd139fcffd45a35587cb26b/.ai/assets/skills/slice-implementer/roles/mutation-testing-sub-agent/sub-agent.yaml)與[舊版 .NET 指引](https://github.com/YuChia-Wei/ai-collaboration-framework/blob/abb1a5b0fdf9476e3f0e098974f29f4c31854b79/src/knowledge/dotnet-backend/standards/coding-standards.md#L87)。[v0.24.2 來源腳本](https://github.com/YuChia-Wei/ai-collaboration-framework/blob/v0.24.2/src/tools/dotnet/check-mutation-coverage.sh)仍可見，Board 安裝的技能及知識沒有啟用它。本輪以 Board 的本機工具清單重現，不繼承舊腳本的分數目標。[AICF #267](https://github.com/YuChia-Wei/ai-collaboration-framework/issues/267) 是針對驗證器的事件衍生錯誤注入，可借用對照方式，不能替代下游業務測試。

對 Framework 而言，最小可重用單位是能被證偽的測試設計。`test-designer` 指出應該抓到的錯誤與獨立預期，實作者在選定範圍執行原版與變異版，審查者核對拒絕效果及存活原因。工具選擇、輸出位置、成本與品質門檻交由下游。先以日期相等的手工變異做跨技術範例，再以 .NET 選配指引說明如何閱讀報告與補測。

這次調查時，[#592](https://github.com/YuChia-Wei/ai-collaboration-framework/issues/592)、[#684](https://github.com/YuChia-Wei/ai-collaboration-framework/issues/684)及 [#685](https://github.com/YuChia-Wei/ai-collaboration-framework/issues/685) 已涵蓋測試邊界、工具選擇和驗收證據。建議等共用契約整合後再核對缺口，避免對同一組技能平行改版。

## 2026-12-24　儲存專案拆分與測試搬移後的複驗

在 `a6f81bb` 上的本機改動，從 `src/` 執行 `npm run test:mutation`。Windows、.NET SDK 11.0.101、net10.0、Stryker.NET 5.2.0、MTP，兩個平行工作階段。數量從各目標檔的 JSON 逐項統計。

| 目標 | 原始測試數 | Killed | 存活 | 未覆蓋 | 逾時 | 編譯失敗 | 執行錯誤 | 忽略 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Sprint 與 SprintCalendar，補第一期前 | 123 | 116 | 22 | 10 | 0 | 8 | 0 | 14 |
| Sprint 與 SprintCalendar，補第一期後 | 124 | 118 | 20 | 10 | 0 | 8 | 0 | 14 |
| CollaborationWorkflow.Rules | 84 | 101 | 53 | 40 | 0 | 82 | 1 | 30 |

[只調整第一期](../../src/Tests/ProductPlanning/ProductPlanning.Tests/ProductBacklog/SprintCalendarTests.cs)把原定 1 月 4 日的第一期提前到 12 月 30 日，單獨改為一週，確認至 1 月 5 日結束、第二期和產品預設不動。原有案例會漏掉把第一期判為不存在，或在第一期也檢查前一期的錯誤。兩個變異的 `killedBy` 都指向這個單元測試。另在隔離副本手動套用第一種錯誤，確認同一案例先失敗，復原後通過。

協作規則移除拋出 `CollaborationFault` 的變異使測試主機停止或無法連線。此筆屬於執行錯誤。工具回退的編譯失敗、未覆蓋與存活項目也都不能算作斷言成功。這輪的規劃範圍含兩個檔案，請與下方 12 月 12 日僅含 Sprint 的資料分開判讀。
