# 協作 Workflow 命令接受與狀態轉移 正式測試規格

## 測試資料

可信 A=`{owner_id:owner,actor:{subject_id:A,kind:agent,binding_id:grant-A},capabilities:[read,plan,execute,manage]}`；B 同 owner、subject B／binding grant-B；H 為 human／interactive-H，另具 decide／change_scope。每列重新建立資料，沒有列間相依。

P1 原文 `# Plan 1\n`；revision=1、hash 由原文的獨立 SHA-256 oracle 固定。T1 工作定義 D1：scope included=合成領域驗證、excluded=部署；description=完成 T1；completion_criteria=[交付結果]；dependencies=[]；plan_basis=P1；inputs=[]；expected_artifacts=[]；decision_ids=[]。必要交付 R-T1 引用 T1。正常 result summary=完成、criterion_results=[{criterion_index:0,outcome:satisfied,explanation:依定義交付,evidence_ids:[]}]、artifacts/evidence/limitations=[]。空 evidence 合法性以完成條件為準，不增設固定最少筆數。

H1 handoff 固定 completed=已保存進度、remaining=尚待完成、next_step=依原定義接手、artifact_refs/blockers/limitations=[]、next_actor_hint=B。測試以 Collaboration 契約宣告的 profile 與 schema 建立命令，包含完整 ref、新 operation ID 及 Given 的 workflow revision。

除 replay 以外，每次 accepted 應增加 workflow revision 一次，並使 state／child facts／event／accepted receipt 原子可見。可持久保存的 domain／CAS rejection 應保存 rejected receipt，但 state、文件、事件與 workflow revision 不變。確切事件 schema 依既有契約／domain 輸出，本文不創造未固定的公開事件 API。

## GWT 情境與具體斷言

### B01

**Given**：WF draft、P1／scope 已存；T1 pending 無前置、輸入齊備。

**When**：A `workflow.start {}`。

**Then**：WF active；T1 claimable；assignment=null；不產生 claim。

### B02

**Given**：T0 completed；A1 completed；A2 已由 A 以 X-A2/D1 有效承接；B1 仍由 B 承接，B2 pending；T3 depends=[A2,B2]。

**When**：A 以 X-A2/D1 提交 A2 成果。

**Then**：A2 completed；B 線 assignment 保留；T3 不 ready；當獨立資料列 B2 也 completed 時 T3 ready，無自動 claim。

### B03

**Given**：revision=20、T1 ready、無 assignment；A/B 各持不同 operation ID。

**When**：同時 claim T1，均 expected_revision=20。

**Then**：恰一 accepted；revision=21；唯一 assignment 綁 winner；loser rejected；讀回不能覆寫 winner。

### B04

**Given**：A 的 X1/gen1 已 release＋H1；B 的 X2/gen2 有效；WF 最新 revision=23。

**When**：A 以 revision=23 和 X1/gen1 `task.complete`。

**Then**：assignment_expired；B/X2/gen2 保留；無 result/event；不能靠新 revision 恢復舊承接。

### B06

**Given**：A 以 X1/gen1/D1/P1 執行 T1。

**When**：`plan.revise` 同時提交 P2 與替換 T1 completion_criteria=[新條件]。

**Then**：rejected active_assignment；plan 仍 P1、D1/X1 保留；P2 原文不留下。

### B07

**Given**：T1 以 D1/P1/X1 執行；P2 只改未承接 T2，unaffected_task_ids=[T1] 已接受。

**When**：A 以最新 WF revision 完成 T1。

**Then**：accepted；result basis=P1/D1；T1 不需重新 claim；T2 definition_revision=2。

### B08

**Given**：Q1 由 H 依 P1 決定 A；T1 已 release；P2 改 T1 basis；明列 reconsider。

**When**：A 修 plan 至 P2。

**Then**：舊 Q1 revision／H 保留；新增 pending revision 依 P2；A 就算具 decide 也不能 resolve required_decider=human。

### B09

**Given**：O1 的 T1 complete 已 durable accepted，回應遺失，後續 WF revision 已變。

**When**：同 A 重送完全相同 O1/body。

**Then**：完全原 receipt；result／event／revision 不再增加；不呼叫 clock／load／CAS。

### B10

**Given**：A/B 讀 revision=20；A claim A1 已到 21。

**When**：B/O-B 以 20 claim B1。

**Then**：durable rejected revision_conflict；A1 保留；B1 pending；同 O-B replay 原拒絕；修為 21 仍用 O-B→operation_payload_conflict；新 ID 可重新協調。

### B11

**Given**：WF paused；T1/X1 有效；T2 ready。

