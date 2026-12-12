# 協作 Workflow 不變條件與故障接受 正式測試規格

## 測試資料

可信 A=`{owner_id:owner,actor:{subject_id:A,kind:agent,binding_id:grant-A},capabilities:[read,plan,execute,manage]}`；B 同 owner、subject B／binding grant-B；H 為 human／interactive-H，另具 decide／change_scope。每列重新建立資料，沒有列間相依。

P1 原文 `# Plan 1\n`；revision=1、hash 由原文的獨立 SHA-256 oracle 固定。T1 工作定義 D1：scope included=合成領域驗證、excluded=部署；description=完成 T1；completion_criteria=[交付結果]；dependencies=[]；plan_basis=P1；inputs=[]；expected_artifacts=[]；decision_ids=[]。必要交付 R-T1 引用 T1。正常 result summary=完成、criterion_results=[{criterion_index:0,outcome:satisfied,explanation:依定義交付,evidence_ids:[]}]、artifacts/evidence/limitations=[]。空 evidence 合法性以完成條件為準，不增設固定最少筆數。

H1 handoff 固定 completed=已保存進度、remaining=尚待完成、next_step=依原定義接手、artifact_refs/blockers/limitations=[]、next_actor_hint=B。測試以 Collaboration 契約宣告的 profile 與 schema 建立命令，包含完整 ref、新 operation ID 及 Given 的 workflow revision。

除 replay 以外，每次 accepted 應增加 workflow revision 一次，並使 state／child facts／event／accepted receipt 原子可見。可持久保存的 domain／CAS rejection 應保存 rejected receipt，但 state、文件、事件與 workflow revision 不變。確切事件 schema 依既有契約／domain 輸出，本文不創造未固定的公開事件 API。

## GWT 情境與具體斷言

### FT-I01

**Given**：T1/T2 完整 command state。

**When**：P2 令 T1 依賴自己、不存在 missing、跨 workflow WF2.T1 或 T1↔T2 循環（四獨立列）。

**Then**：invalid_dependency／dependency_cycle；P2／定義／events 不存；不是截斷 DAG 通過。

### FT-I02

**Given**：repo incomplete=true，WF 可見部分 T1。

**When**：claim T1。

**Then**：incomplete_command_state；不以部分資料接受；無本機 fallback。

### FT-I03

**Given**：O1 尚無 durable 結果；repo failBeforeCommit=true。

**When**：claim T1。

**Then**：storage_unavailable；domain snapshot 不變；operation=unknown；重試保留 O1 原 body。

### FT-I04

**Given**：A O1 已 accepted；A capabilities=[]。

**When**：replay O1。

**Then**：forbidden 先於 receipt 與 domain 讀取；不能洩漏 O1；B 同 owner 重送 A/body 因可信 actor digest 不同→operation_payload_conflict。

### FT-I05

**Given**：Q1 human 決定 P1；T1 已 release；P2 改 basis。

**When**：A 用 carry_forward 或 waive 處置 Q1（各列）。

**Then**：decision_actor_mismatch；舊 human 決定/阻擋歷史保留；H 同權成功為獨立待補列。

### FT-I06

**Given**：R-T1 必要交付已存在。

**When**：P2 刪 R-T1；或改其定義；或 Agent excluded 無 change_scope。

**Then**：requirement_history_required／對應契約拒絕；原交付保留；follow_up 需 ref。

### FT-I07

**Given**：execute 開始時 command.task_id=T1，access A。

**When**：caller 在 IO 間把 task_id/subject 改 other。

**Then**：accepted 仍指 T1/A；另列修改 reducer 輸出不能改原 aggregate。

### FT-I08

**Given**：每個成功/拒絕/replay 轉移後。

**When**：讀回所有 tasks 與 assignment history。

**Then**：in_progress 恰一 active assignment；其他狀態零 active；同 task generation 嚴格增加；不同 WF revision 不等於 definition/gen。
