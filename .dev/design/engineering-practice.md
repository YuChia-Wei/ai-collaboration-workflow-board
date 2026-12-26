# 從 Board 的產品決策到可驗證的行為

審查一項變更時，可以先問「如果把這條規則寫錯，誰會在哪裡看到不同的結果？」本篇以 Board 的案例說明如何選擇建模、討論和驗證方式。產品規則以[規格索引](../specs/README.md)為準。[內部 MVP 驗收對照](../specs/tests/internal-mvp.md)列出可執行的檢查。下文分析測試能區分哪些結果，執行是否通過仍要查對應版本的實跑紀錄。

## DDD 先找出誰能改變一項事實

### 兩個入口可以改同一個名稱

協作端稱為「專案」，規劃端稱為「產品」。各自保存名稱和修訂能讓兩端獨立開發，但同時改名時，兩邊都可能接受同一份舊資料。依[協作專案範圍](../specs/collaboration/queries/project-registry-and-scope.spec.md)與[產品登錄規格](../specs/local-board.spec.md)，兩端共用產品身分、名稱與修訂，各自保留操作回條。代價是兩個入口都要遵守相同的改名規則，調整時也要跨入口驗證。

[ProjectAndRegistryUseOneProductRevisionAndKeepTheirOwnReceipts](../../src/Tests/WorkflowCollaboration/WorkflowCollaboration.Tests/SqliteCollaborationTests.Projects.cs) 刻意交錯操作。

1. 協作端建立第 1 版，產品登錄端改名為「門診預約」。此時兩端都應讀到第 2 版。
2. 協作端拿第 1 版改名，收到 `revision_conflict`。改用第 2 版送出新操作，產品登錄端讀到第 3 版「時段管理」。
3. 重送原本被拒的操作，仍得到原拒絕回條。產品登錄端也查得到第一次改名的成功回條。

若只測兩端各自能建立和改名，兩份互不相干的資料也能通過。交錯操作才會迫使設計回答「哪個版本有效」和「哪一次請求成功」這兩個問題。

### 同一張卡片可以呈現三種獨立事實

把完成、已交付、已部署串成一條狀態線，列表顯示很簡單，卻無法表達「測試環境有這個版本，院方還沒收到成果」。Board 讓 ProductBacklog 決定工作階段，Delivery 分別記錄交付、部署嘗試與環境觀察。畫面必須組合多份資料，也要說清楚尚缺哪一項證據。詳見[生命週期與部署追溯](../specs/portfolio/backlog/lifecycle-and-delivery.spec.md)。

這兩個案例可用來檢查領域劃分。先找出哪些修改必須互相衝突，哪些事實允許獨立變動，再討論模組與專案檔。名詞數量和畫面數量都無法單獨決定邊界。

## BDD 讓使用者能指出錯誤的推論

沿用交付案例，請負責向院方報告進度的人確認以下情境。

| 時點 | 產品應表達的結果 |
| --- | --- |
| 已知 QA 有一筆成功的 v1 部署嘗試，沒有環境讀回，也沒有交付紀錄 | 目前只能確認嘗試結果 |
| 將「選擇日期」這則使用者故事標成完成 | 工作已結束。交付資料不變，畫面顯示「部署結果待環境讀回」及「尚無已交付成果」 |
| 再補上 QA 觀察到 v1 的紀錄 | 顯示「已部署」，仍顯示「尚無已交付成果」 |

[verifyDeliveryIndependence](../../src/Tests/Acceptance/Board/core.mjs) 在完成故事前後比對整份交付讀取結果，再檢查畫面用語。只比對資料會漏掉畫面自行推論「已部署」的錯誤。只看畫面則可能漏掉背景誤寫。這個情境使用本機寫入的觀察紀錄，無法證明有外部部署、環境探測或院方簽收。

討論時保留會改變判斷的前提、動作與結果。按鈕定位和等待方式留在瀏覽器測試中，改版時便不必重寫業務情境。若角色之間對結果仍有分歧，先補一個能讓雙方得出不同答案的反例。

