# 本機服務整合驗收

## 驗收目標

規劃者用 Board 同時選取原生需求與院方公告。連結時必須採用當下有效的兩個版本。保存後，即使原回覆無法取用、服務重啟、來源再修訂或改走另一個入口，都能辨認原操作和當時的選取。解除連結只影響指定工作流。

依據為[跨範圍行為](../domain-map.md#跨範圍行為)、[工作關聯](../../../src/BC-Contracts/Planning/README.md#來源觀察與工作關聯)、[協作命令接受](../collaboration/workflow/behaviors/command-acceptance.spec.md)及[操作流程 03](../../design/board-journeys.md)。下列三段共享同一段歷史。識別、時間、版本和獨立預期值見[情境資料](../../../src/BC-Contracts/Planning/selection-recovery.json)。

## 執行方式與邊界

在 [src](../../../src/README.md#驗證) 執行。使用網站或 Node 整合入口前，先安裝鎖定套件並建置網站。

| 指令 | 判定範圍 |
| --- | --- |
| `cargo test -p collaboration-tests --test selection` | [Rust 組裝入口](../../../src/Tests/WorkflowCollaboration/WorkflowCollaboration.Tests.Rust/tests/selection.rs)直接核對雙來源、版本、原回條和解除。 |
| `cargo test -p desktop-tests --test selection` | [Rust 桌面 DT-07](../../../src/Tests/Board/WorkflowBoard.Desktop.Tests.Rust/tests/selection.rs)涵蓋待確認、同名產品、人工紀錄及交付隔離。上述兩種 Rust 測試只需 Cargo 與本機建置工具，不啟動 Web 服務。 |
| `node Tests/Acceptance/Board/service-integration.mjs --api <執行檔>` | 以指定後端跑下列全部三段，包含 HTTP、CLI 及 MCP。 |
| `npm run test:integration` | 以 [service-integration.mjs](../../../src/Tests/Acceptance/Board/service-integration.mjs) 依序核對 SI-01、SI-02、SI-03。缺任一項成功輸出或非零結束碼均須查明。 |
| `npm run test:acceptance` | 上述三段及其他[實際入口驗收](internal-mvp.md)，包括瀏覽器、標準輸入輸出與 MCP HTTP。 |
| `npm test` | 先跑方案測試、架構檢查和指定的 Node 測試，再跑全部入口驗收。效能另依[量測規格](performance.test-spec.md)執行。 |

Node 腳本使用本機 Planner，在獨立目錄建立全新 SQLite。依序選用 `BOARD_TEST_SCRATCH`、`BOARD_BROWSER_SCRATCH` 或系統暫存目錄。它啟動真實的 YARP、Web API 和前端，採動態連接埠，經 Gateway 送 HTTP，另以 CLI 子程序呼叫產品群組的 Streamable HTTP MCP。重啟前等待子程序退出，沿用同一個資料檔。結束時關閉服務並移除該次目錄。全程無須既有產品、真實 GitHub 帳號或部署環境。

依[跨實作驗收](../../../src/README.md#跨實作驗收)指定 `--api` 時，第一次啟動與重啟皆使用該後端。保留 YARP、前端、CLI 與 MCP 的相同邊界。桌面只重現共同業務結果的範圍見 [DT-07](desktop.test-spec.md#第二階段與完整產品)。

本例中公告來自固定輸入。預期值由下列業務事實決定，測試不查內部資料表，也不以服務輸出的最新版覆寫預期。兩次讀回完整回條必須一致，包括服務產生的時間和操作目標。

## SI-01

**Given**　兩個產品 A、B 同名。B 已有工作流 `appointments`。A 有一張「週日排班」原生卡、QA 環境及同識別的「人工盤點」紀錄。A 選取第 1 版原生卡和 `clinic/sunday` 的 v1。確認前，公告換成 v2。

**When**　`whenAnnouncementChangesBeforeConfirmation` 以操作 `outdated` 提交過期的雙來源選取。

**Then**　`thenNeitherCardWasLinked` 收到 HTTP 409 與 `pbi_version_conflict`。A 仍有零個工作流，完整規劃讀取與送出前相同。不可只留下有效的原生卡連結。已知拒絕後，採用 v2 屬於新操作。

## SI-02

**Given**　重新選取原生卡第 1 版和「調整門診」v2，使用 `create-appointments` 建立 A 的工作流。B 的工作流和 A 的人工紀錄也使用此操作識別，但各有自己的範圍。

**When**　`whenTheClientReopensWithoutItsCreationReceipt` 在服務回應成功後放棄讀取回條本文。公告再更新到 v3。重啟整組服務後，以完整工作引用及操作識別查詢 `operation.get`，再由 CLI 經 MCP 以原始選取重送。另重送 SI-01 的原拒絕請求。

**Then**　`thenTheOriginalSelectionWasCommittedOnce` 核對 A 的原成功回條和重送結果完全相同，舊拒絕也不改變。只存在一個修訂 1 的工作流和一次建立歷史。關聯保留原生卡第 1 版與「調整門診」v2，現有觀察為 v3。產品、待辦與交付保持送出前的內容。

本例只模擬用戶端未保留回條。要核對實際攔截回覆與畫面復原，執行 [WorkflowCollaboration/browser.mjs](../../../src/Tests/Acceptance/WorkflowCollaboration/browser.mjs) 帶入的 [verifyPlanningLinks](../../../src/Tests/Acceptance/WorkflowCollaboration/planning-browser.mjs)。要驗交易中斷，另見 [MCP 的回條寫入故障案例](../../../src/Tests/Acceptance/Board/mcp-http.mjs)。

## SI-03

**Given**　工作流仍關聯舊版公告。兩個產品和人工紀錄都可依各自範圍查回。

**When**　`whenRemovingBothSavedLinks` 在 CLI 以工作流修訂 1 解除已保存的兩個版本。

**Then**　`thenOnlyTheSelectedWorkflowAdvances` 讀回 A 的工作流修訂 2，已無連結。歷史依序為 `created`、`unlinked`，原建立歷史及回條不變。B 的完整規劃及回條不變。A 的人工紀錄仍為「人工盤點」，原回條可查。其他讀取範圍維持以下修訂。

| 產品登錄 | 待辦 | 行事曆 | 來源觀察 | 交付 | 人工紀錄 |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 1 | 0 | 3 | 1 | 1 |

## 如何辨認測試失效

在隔離副本只把 `expected.recovered.linked[1].source_version` 改為 `v3`，保留輸入順序和服務不變。直接改該字元，避免工具重新序列化時把時間末尾的 `.000Z` 變成 `Z`，造成準備觀察時就收到 400。SI-02 應在比對歷史選取時報出 v2 與 v3 不同。恢復原檔再執行，確認三段均有結果。這個檢查能確認斷言會辨別兩版，無法替代服務端競爭測試。

每次交付另記錄 Git 版本、命令、環境、已執行的案例、失敗及未執行的入口。這組案例不涵蓋整庫遷移、外部平台、線上部署、桌面打包、網路分割或斷電耐久性。
