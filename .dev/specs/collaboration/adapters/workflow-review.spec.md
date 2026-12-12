# 在看板讀取工作、證據與審閱草稿

## 閱讀與交接

工作詳情僅能合併同一 WorkflowRef、同一工作修訂的規劃資料與協作上下文。若讀完規劃後有人解除 PBI 關聯，讀取上下文時看到較新修訂，畫面須先重讀，不能拿舊關聯及證據搭配新版任務、審閱或命令。重讀仍不同版時，應提示使用者重新讀取，取得一致快照前不開放操作。

| 讀取對象 | 使用者可觀察到的行為 |
| --- | --- |
| 協作 workflow | 在同一快照顯示 goal、允許與排除範圍、來源觀察、目前承接者、阻礙及下一步。以 tasks 的 pending、in_progress、blocked、completed 分欄並保留空欄，有其他狀態（含 cancelled）時另外列出。卡片保留未滿足前置、待決問題與最近交接的阻礙。可展開指定工作定義與成果，顯示缺證據，收合後焦點回到卡片。讀取不變更 task。 |
| 手動 Board 與來源紀錄 | 手動且可編輯的空 workflow 可從看板新增工作；終態不提供該操作。唯讀 source snapshot 保留原始狀態（例如沒有紀錄、deferred、歷史 done），可開啟來源任務；保留來源紀錄的顯示、文件與編輯權限邊界。人工紀錄 的其餘行為見 [Board browser 規格](../../board-web/adapters/browser.spec.md)。 |
| 決策、文件與交接 | 可查問題、選項、指定 basis、已有決定，以及交接記錄的已完成、待完成、阻礙、限制、下一步與 artifact refs。讀指定版文件並核對 UTF-8 原文 hash 後才顯示或下載。快照、hash 或版本不符時呈現失敗，保留 missing、forbidden、無資料等差異。工作已完成、workflow 結束、決策已作成、session 終止與人類接受分開呈現，無資料者顯示未知。 |

## 準備並帶走未送出草稿

1. 開啟審閱清單，可篩選 pending 決策或 completed 任務的已記錄成果。開啟一項後依相同 WorkflowRef 及 snapshot 讀取對應 decision revision 或 task definition revision。清單為空時說明沒有項目，不根據完成百分比推定審核結果。
2. 決策可選「建議核准」或「要求修改／補充」，任務成果可選「建議接受成果」或「要求修改／補充」。意見須有非空白內容且長度不超過 4,000。缺意見、選項不適用、project／workflow／對象 ID 不符或版本已變，即無法進入確認。
3. 確認畫面顯示目標、版次、快照、依據與意見。修改意見使舊確認失效。切換項目、頁籤、重讀或離開會提示保留或捨棄本頁草稿；保留或取消提示保有原意見與確認，捨棄才清除。草稿只存在本頁記憶體，並可明確下載。
4. 下載的 `workflow-board/review-draft/1` 保留 `status=unsent`、完整 workflow ref、snapshot revision、target kind／ID／revision、basis、proposed outcome 及 reason。正式送出維持停用；下載不產生 command、receipt、actor、授權或審核歷史。後續接手者需重讀 scope、目前版本與依據。正式接受／退回的業務行為、可信 human 身分另由 [#13](https://github.com/YuChia-Wei/ai-collaboration-workflow-board/issues/13) 與 [#14](https://github.com/YuChia-Wei/ai-collaboration-workflow-board/issues/14) 管理。
