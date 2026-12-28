# 在看板讀取工作、證據與審閱草稿

## 閱讀與交接

工作詳情僅能合併同一 WorkflowRef、同一工作修訂的規劃資料與協作上下文。若讀完規劃後有人解除 PBI 關聯，讀取上下文時看到較新修訂，畫面須先重讀，不能拿舊關聯及證據搭配新版任務、審閱或命令。重讀仍不同版時，應提示使用者重新讀取，取得一致快照前不開放操作。

| 讀取對象 | 使用者可觀察到的行為 |
| --- | --- |
| 工作流 | 在同一快照顯示目標、允許與排除範圍、來源觀察、目前承接者、阻礙及下一步。依待開始、進行中、受阻、已完成分欄並保留空欄，其他狀態（含已取消）另列。卡片保留未滿足的前置任務、待決問題與最近交接的阻礙。開啟任務詳情可查指定定義、進度、成果及缺少的證據。關閉後焦點回到卡片，讀取不變更任務。[任務卡與返回操作](../../board-web/adapters/browser.spec.md#從任務或需求接續操作) |
| 工作紀錄與固定來源 | [人工紀錄](../../board-human/workflow/behaviors/commands.spec.md#從畫面建立與接續紀錄)在「步驟」記下執行過程。固定來源快照保留未記錄、延期或歷史完成等原始狀態。開啟來源任務或文件只供查閱，兩種入口均不改變工作流的任務或審閱結果。 |
| 決策、文件與交接 | 可查問題、選項、指定 basis、已有決定，以及交接記錄的已完成、待完成、阻礙、限制、下一步與 artifact refs。讀指定版文件並核對 UTF-8 原文 hash 後才顯示或下載。快照、hash 或版本不符時呈現失敗，保留 missing、forbidden、無資料等差異。工作已完成、workflow 結束、決策已作成、session 終止與人類接受分開呈現，無資料者顯示未知。 |

## 準備並帶走未送出草稿

1. 開啟審閱清單，可篩選 pending 決策或 completed 任務的已記錄成果。開啟一項後依相同 WorkflowRef 及 snapshot 讀取對應 decision revision 或 task definition revision。清單為空時說明沒有項目，不根據完成百分比推定審核結果。
2. 決策可選「建議核准」或「要求修改／補充」，任務成果可選「建議接受成果」或「要求修改／補充」。意見須有非空白內容且長度不超過 4,000。缺意見、選項不適用、project／workflow／對象 ID 不符或版本已變，即無法進入確認。
3. 確認畫面顯示目標、版次、快照、依據與意見。修改意見使舊確認失效。切換項目、頁籤、重讀或離開會提示保留或捨棄本頁草稿；保留或取消提示保有原意見與確認，捨棄才清除。草稿只存在本頁記憶體，並可明確下載。
4. 下載的 `workflow-board/review-draft/1` 保留 `status=unsent`、完整 workflow ref、snapshot revision、target kind／ID／revision、basis、proposed outcome 及 reason。正式送出維持停用；下載不產生 command、receipt、actor、授權或審核歷史。後續接手者需重讀 scope、目前版本與依據。正式接受／退回的業務行為、可信 human 身分另由 [#13](https://github.com/YuChia-Wei/ai-collaboration-workflow-board/issues/13) 與 [#14](https://github.com/YuChia-Wei/ai-collaboration-workflow-board/issues/14) 管理。
