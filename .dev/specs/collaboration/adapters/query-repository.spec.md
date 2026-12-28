# 協作 query snapshot adapter

## Interface contract and mapping

`BA-06` 涵蓋 find、context、context.page、task.read、decision.read 及 document.read。任務與決策點讀及後續頁均須回到原快照，該版已變動時回 `snapshot_expired`。文件依指定版次與雜湊讀取，即使工作後來有新修訂，也可讀回原文。游標須綁定授權資料空間、產品、查詢或工作與頁面位置。本機 SQLite 保存不透明游標與讀取條件，服務端重新核對每次查詢。[協作 HTTP 契約與憑證綁定](../../../../src/BC-Contracts/Collaboration/README.md)

## Failure contract

不能維持 pinned revision 時回 snapshot_expired，不以新 revision/版次代替。Owner/store/target 與 point-read refs 需驗證。

## Verification expectations

BA-06：同 revision pagination/point reads、expired/缺失、精確版次、owner/store隔離、不得廣告未實作capability。