**When**：A complete T1。

**Then**：T1 completed；T2 沒 assignment；paused claim T2 rejected task_not_ready；無自動 resume。

### B12

**Given**：T2 depends=[T1]；T1 pending。

**When**：A cancel T1 reason=取消。

**Then**：T1 cancelled；T2 不 ready；claim T2 rejected task_not_ready；取消不能視為 dependency completed。

### B13

**Given**：T1 completed；必要 R-T2 引用 cancelled T2；無 disposition。

**When**：A `workflow.complete summary=宣稱完成`。

**Then**：incomplete_requirements；WF 保留 active；無 closure event；H change_scope 合法 excluded/follow_up 處置是另一獨立成功變體。

### FT-C01

**Given**：ref 不存在；A/new O，expected_revision=0，title=Test、goal=驗證、scope／skill=test,null、external_work_refs=[]。

**When**：提交 `workflow.create` 命令，採 Given 中的 payload／版本；拒絕變體分開執行。。

**Then**：draft revision 1、無 plan/tasks 合法；同 ref 新 operation 再 create 不覆蓋既有；create 非 0 先 shape reject。

### FT-C02

**Given**　工作流草稿已有計畫 P1 和待開始的 T1。準備 P2，預期文件及 T1 定義均為第 1 版。此次替換 T1，其他未結束任務均明列為不受影響。

**When**　提交 `plan.revise`，再以相同起始資料分別驗證各拒絕情境。

**Then**　P2 與 T1 的 D2 同次生效。漏列或重複列出任務、替換已結束或承接中的任務、文件版次錯誤均須拒絕。`execution_impact=none` 時不可變更任務、決策或交付要求。

[UC-02](../../../collaboration/workflow/behaviors/revise-plan.spec.md) 的分次建立情境。每列獨立準備資料，除指定變體外，`execution_impact` 為 `declared`，既有交付與處置照舊。拒絕時核對原版次及全部任務、文件與承接未變。

| 起始狀態 | 操作 | 判定依據 |
| --- | --- | --- |
| 空白草稿 | 以 `plan: null` 新增 T1 與 R-T1，T1 的 `plan_basis` 為 null | 產生 pending 的 D1，無計畫文件。T1 未就緒，啟動回 `no_ready_task` |
| 草稿已有上述 T1，另有已取消的無計畫任務 T0 | 首次寫入 P1，`task_changes` 為空，`unaffected_task_ids` 只列 T1 | T1 新增 D2，只有計畫依據改為 P1。D1 和 T0 均保留原定義。T1 就緒，啟動後用 D1 認領回 `definition_conflict`，用 D2 可取得綁定 D2／P1 的承接。另驗首次寫入改用 `none` 回 `undeclared_execution_change` |
| 已有 P1，T1 由 A 承接，列為 unaffected | 以 `plan: null` 新增 T2，依據為 P1，新交付僅引用 T2 | T2 取得 P1 精確引用。文件筆數、版本和 T1 的定義與承接均不變 |
| 同上 | 分別將 T2 的 `plan_basis` 設為 null、清空任務變更、新交付另引用 T1 或 P1 | 依序回 `invalid_plan_basis`、`invalid_task_changes`、`invalid_requirements`（兩種錯引各驗一次），不留下 T2 或新交付 |

### FT-C03

**Given**：P1 已存；new supporting doc F expected_doc_revision=0 content=資料。

**When**：提交 `document.append` 命令，採 Given 中的 payload／版本；拒絕變體分開執行。。

**Then**：F1 保存原文/hash；目前 plan 仍 P1；再次 append F expected 1→F2；錯 doc revision/超 bytes 拒絕。

### FT-C04

**Given**：draft P1／scope；T1 ready；start {}。

**When**：提交 `workflow.start` 命令，採 Given 中的 payload／版本；拒絕變體分開執行。。

**Then**：active、無 assignment；缺 plan／無 ready 拒絕；不加入固定批准。

### FT-C05

**Given**：active T1/X1；pause reason=暫停新工作。

**When**：提交 `workflow.pause` 命令，採 Given 中的 payload／版本；拒絕變體分開執行。。

**Then**：paused、X1 仍有效；禁止新 claim；已有 progress/complete/release 可保存。

### FT-C06

**Given**：paused T1 pending；resume {}。

**When**：提交 `workflow.resume` 命令，採 Given 中的 payload／版本；拒絕變體分開執行。。

**Then**：active；不自動 claim；非 paused 拒絕。

### FT-C07

**Given**：active/paused；T1 completed，全部終態，R-T1 fulfilled，無 assignment/closure decision。

