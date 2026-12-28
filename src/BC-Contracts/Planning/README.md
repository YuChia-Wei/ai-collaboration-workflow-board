# 產品總覽、工作關聯與交付

此契約定義 .NET Board 的規劃讀取、工作關聯、交付與環境操作。產品登錄、產品待辦、Sprint 與狀態流程的操作見 [Board](../Board/README.md)。

外部需求的 `catalog` 由 ExternalSources 的 SourceObservation 管理，工作流擁有選取快照與關聯歷史。SourceArchive 的[工作副本](../SourceReplica/README.md)另有範圍、修訂及操作回條。兩邊的識別與修訂不可混用。

## 產品總覽

在授權的產品範圍組合目錄、原生待辦、生命週期、交付、外部 catalog 與各 workflow。每份完整 WorkflowRef 在產品中只出現一次，沒有 PBI 的工作也計入總數。摘要的 workflow_count 包含所有狀態，活動卡只取 active，呈現名稱、來源、狀態、更新時間、關聯 PBI 數、受阻任務及待決事項；另帶 can_plan 與 catalog 的 coverage、observed_at、revision。

- `catalog` 保存 revision、coverage、observed_at、pbis。首次未載入的 revision 為 0，coverage 為 unknown，時間為 null。complete 且空陣列表示已觀察到零筆。partial 表示僅取得部分項目，stale 表示展示先前取得的觀察。
- 外部 PBI 在指定產品用 `repository_id`、`issue_id` 定位，另保存顯示用的 number、title、source_version、observed_at、issue_state（open／closed）與可空的 project_status。ID 與版本是來源提供的不透明字串。

- workflow 的 status、updated_at、pending_decisions、blocked_tasks 取自原生工作狀態。evidence、checkpoints、latest_handoff 保留原生欄位；最後一筆交接的下一步為 `latest_handoff.handoff.next_step`。workflow 狀態只表示已記錄的生命週期。
- `workflows[].pbis` 保存目前關聯所選取的版本。由外部卡的 repository_id 和 issue_id、或原生卡的 native 來源和 item_id 均可查回支援它的 workflow。`history[]` 依 revision 排序，每一筆帶 action（created／linked／unlinked）、at、pbis。既有 workflow 的原始外部引用可從建立歷史的 external_work_refs 查回，任意文字引用不會自動比對成產品卡。

## 來源觀察與工作關聯

寫入前服務重新檢查 read 與 plan，以及產品範圍。意圖帶 operation_id 與正確的預期修訂。

| 操作 | 輸入 | 結果 |
| --- | --- | --- |
| catalog.replace | catalog（coverage、observed_at、pbis） | 保存整份提供的觀察，expected_revision 指 catalog revision。維護者或受控來源負責傳入正確的涵蓋範圍與觀察時間。 |
| workflow.create | workflow_id、title、goal、pbis | expected_revision 為 0；一次建立原生協作 workflow、建立事件與所選 PBI 的來源快照。pbis 可空。goal 成為初始工作範圍；skill.id 的 unassigned 表示尚未指定。 |
| workflow.link | workflow_id、pbis | 加入至少一筆同產品的原生或外部 PBI，保留建立時範圍。 |
| workflow.unlink | workflow_id、pbis | 移除已連結的指定版本，來源卡後來移除或改版也能解除舊連結。 |

三個 workflow 命令的 pbis 陣列可包含兩類選取。外部項目沿用 `{repository_id,issue_id,source_version}`，原生項目用 `{source:"native",item_id,source_version}`。建立與補連依選取複製來源快照。既有 catalog 選取的初始引用仍標為 `board-catalog`。解除依工作上已保存的連結版本。補連與解除使用 workflow revision，連結歷史、工作版本、原生事件與回條同時提交。之後的原生協作命令沿同一份 revision 接續。

建立或補連時在同一產品核對所選版本。原生卡被並行修訂時，選取必須在工作提交時仍有效。過期選取回 pbi_version_conflict，整筆建立或補連失敗。原樣重送按已保存的回條處理。解除使用工作上保存的關聯版本，即使來源項目之後改名或移除也可解除。已確定拒絕後，如要採用新的版本，須重新讀取並送新的操作。

[雙來源選取範例](selection-recovery.json)保存兩個產品、三版外部公告和各階段預期結果。輸入的 `observation.versions` 表示依序提供的三份觀察，每次僅提交其中一版。`expected` 供[整合案例 SI-01 至 SI-03](../../../.dev/specs/tests/service-integration.test-spec.md)核對，傳送時只組合該操作需要的欄位。

