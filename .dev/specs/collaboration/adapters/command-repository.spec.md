# 協作命令 repository 接受 adapter

## Interface contract and mapping

`BA-05`：AccessContext=`{owner_id,actor:{subject_id,kind:human|agent,binding_id},capabilities}` 必須由可信 inbound identity/authorization adapter 提供。WorkflowRef=`{store_id,namespace:personal,project_id,record_kind:collaboration,workflow_id}` 為明確目標；owner、binding、capability 不能由使用者 command 自行授權。Clock 和 IdFactory 注入；`next(kind:assignment|handoff|checkpoint)` 產生新且抗碰撞 ID，不重用歷史 identity。

Repository 必備四個 operations：

1. `loadForCommand(owner,ref,command)`：null 或完整 `{state,invariants_complete:true,document_refs,evidence}`；不得傳裁切 query DTO。
2. `operation(owner,storeId,operationId)`：回 `{outcome:accepted|rejected,receipt}` 或 `{outcome:unknown}`。驗證 owner/store/requested target；unknown 不是 definitive rejection。
3. `accept(change)`：change 含 owner/ref/expected_revision/operation_key/digest/actor/next_state、documents/task_definitions/decision_revisions/assignments/handoffs/checkpoints/evidence facts、events、receipt。先檢查 prior digest binding，再 CAS；全 commit 或全無。
4. `reject(owner,ref,operationKey,digest,receipt)`：只持久 definitive rejection receipt，不變更 domain state/event；與 accept 同 key 序列化，不覆蓋或產生互相矛盾結果。

Assignment facts 是 assignment ref + workflow_revision 的 immutable lifecycle snapshot；close append fact，不改原 claim。Command loading 僅按 reference validation 所需讀歷史，但必須完整驗證當下 invariants。Driver exception 可造成 unknown，application 查原 operation；receipt absence 不讓 adapter 自行改 expected_revision/operation ID 再嘗試。具體 wire DTO/acceptance protocol 以 [協作契約](../../../../src/BC-Contracts/Collaboration/README.md) 和本目錄協作規格為準。

## Failure contract

同 owner/store/project/operation 的 digest binding 與結果不可被競爭接受/拒絕覆蓋。Driver exception 後 unknown 保留，absence 不授權另開命令或改 CAS。

## Verification expectations

BA-05：完整 command state、digest binding、CAS/facts/events/receipt atomicity、durable rejection、immutable assignment snapshots、unknown。
