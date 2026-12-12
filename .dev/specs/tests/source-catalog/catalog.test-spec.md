# 固定來源 Catalog 查詢與唯讀權限 正式測試規格

## 測試資料

Snapshot 為固定 Git catalog；不能因來源 unknown 或歷史 done/deferred 而捏造 human lifecycle。來源 import fixture 只存在 tests；線上 import endpoint 已停用。

## GWT 情境與具體斷言

### FT-S01

**Given**：catalog installation workflow 同 ISSUE-354 存在 task canonical 及舊重複來源。

**When**：sourceprojection/list。

**Then**：唯一 ISSUE-354 來源/tasks/；rawtimestamp `2026-09-23T16:10:34+00:00`不改；deferred 保留；source-only 結果文字不被升為產品通過。

### FT-S02

**Given**：來源紀錄 W缺 lifecycle/status/final/time。

**When**：detail/documentread。

**Then**：statusnull、lifecycle 未宣告；一版 snapshot，created_atnull、final 未宣告；不捏造歷史。

### FT-S03

**Given**：固定 catalog201WF／1752docs；20unrecorded。

**When**：list limit5,statusunrecorded。

**Then**：total20、items5、has_moretrue；每項 statusnull、摘要不含完整 documents。

### FT-S04

**Given**：source snapshot 只讀；已停用 import endpoint；testfixture 暫存 dataset=40 個 a。

**When**：線上 source-import 有/無 previously-validkey；或 source ID log。

**Then**：403、不能改 source；fixture stage 同 hash 可 idempotent、wrong hash 拒絕、partial activate 全 rollback、verified activate 保留 unrelated native 與 exact docs。