## 交付與環境

完整查詢回傳 `delivery:{revision,policy,environments,handoffs,attempts,observations,applicability}`。新產品的交付修訂為 0，各集合為空。預設政策的 recipient 為空字串、evidence_kind 為「交付紀錄」、primary_environment_id 為 null。以下命令使用各自的操作識別與回條，expected_revision 使用 delivery.revision。所有時間欄位 occurred_at 傳含三位毫秒的 UTC 時戳，例如 `2026-11-25T09:30:00.000Z`。

| command | 共用欄位以外的輸入 | 成功後讀回的結果 |
| --- | --- | --- |
| delivery.environment | environment_id、name、purpose、retired | 新增、改名或停用具名環境。先變更目前的主要環境才能停用它。 |
| delivery.policy | primary_environment_id、recipient、evidence_kind | 修改預設環境與交付政策。空字串 recipient 表示逐次指定，primary_environment_id 可為 null。 |
| delivery.applicability | item_id、deployable | 對特定原生項目明示部署是否適用。 |
| delivery.draft | handoff_id、artifact、recipient、scope | 建立 status=draft 的交付範圍。產物與對象可先傳空字串。 |
| delivery.record | handoff_id、artifact、recipient、evidence_kind、evidence、occurred_at | 完成既有草案並保存其範圍、交付時的政策、產物、受領人及依據。 |
| delivery.attempt | attempt_id、environment_id、artifact、mode、previous_id、result、evidence、occurred_at、scope，deploy 可另填 handoff_id | 記下某次 deploy、retry 或 rollback 及 succeeded／failed 結果。 |
| delivery.observe | observation_id、environment_id、artifact、evidence、occurred_at | 獨立保存環境讀回的版本、證據及觀察時間。 |

scope 的每列包含 `item_id,outcome,included` 和可選的 `coverage`（partial／full，預設 partial）。同一產品的每張原生卡最多列一次，範圍共 1 至 30 列，至少一列 included=true。outcome 說明包含的成果或延期原因，保存時另擷取所選卡的 title 與 source_version。交付凍結時須符合當時的 recipient、evidence_kind 政策，並填上確切產物及依據。宣告的版本／digest 供查證來源，Board 不會自行下載或驗證其內容。

首筆 deploy 的 previous_id 為 null。指定 `handoff_id` 可將同一份交付的部署分別記在 QA、UAT 等環境，讀回時以 `attempts[].handoff_id` 追溯。省略或傳 null 表示獨立登錄。既有無關聯的紀錄也維持獨立，即使版本相同也不會自動歸到某份交付。登錄嘗試不會確認交付，也不會建立環境讀回。

- 只能引用同產品的草案或已確認交付。查無該識別回 404 `handoff_not_found`。交付須已指定確切產物且與部署完全相同。任何嘗試引用草案後，即使嘗試失敗，確認交付時仍須保留原產物。兩處不符均回 409 `handoff_artifact_mismatch`。
- 部署的 included=true 項目須在該份交付中明列包含。全項可縮為部分成果，部分成果須保留 partial 和原 outcome。原先延期或未列的項目不得改為包含，違反時回 400 `invalid_handoff_scope`。
- retry 引用同一環境、同一產物的較早失敗嘗試。讀回時沿用前筆的 handoff_id，同樣受該交付範圍限制。rollback 引用同一環境的較早成功嘗試，指定不同的回復目標產物。回復與其重試可沿 previous_id 查被回復的嘗試，handoff_id 為 null，以免把原交付誤當回復目標。retry 與 rollback 請省略 handoff_id 或傳 null，另行指定會回 400 `unexpected_handoff`。

嘗試的發生時間不可早於所引用的前筆。artifact 需以固定版本、產物識別或 digest 表達，服務拒絕常見的浮動名稱，例如 latest。成功嘗試與環境讀回是分別送出的命令。相同環境在同一觀察時間回報兩種不同產物會得到衝突。紀錄是使用者提交的證據，來源系統的證實與信任邊界另行查核。

每筆 attempt 另記 `effect`。一般部署為 install，回復為 restore，重試沿用前一筆的 effect。若需要判讀卡片的 Deployed，取指定環境最新觀察的產物，查找該環境在觀察當下或更早、effect 為 install 的成功嘗試，且其確切產物與所需卡片範圍相符。較新嘗試尚未讀回時顯示目前待確認。回復與回復後重試的範圍表示這次操作影響的項目。原生卡標記 deployable=false 時仍能追查既有嘗試。
