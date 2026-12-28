# Local portable export、preflight 與 restore

## Behavior contract

### Export 子契約

Actor需export permission；輸入namespace；output為下述manifest/payload；不包括bindingtokens。

`LP-10`：package唯一top-level keys manifest/payload；manifest format=workflow-portable、version/schema_version=1、namespace、cutoff_seq=max exported event seq（空0）、exported_at、payload_sha256、counts、secrets_included=false、identity_rebinding_required=true、external_effects_enabled=false。payload唯一keys workflows/events/operations/blobs/role_mapping；前四中的blobs為hash→base64 map，其餘list。包含所有workflow IDs/source/old refs/doc revisions/tombstones/events/acceptedoperations/attachment bytes。role_mapping為principal+roles的歷史描述，絕不含bearer。

### Preflight 子契約

Actor提供package；target不寫入；成功回valid/counts/payload_sha256/identity_rebinding_required/external_effects_enabled；不合規回上述LP-11錯誤。

`LP-11`：preflight 不寫 target，依序確認 format/安全 flags/payload hash/counts/型態、unique workflow/operation/principal IDs、role 子集合、namespace 關係、seq 唯一且遞增、每個 workflow event revision 從 0 連續 +1、command expected_revision/type/refs/client/session、operation digest/principal 和精確 accepted receipt、event/operation 數量/cutoff、blob base64/hash、全部 aggregate/document chain/hash/reference/completion/approval。不符合回對應 422，例如 unsupported_schema/unsafe_manifest/package_hash_mismatch/count_mismatch/event_revision_gap/invalid_operation_result/blob_hash_mismatch/invalid_workflow_revision；不良結構統一 invalid_package_structure。

歷史校驗還要依原命令及歷史角色推導作者語意狀態，比對 workflow 與 blob bytes；只能排除服務生成的時間，不忽略作者內容、關係或結果。不同→history_snapshot_mismatch/history_blob_mismatch。校驗不能對外重播副作用，也不能寫 target。預檢需獨立還原各項作者提供的內容，再核對完整性。

### Restore 子契約

`LP-12`：先 preflight，要求尚不存在的新 target 及至少一個該 namespace 的新 write binding；existing target →409 restore_requires_new_store，沒有明確 rebinding →explicit_rebinding_required。完整 durable state/事件/receipt/附件校驗完成前，不發布 final target；發布時不得覆寫競爭者 target。失敗不刪既有 final target；重試不使用半成品當最終 store。

目標以部署、已登錄產品和 namespace 識別。一個新的 SQLite 資料庫可以作為獨立部署的目標；同一個部署也可選另一個已登錄產品。提交資料並對外可見前，須在同一筆交易讀回並核對全部狀態、事件、附件和回條。

還原不重送命令、不移轉舊憑證，也不觸發外部操作。歷史角色只說明當時由誰執行，目標端依新綁定決定目前權限。

[FT-X05](../../tests/local-records/portability.test-spec.md#ft-x05) 驗證單一 namespace 可獨立接手。匯出與預檢後，在來源仍可讀時還原至另一個實體庫的新目標，逐項比對還原內容與匯出快照。比對成功後才停用測試來源，使原庫無法存取。目標端須拒絕舊憑證，並能以新綁定從原修訂續寫一筆事件，保留既有歷史。這項驗證不涵蓋匯出截止點之後的即時同步。

## Verification expectations

LP-10..12：全部retainedbytes/revisions/receipts、tamper/historicalsemantic replay、newstore/nooverwrite/race/crash/rebinding。

### 原文與封裝校驗

Canonical JSON 依物件鍵排序、保留陣列次序與 Unicode 原字元並以 compact UTF-8 計算 SHA-256。文件 hash 使用原文 UTF-8，附件 hash 使用原始 bytes。語意預檢在隔離環境按權限及事件順序還原當時的操作結果，再與 manifest 所列工作、文件、回條與附件逐項核對。外部系統不接收任何副作用。

[可攜資料 schema](../../../../src/BC-Contracts/WorkflowPortable/export-schema.json)
