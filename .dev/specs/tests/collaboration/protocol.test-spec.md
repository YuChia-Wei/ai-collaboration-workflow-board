# 協作 Wire、編碼與錯誤協定 正式測試規格

## 測試資料

純編碼測試不需 DB；必須使用固定向量 expected canonical/digest，不從被測編碼器生成預期值。JSON Schema 需 2020-12 及真正 date-time assertion（如 `2026-02-30` 拒絕），不能只用 regex。以獨立編碼器驗證相同向量。

Query／transport integration 使用 owner=owner、store=local、namespace=personal、WF；A/H 可信身分同協作規格。context revision=20；P1 含完整 goal/scope/skill/external refs/必要交付；tasks 共 25 個、每頁最多 20；缺文件 F2 明列 missing。

## GWT 情境與具體斷言

### FT-P01

**Given**：vectors.valid 指定 json 與固定 canonical/digest。

**When**：strict parse→canonical→SHA-256。

**Then**：unicode-values 字鍵 a 先 z；numeric-looking-keys 順序 1,10,2；utf16-key-order 為 a,😀,U+E000；nested 保留 array 順序；max-safe 整數保持值；逐向量 canonical 及 digest 完全相等。

### FT-P02

**Given**：vectors.invalid 每個 json。

**When**：parseContractJson 一次。

**Then**：duplicate-property／escaped-duplicate、unsafe-integer、decimal `1.0`、exponent `1e3`、negative-zero、NaN、unpaired surrogate、leading-zero、trailing-data/comma、bad escape 等均 invalid_json；不得先 parse 後忽略重複 key。

### FT-P03

**Given**：正常 task.claim command。

**When**：單獨改 owner、actor、profile、schema、record_kind、missingstore、unsafe/fractional/null/0revision、missingpayload、unknownfield、clientassignment、blank/reserved/nonASCIIID 後驗 schema。

**Then**：每列 reject；required null 與省略不等價；create revision0 與其他>0 分開；任意 schema minor 不因 major 相同接受。

另依[協作契約](../../../../src/BC-Contracts/Collaboration/schema.json)逐欄驗證草稿與讀回資料的形狀。只新增草稿任務時，`plan.revise` 的 `payload.plan`、任務定義與摘要的 `plan_basis` 可明列 null。未回報進度的 `task_record.progress` 也可明列 null。各欄分別省略都須拒絕。已有進度時，分別省略 `summary`、`evidence_ids`、`actor` 或 `at` 均須拒絕。承接及完成成果的 `plan_basis` 設為 null 也須拒絕。

### FT-P04

**Given**：原文 LF/CRLF、composed/decomposed 字串、null-present/absent 固定向量。

**When**：contentDigest 或 valueDigest。

**Then**：LF/CRLF 不同 hash；é與 e+combining 不同；null/absent 不同；無 BOM 或正規化；原文 hash 不 hash JSON literal；invalid JS undefined/NaN/Infinity/-0/fraction/bigint/Date/sparsearray/cycle/surrogate 拒絕 invalid_json_value。

### FT-P05

**Given**：有效 shape 資料；每列 UTF-8 bytes 邊界：request300000/300001、doc256000/256001、metadata64000/64001、header16000/16001、response64000/64001；tasks100/101、decisions100/101、dependencies32/33。

**When**：parse/command/query 該邊界入口。

**Then**：等於上限且其他條件合法可接受；累積 domain task／decision 101 或 bytes 超限以 limit_exceeded 為預期；單份 command schema maxItems 超限（如 dependencies 33／task_changes 101）現行 application 先回 invalid_command；不截斷／部分 state；多 byte 中文字依 UTF-8 bytes 非 charcount；必要 header 完整或拒絕。

### FT-P06

**Given**：vectors.request 可信 authority/command 與固定 digest；O1scope=[owner,local,O1]。

**When**：requestDigest；各列改 owner/binding/revision/target/payload/arrayorder。

**Then**：原 digest 等於固定值；每種改動 digest 不同；operationKey 不含 workflowID，改 target 仍查同 O1；不同 owner/store 獨立；hash 不授權。

### FT-P07

**Given**：payload 試圖自填 owner/actor/human；sessionlabel=H；可信 identity 為 A。

**When**：transport 接受該 request。

**Then**：shape 或授權拒絕；session 不得建立 H；同 owner 非同 assignment；失敗不透露他人 revision/docs/receipt；credential rotation 保留既有 binding 語意。

### FT-P08

**Given**：操作入口接受有效的協作契約。

**When**：請求的契約識別未知，或命令是 null、陣列或數字。

**Then**：未知契約回 unsupported_profile，資料維持原狀。無效形狀回 invalid_command。

### FT-P09

**Given**：Fault(code=example,category,details={current_revision:4})。

**When**：HTTP/MCP mapping 各一次。

**Then**：invalid 422、unauthenticated 401、forbidden 403、not_found 404、conflict 409、limit 413、unsupported501、unavailable503；MCPisError=true；code/details 相等；domain 無 status；unknown technicalerror 不洩 SQL/token/stack。

### FT-P10

**Given**：operation 結果資料列 accepted receipt、rejectedreceipt、unknown 無 receipt。

**When**：schema 驗 operation_result。

**Then**：outcome 與 receipt.accepted 必須一致；unknown 不能帶 rejectedreceipt；durable rejection 不等 partial 成功；資料列不得混用。