### 把情境寫進方法

[來源觀察的測試](../../src/Tests/ExternalSources/SourceObservation.Tests/ObservationTests.cs)把「同一編號」和「同一議題」分開。兩個儲存庫各有一筆相同編號，第一次觀察必須保留兩筆。同一儲存庫重複提供時應拒絕，修訂也要維持原值。

```csharp
var issues = GivenSameIssueNumberIn("repo-A", "repo-B");

var observed = WhenObservingBothRepositories(issues);
ThenBothIssuesAreVisibleInPartialCoverage(observed);

var error = WhenRepeatingAnIssueFromOneRepository(observed, "repo-A");
ThenDuplicateIsRejectedWithoutAdvancingRevision(error, observed);
```

建立資料、序列化與例外比對放在步驟內。要驗證不同儲存者共用交易時，另見[協作改名與登錄回復](../../src/Tests/WorkflowCollaboration/WorkflowCollaboration.Tests/SqliteCollaborationTests.Projects.cs)。該案例讓回條寫入失敗，再由登錄入口核對原名與修訂，最後重試同一操作。

## 實例化規格用最少的變化釐清規則

「最多 32 個決策」容易讓人把整份工作、單一任務及查詢頁面混為一談。[工作實體規則](../specs/collaboration/workflow/entity/workflow.spec.md)、[提出決策](../specs/collaboration/workflow/behaviors/open-decision.spec.md)與[處理決策](../specs/collaboration/workflow/behaviors/resolve-decision.spec.md)將上限定在**同一任務目前被多少個不同的待決問題阻擋**。

| 前提與變化 | 可觀察的結果 | 能排除的誤解 |
| --- | --- | --- |
| T1 有 31 個阻擋，再加 1 個，查詢每頁只取 1 筆 | 接受，讀到的 T1 仍列出 32 個阻擋 | 用分頁大小截斷任務的關聯 |
| T1 已有 32 個，再開第 33 個阻擋 | 回覆 `limit_exceeded`。修訂、決策總數與原清單不變，立即重送得到相同拒絕回條 | 只要回傳錯誤，部分寫入也可接受 |
| 第 33 個問題只影響工作結案，之後修訂 T1 要求一併處理它 | 可先開問題，修訂 T1 時才拒絕 | 全部歷史決策共用一個上限，或僅開問題時才檢查 |
| T1 的定義再次列出已經阻擋它的 Q1 | 接受，仍為 32 個 | 同一關聯從兩個方向表達就算兩次 |
| 解決一個問題，再用新操作與最新修訂開問題 | 任務有 32 個阻擋，歷史共 33 個決策 | 必須刪除歷史才能騰出名額 |

表中有兩條獨立路徑。可對照 [SQLite 協作測試](../../src/Tests/WorkflowCollaboration/WorkflowCollaboration.Tests/SqliteCollaborationTests.Decisions.cs) 的 `PendingDecisionLimitPreservesAReadableTaskAndResolutionFreesCapacity` 和 `RevisionCountsEachPendingBlockerOnceAndWaiverFreesItsSlot`。前者從新增與解決切入，後者從修訂、去重和豁免切入。兩者都不能替代「同一個新問題同時阻擋已滿的 T1 和未滿的 T2，兩邊都不能部分更新」的獨立斷言。

單一明確算例可直接寫進規格。例如[衝刺規劃](../specs/portfolio/backlog/native-backlog.spec.md)給定 2026-12-28 起算兩週，含首尾日應於 2027-01-10 結束。[跨年測試](../../src/Tests/ProductPlanning/ProductPlanning.Tests/ProductBacklog/BacklogSprintBoundaryTests.cs)先用這個固定日期核對測試端的計算，再比對實際排程。若測試呼叫產品自己的日期函式產生期望值，少算一天的錯誤會同時出現在兩邊。

