# Board browser 呈現 adapter

## Interface contract and mapping

`EB-10`：列表顯示模式、原始/映射狀態、ID、workflow_kind、owner_skill、task 完成數與文件數。completed+historical done 計入顯示完成數，done 保留「歷史狀態」標示；unparsed tasks 明示只計已辨識任務。filter/search 改變時 offset 回 0，每頁 30；空結果有提示。新 list/detail/document 請求的結果只在其 serial 仍為最新時顯示，避免舊回應覆蓋新 selection。

概覽、任務、文件、日誌、交接、證據分頁均是呈現。來源快照只顯示唯讀操作；來源 entrypoint/locator/task 原文連結保留。Task metadata model/effort 對 human 顯示不適用；來源宣告的 model/effort 不代表可信 Agent。來源完成不代表 Issue/PR/發布/產品驗收完成。

文件選取後才載原文，Board 可選精確 revision、切換 Markdown/raw、追加 revision/rename；僅 optional 文件可 archive。Markdown parse 後 sanitize；禁止 script/style/iframe/object/embed/form/input/img/video/audio 與 style attribute。文字 metadata/raw 需 escape。相對來源連結優先連到保存的 source document；找不到時，以可信 HTTPS repo+commit 建立固定 Git 版本連結；沒有來源則去除 link；外連使用 noopener/noreferrer。不因預覽執行文件中的 command。

`EB-11`：提交前保存完整 pending command 到 sessionStorage。網路斷線、無效 JSON 或 5xx 表示未確認，保留 operation ID/payload，阻止不同新 command 搶用 pending；非未確認錯誤可清 pending，表單輸入仍保留。重試先 GET receipt，404 才 POST 原 command；成功清 pending、刷新列表與 Board detail。CAS conflict 顯示需重新讀取核對，不能自動改 expected_revision 重播。

## Failure contract

EB-11 保留不確定操作、原 operation ID/payload 與輸入；EB-10 的 serial guard 防止舊回應覆蓋新選取。

## Verification expectations

EB-10/11：filters、原狀態、lazy exact revision、sanitize/raw、safe links、stale responses、pending retry/CAS conflict。
