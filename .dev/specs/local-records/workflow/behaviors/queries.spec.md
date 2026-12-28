# Local context、關聯、原文與 receipt 查詢

## Behavior contract

`LP-07`：context 在單一 read transaction 讀 workflow+events，回完整 retained document revisions/evidence、不截斷；document_index 回 id/name/deleted/required 與 revision/hash index。包含 `complete:true`, missing_required_documents，`pending_outbox:'client-local: inspect CLI outbox before handoff'`, `source_check_required:true`, `external_observations_are_current:false`。完整 context 不表示外部 Issue/Git 現況仍有效；接手者需檢查 drift 與 client outbox。

## Inputs, outputs and failure outcomes

Context/get workflow 需namespace+workflowID/read；operation需namespace+operationID/read，不存在not_found；events按seq>after；workflowlist可external_link exact equality；blob需該namespace引用才回hash/base64，否則not_found。指定文件版次為正整數；0不是latest。

## Verification expectations

LP-07：全部保留原文/索引、missing明示、source-current=false、exactrevision、namespaceblob隔離及context一致。
