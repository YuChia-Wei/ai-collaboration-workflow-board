# Board Git 提交規範

適用於這條分支開始的開發工作。Board 採用 MQ Arch Lab 的 Git 訊息及代理署名約定，由本頁定義專案規則。採用背景見 [AICF 下游 Git 政策回饋](framework-feedback.md)。

- 有對應 Issue 時採 `feat(#22): ...` 或 `fix(#22,#24): ...`。沒有對應 Issue 時採 `chore(framework): ...` 等小寫責任範圍。依實際工作關聯選擇，避免虛構 Issue 或把部分實作標成結案。
- 類型為 `docs`、`workflow`、`feat`、`fix`、`refactor`、`test`、`chore` 或 `merge`。合併提交由合併工具管理。
- 一筆提交交付一個可檢查的改變。Framework 更新、退役實作、規格決策、基礎設施和個別領域分開。使用者介面和 API 依其所屬能力歸檔。首次加入專案或驗收指令時同時提供它的相依項目。同一行為的實作與直接驗證預設一起提交。例如產品登錄含改名競爭與回條測試，產品待辦另含階層與 Sprint 測試。避免先交付功能又為了區分檔案類型緊接一筆補測試。
- 採測試先行時可先提交測試。記下失敗命令、預期與實際失敗原因，下一筆實作以相同案例確認通過。未探索到測試、環境故障或事後重排歷史都無法證明曾測到預期失敗。
- 可獨立審查的跨入口驗收、事後發現的回歸缺口或測試工具改進仍可單獨提交，說明它防止哪一種錯誤。重整提交時依建置相依排序，核對中間版本引用的檔案已納入版本控制。
- 工作流程提交依序寫 `Why:`、`What:`、`Validation:`、`Workflow:` 四段，各段標題單獨一行。說明動機、實際改變、驗證範圍與結果、實際工作識別。僅在分支頂端驗過的整合結果不可當作中間版本的測試結果。
- 代理協作的提交以 `Co-Authored-By: <runtime> (<model>, <reasoning_effort>) <noreply@provider>` 收尾。使用當次可核實的執行資料，主要執行者列在第一行，其他代理逐行列出並於 runtime 加上 ` Sub-Agent`。重整提交的署名限於可核實的實作及整理工作。正式評估另附符合標題的 `Assessment-Id`。
- 寫入前可用 `node src/Tooling/Git/commits.mjs --file <message-file> --workflow <id> --agent` 檢查完整訊息。用 `node src/Tooling/Git/commits.mjs --range main..HEAD` 檢查分支。加上工作識別及代理旗標可強制檢查相應段落與署名。CI 只檢查新提交可機械判讀的項目，仍須由審查者核實 Issue、代理及驗證說明。
