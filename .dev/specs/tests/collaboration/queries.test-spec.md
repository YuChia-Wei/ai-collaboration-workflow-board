# 協作 查詢、指定版本與接手 正式測試規格

## 測試資料

純編碼測試不需 DB；必須使用固定向量 expected canonical/digest，不從被測編碼器生成預期值。JSON Schema 需 2020-12 及真正 date-time assertion（如 `2026-02-30` 拒絕），不能只用 regex。以獨立編碼器驗證相同向量。

Query／transport integration 使用 owner=owner、store=local、namespace=personal、WF；A/H 可信身分同協作規格。context revision=20；P1 含完整 goal/scope/skill/external refs/必要交付；tasks 共 25 個、每頁最多 20；缺文件 F2 明列 missing。

可信 A=`{owner_id:owner,actor:{subject_id:A,kind:agent,binding_id:grant-A},capabilities:[read,plan,execute,manage]}`；B 同 owner、subject B／binding grant-B；H 為 human／interactive-H，另具 decide／change_scope。每列重新建立資料，沒有列間相依。

P1 原文 `# Plan 1\n`；revision=1、hash 由原文的獨立 SHA-256 oracle 固定。T1 工作定義 D1：scope included=合成領域驗證、excluded=部署；description=完成 T1；completion_criteria=[交付結果]；dependencies=[]；plan_basis=P1；inputs=[]；expected_artifacts=[]；decision_ids=[]。必要交付 R-T1 引用 T1。正常 result summary=完成、criterion_results=[{criterion_index:0,outcome:satisfied,explanation:依定義交付,evidence_ids:[]}]、artifacts/evidence/limitations=[]。空 evidence 合法性以完成條件為準，不增設固定最少筆數。

H1 handoff 固定 completed=已保存進度、remaining=尚待完成、next_step=依原定義接手、artifact_refs/blockers/limitations=[]、next_actor_hint=B。測試以 Collaboration 契約宣告的 profile 與 schema 建立命令，包含完整 ref、新 operation ID 及 Given 的 workflow revision。

除 replay 以外，每次 accepted 應增加 workflow revision 一次，並使 state／child facts／event／accepted receipt 原子可見。可持久保存的 domain／CAS rejection 應保存 rejected receipt，但 state、文件、事件與 workflow revision 不變。確切事件 schema 依既有契約／domain 輸出，本文不創造未固定的公開事件 API。

## GWT 情境與具體斷言

### B05

**Given**：H1、P1、T1 均在 snapshot revision=23；新 session 沒有私人聊天及本機 workflow 檔。

**When**：新 session 讀 `workflow.context`。

**Then**：同 revision header／tasks／handoffs；H1 的成果、限制、未完成、下一步、refs 可取得；missing 明列；無新 assignment。

### B14

**Given**：F revision 3 可讀；revision 2 不存在；所請 ref 明列 2 及 hash。

**When**：`document.read` revision 2。

**Then**：not_found/revision unavailable；不回 revision 3；不產生寫入。

### FT-Q01

**Given**：部分協作查詢未啟用，服務能列出已啟用能力。

**When**：查 capabilities。

**Then**：僅實際可用 profile/commands/queries/limits；不得 listedcollaboration implemented；future 可用時完整版本相等協商。

### FT-Q02

**Given**：authenticated owner，指定 store=local／namespace=personal；有兩個獨立 workflow，limit=20。

**When**：workflow.find 取得有界摘要。

**Then**：每項只有契約列明的 workflow_ref/title/status/revision；僅讀指定的產品與工作種類；find 最多 50 筆；cursor 綁 owner/store/project/query/baseline；過期重取。

### FT-Q03

**Given**：WFrev20，P1 完整 header、25tasks、Q1、H1，F2missing。

**When**：context pagesize20。

**Then**：完整 header 且 revision20；tasks<=20+total25/has_moretrue/有效 cursor；decisions/handoffs 同 snapshot；missingF2 明列；不 claim；bytes 不足可以少於 20，不能省 header 欄位。

### FT-Q04

**Given**：Q03cursor 綁 owner/local/WF/tasks/rev20/position20；當下 WF 已 rev21。

**When**：context.page 原 cursor。

**Then**：若 snapshot 20 保留：回剩 5tasks，同 rev20、has_morefalse/cursor=null；失去 20→snapshot_expired；跨 owner/store/WF/section 改 cursor 拒絕；單項>bytes→limit_exceeded，不回 has_more 且空頁永不前進。

### FT-Q05

**Given**　工作流快照 20 中，任務 T1 的定義為 D1。快照 21 已將同一任務更新為 D2。

**When**　以 `task.read` 查 T1，指定 `at_revision=20` 和 `definition_revision=1`。

