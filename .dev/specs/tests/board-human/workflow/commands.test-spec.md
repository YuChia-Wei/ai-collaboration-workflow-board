# 人工 Board Workflow 操作 正式測試規格

## 測試資料

資料：owner=local-test-owner；WF=contract-test；human profile lifecycle1.0；T1/T2，T2dependsT1；固定 clock。交易與重啟情境使用獨立的 SQLite 儲存。每列獨立 fixture；Then 的全表 dump 用於比較 workflow/tasks/docs/revisions/entries/events/operations/mutation_guard。

## GWT 情境與具體斷言

### FT-H01

**Given**：原 source_records 有 untouched row；新 humanworkflow 欄位包含 extensions.domain_field。

**When**：create_workflow。

**Then**：source 原 body 不變；execution_kind=human；status pending；不捏造 AI/model/source.repo；extensions 保留。

### FT-H02

**Given**：WFpending，T1/T2 pending；T2 依 T1。

**When**：transition T1in_progress；拒絕列另加無 dependencyT3in_progress。

**Then**：正例 workflowin_progress 且唯一 T1active；second active 拒絕 exactly_one_active_task；未滿前置 T2→unmet_dependencies；直接 workflow_status=in_progress 但零 in_progress task 拒絕。

### FT-H03

**Given**：T1in_progress，T2 pending。

**When**：transition T1 completed result_summary=完成實作 finding_status=addressed next_task_id=T2。

**Then**：T1 completed、T2in_progress 同次；evidence_ids=[]仍合法；缺 result→missing_task_result 且完整 dump 不變。

### FT-H04

**Given**：T3pending。

**When**：transition deferred reason=範圍外 resume_condition=另行啟動。

**Then**：保留 deferred，不改 blocked；缺任一 context→missing_deferred_context；workflowcompletion 不能忽略 deferred。

### FT-H05

**Given**：T2 為最後 in_progress task；T3 及其他 tasks 已 completed。

**When**：同命令 complete T2/workflow，附兩級 result/findings。

**Then**：WFcompleted,current_phasecompleted；缺整體 result 或仍未完成 task 拒絕；終態 task 結果保留。

### FT-H06

**Given**：owner A/B 同 WF 與 T1ID；A 有 doc 1。

**When**：ownerB 讀 A 的 doc／operation；無認證讀 list。

**Then**：不洩資料，document/receipt 404；無認證 401；各 owner 修訂獨立；舊 demo create endpoint 403。

### FT-H07

**Given**：O1accepted，後續 revision 已增加。

**When**：原 owner 重送同 O1/body。

**Then**：原 receipt；無新 event/revision；改 payload→conflict；舊 profile 保留既有 receipt 格式/hash/scope，不移植新 rejectedreceipt 協定。

### FT-H08

**Given**：新命令 stale、zero-rowupdate、late receipt failure 三獨立列。

**When**：document rename 或 log。

**Then**：完整交易 rollback，documents/events/receipt 不部分留下；舊 profile 拒絕沒有 durablerejectedreceipt。

### FT-H09

**Given**：doc 1 content240000chars/final，已有 10revisions。

**When**：指定 revision 1 讀；另列追加無 relation。

**Then**：old revision 保持 exact content/hash；歷史總量>2MB 而 workflow row<10000；final 追加無關係→final_requires_successor；addendum 保留所有文件修訂。

### FT-H10

**Given**：未建立 doc 名 toString；task ID __proto__/constructor/prototype 不存在。

**When**：archive toString 或 transition 保留 taskID。

**Then**：document_not_found/task_not_found 且 sharedprototype 不變；toString 明確 create 後可讀；source.repo javascript:拒絕 invalid_source。