**When**：提交 `workflow.complete` 命令，採 Given 中的 payload／版本；拒絕變體分開執行。。

**Then**：completed＋summary/refs；all-cancelled、無 completed、未交付、pending、assignment、closure decision 均拒絕。

### FT-C08

**Given**：active；T1/X1、T2 pending；reason=停止工作 remaining=尚未交付。

**When**：提交 `workflow.cancel` 命令，採 Given 中的 payload／版本；拒絕變體分開執行。。

**Then**：WF cancelled；所有非終態 task cancelled；X1 失效；已 completed 結果不改；遲到 complete 拒絕；不聲稱程序停止。

### FT-C09

**Given**：active T1 ready/D1；A claim expected_definition_revision=1 session=null。

**When**：提交 `task.claim` 命令，採 Given 中的 payload／版本；拒絕變體分開執行。。

**Then**：server 新 X1/gen1 綁 A/D1/P1；第二 claim 拒絕；stale D／外部 input unresolved／decision pending／dependency 取消拒絕；session 不授權。

### FT-C10

**Given**：active/paused X1/gen1/D1 綁 A；summary=驗證中、evidence E1/not_run。

**When**：提交 `task.progress` 命令，採 Given 中的 payload／版本；拒絕變體分開執行。。

**Then**：保存觀察與 evidence；不改 scope/criteria；同 E1 不覆寫；wrong actor/expired generation/definition 拒絕。

### FT-C11

**Given**：T1/X1 in_progress；A 或 H/manage，H1。

**When**：提交 `task.release` 命令，採 Given 中的 payload／版本；拒絕變體分開執行。。

**Then**：handoff 保存＋assignment 結束同次；T1 pending；原 actor A 和 ended_by H 區別；不自動 B claim；無 handoff 拒絕。

### FT-C12

**Given**：T1/X1 in_progress；A，reason=缺少輸入、H1。

**When**：提交 `task.block` 命令，採 Given 中的 payload／版本；拒絕變體分開執行。。

**Then**：blocked＋handoff、X1 結束；不自動 claim；缺 reason／錯 assignment 拒絕。

### FT-C13

**Given**：T1 blocked、無 assignment；resolution=輸入已補足。

**When**：提交 `task.unblock` 命令，採 Given 中的 payload／版本；拒絕變體分開執行。。

**Then**：pending、無 assignment；仍須重新 claim；非 blocked／缺 resolution 拒絕。

### FT-C14

**Given**：active/paused X1 有效；criterion_index 0 satisfied 結果。

**When**：提交 `task.complete` 命令，採 Given 中的 payload／版本；拒絕變體分開執行。。

**Then**：completed／結果保留 D1/P1，X1 結束；missing/duplicate/extra criterion index、not_satisfied、decision pending、wrong actor 拒絕；無固定 evidence 數門檻。

### FT-C15

**Given**：pending/blocked 無 assignment，reason=取消；另一資料列 in_progress 提供 X1+H1。

**When**：提交 `task.cancel` 命令，採 Given 中的 payload／版本；拒絕變體分開執行。。

**Then**：cancelled；in_progress assignment 結束＋handoff；缺 X1/H1 拒絕；cancelled 不滿足 dependency。

### FT-C16

**Given**：Q1 不存在；question=選擇方案、options=[A,B]、required human、blocks T1/closure、basis P1。

**When**：提交 `decision.open` 命令，採 Given 中的 payload／版本；拒絕變體分開執行。。

**Then**：Q1 pending/rev 1；T1 blockedbydecision；duplicate Q1／missing basis 不能替換阻擋。

### FT-C17

**Given**：Q1 pending/rev 1、basis P1、required human；H expected 1 outcome=decided value=A reason=採用。

**When**：提交 `decision.resolve` 命令，採 Given 中的 payload／版本；拒絕變體分開執行。。

**Then**：Q1 新 rev 2、實際 H 與 P1 保留；waived 獨立列 value=null；stale rev／basis mismatch／Agent 冒 human 拒絕。

### FT-C18

**Given**：T1/X1 有效；A，task_id T1/H1。

**When**：提交 `handoff.record` 命令，採 Given 中的 payload／版本；拒絕變體分開執行。。

**Then**：保存交辦資訊；X1 仍有效；next_actor_hint B 不授權；不 release/claim。

### FT-C19

**Given**：WF completed；observation=結案附註、next_step=無、document_refs=[]。

**When**：提交 `checkpoint.append` 命令，採 Given 中的 payload／版本；拒絕變體分開執行。。

**Then**：append 觀察；WF 仍 completed；task/assignment/decision 不改；refs 存在性檢查；不復活執行。