**Then**　若仍保留快照 20，讀回 T1 完整 D1 及當時的 status、assignment、progress、result，不混用快照 21。定義不存在或快照已過期時明確失敗。查詢不改工作流狀態。

依 [CQ-03](../../collaboration/queries/workflow-context.spec.md) 與 [CQ-05](../../collaboration/queries/read-task.spec.md) 分別準備以下快照。每次先讀摘要，再以同一工作流快照和摘要內的定義版次點讀 T1。

| 快照 | 判定依據 |
| --- | --- |
| 尚無計畫，T1/D1 在首頁或後續頁，無缺漏引用 | 摘要與定義的 `plan_basis` 均為 null，`ready`、`claimable` 均為 false，`missing` 為空，`progress` 與 `result` 均為 null |
| 首次補上 P1，仍為草稿，T1 無其他阻擋 | 讀到 D2，兩處均指向 P1，`ready` 為 true，`claimable` 仍為 false |
| A 先回報「等待公告」，再回報「已找到公告」並附 E1，隨後釋出，由 B 重新認領 | 承接人為 B，`progress` 僅含第二次摘要、`evidence_ids: ["E1"]`、原回報人 A 與第二次回報時間，`result` 仍為 null |
| B 未再回報進度就提交成果 | `progress` 仍為 A 的第二次回報，`result` 另有 B 提交的成果與逐條判定 |

### FT-Q06

**Given**：Q1rev2=H/P1decidedA；currentQ1rev3=P2pending。

**When**：decision.read at_revision20 decision_revision2。

**Then**：原問題/阻擋範圍/P1/valueA/實際 H 保留；不以 rev 3 替代；read 不 resolve。

### FT-Q07

**Given**：F revision 3 存在，revision2missing；另外正例 P1 原文/hash 存在。

**When**：document.read 精確 DocumentRevisionRef。

**Then**：正例原文及 hash 相等；missing2→not_found，不能改 3；同名 WF2.F 不能讀代替；revision0 不可 latest；hashmismatch 不能冒完整原文。

### FT-Q08

**Given**：O1accepted/rejected/無記錄三列；每列 owner/store/ref 固定且 read 授權。

**When**：operation.get O1。

**Then**：accepted 回原 receipt；rejected 回完整 failure；absence→unknown；先 scope key 查再核對 ref；unknown 保留原 ID/body 查詢或重試；不替換 ID 或本機 Git/SQLite 另寫；read 權限先於私有 receipt。

### FT-Q09

來源與狀態：FT-Q09（V14，計畫）。

**Given**：兩個真實 Agent sessions 沒有本機 workflow 檔、A 建立 plan/tasks 後結束、H 以可信 human 身分可決定 Q1。

**When**：新 session B 依完整 store/ref 執行 resume client 用例（context 及必要指定版本讀取為同一有意序列）。

**Then**：B 可見 P1/D1/H1/限制及 missing，不自動 claim，經有權 claim 後才能回報；人端可看到實際 actor／決定；不能靠私人聊天補必要資料。

技術證據缺口：需要 #5/#7 的真實 client transcript、identity 與 storage 證據。Python 兩 protocol clients 不能完成此驗收。

### FT-Q10

來源與狀態：FT-Q10（V13，計畫）。

**Given**：遠端 command O1 回 503／commit 未知，client 持原 body 與 stable ID。

**When**：遠端恢復後查 operation O1。

**Then**：已 accepted 用原 receipt、已 rejected 先讀回協調再用新 ID、unknown 保持原 ID/body 再查或重試；無本機 fallback 寫入。

技術證據缺口：需要真實中斷與恢復 fixture；故障注入與 UI pending 可以驗 client 策略，但不足以證明 provider commit。

### FT-Q11

V01 的建立與讀回情境。以本機服務及獨立用戶端核對。

**Given**：一份 workflow.create payload 的 external_work_refs 有 PBI416/available 與 PBI417/unresolved，兩者保留原始文字、來源及已知／未知欄位。

**When**：有權 A 建立 WF。

**Then**：aggregate 讀回保留兩個 refs，不捏造 417 內容；另以獨立 query 資料列驗證 context header 忠實保留兩者及解析狀態。同一 PBI 被另個 WF 引用仍合法，不以外部 PBI ID 強制唯一。這是 command／context 的義務，不要求 find_result 增加 external refs 或 missing 欄位。

領域層由 [WorkflowScenarios](../../../../src/Tests/WorkflowCollaboration/WorkflowCollaboration.Tests/WorkflowScenarios.cs) 的 `CreationPreservesBothObservedAndUnresolvedExternalReferences` 核對兩筆引用。入口層由 [core.mjs](../../../../src/Tests/Acceptance/Board/core.mjs) 透過 HTTP 建立兩份工作流，各由新的 CLI 程序查詢 `context --all`，核對兩份完整引用及唯一缺漏項。此處使用指定觀察，未向外部供應端查詢。
