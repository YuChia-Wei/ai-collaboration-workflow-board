# 工作紀錄可攜格式

從 .NET Board 產品頁的工作紀錄可匯出、預檢與還原。單一 namespace 的匯出固定於事件 cutoff，manifest 記錄格式版本、列數與 payload SHA-256。payload 保存 workflows、events、operations、blobs 與角色對應。預檢在寫入前驗證結構、原始位元組、hash、修訂鏈、識別參照及事件與操作的對應；還原目標須為空，由操作者提供新身分綁定並停用外部動作。

[JSON Schema](export-schema.json) · [行為及驗收](../../../.dev/specs/local-records/portability/export-restore.spec.md)