## TDD 把能否抓到錯誤和如何提交分開判斷

以[產品改名併發測試](../../src/Tests/ProductPlanning/ProductPlanning.Tests/ProductRegistry/ProductRegistrySqliteTests.cs)的 `Should_allow_exactly_one_winner_when_renaming_concurrently_on_real_sqlite` 為例。四個獨立的服務實例準備就緒後，同時放行四筆基於第 1 版的改名操作。只能有一筆成功，另外三筆應收到第 2 版的 `revision_conflict` 回條。分別測試改名成功和舊版衝突，仍可能漏掉多筆操作同時通過版本檢查的情況。

若採測試先行，先寫下競爭條件與唯一勝者的斷言。記錄修正前實際失敗的原因，例如同一修訂有多筆操作被接受。資料庫建置失敗或測試未被探索，無法支持這個判斷。接著以最小修改讓相同案例通過，重構後再跑相關案例。若原本就通過，可保留有價值的回歸測試，並如實描述當時的結果。一次併發測試通過也無法涵蓋所有執行緒交錯。

本例說明如何設計測試先行的工作，沒有據此推定當初的開發順序。依 [Board 提交規範](../standards/git.md)，ProductRegistry 和 ProductBacklog 可各自將同一行為的實作與測試放進一筆提交，便於審查和回退。若確實先建立可獨立檢查的測試，也可先提交測試並註明預期失敗。提交排列無法證明測試曾因預期原因失敗，也無法證明每個中間版本都跑過驗證。

## 審查驗收證據時，先找出哪裡可能看錯

| 風險 | 有判別力的安排 | 還不能據此主張的事 |
| --- | --- | --- |
| 表單可能把舊草稿套到另一份工作 | [verifySelection](../../src/Tests/Acceptance/WorkRecords/record-forms.mjs) 讓兩份工作同為第 1 版，切換時延遲第二份讀取再回覆 503。確認舊表單消失，重試後只呈現第二份。版本若不同，後端衝突可能掩蓋選錯目標 | [FT-U04](../specs/tests/board-web/browser.test-spec.md#ft-u04) 還涉及舊清單與文件回應晚到。要另行控制回應順序，在新結果顯示後才放行舊回應 |
| 還原看似成功，續寫卻仍依賴原來源 | 依 [FT-X05](../specs/tests/local-records/portability.test-spec.md#ft-x05)，[切換測試](../../src/Tests/Acceptance/WorkRecords/gateway.mjs)在第二個實體資料庫還原，停用原服務並移除原資料庫後，驗證舊憑證被拒及新憑證可續寫 | 同一資料庫換名稱無法證明來源可移除。這個案例也只涵蓋工作紀錄的可攜範圍 |

## 給 Board 與 AICF 的流程取捨建議

| 處理方式 | 建議用在何處 | 判斷理由 |
| --- | --- | --- |
| 保留 | 領域設計指出事實由誰改變、衝突如何判定。規格保留能區分兩種解讀的反例。測試設計交代期望值從哪裡來、在哪裡觀察及尚未證明的部分 | 決策可以被挑戰，驗證可以重做 |
| 簡化 | 預設把短例放在規則旁。多個條件會互相影響才整理成表格。只有需要控制時間、失敗、跨程序或切換環境時才另列詳細驗收步驟 | 產品人員可直接核對規則，工程人員仍能重現複雜情境 |
| 移除 | 從評估清單剔除「每個名詞對應專案」「每套方法各寫一份文件」「每筆功能拆出測試提交」等形式指標 | 這些指標容易機械檢查，卻無法揭露錯誤的產品結論 |

工具適合檢查規格連結、測試位置及執行結果是否可追查。跨領域判斷是否合理、情境能否區分錯誤實作、觀察範圍是否足以支持結論，仍需由審查者結合產品規則確認。這些建議供未來調整工作方式時評估，並未宣稱 AICF 現行版本已有上述要求。
