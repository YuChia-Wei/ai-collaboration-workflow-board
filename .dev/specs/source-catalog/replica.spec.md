# 專案的來源副本與任務看板

ExternalSources 的 SourceArchive 管理專案副本。發布新版本只改變指定範圍的副本與回條，不切換唯讀固定目錄，也不替換 [SourceObservation 的產品觀察](../portfolio/product-board.spec.md#外部觀察與工作關聯)。讀者可同時得到完整的原始檔案與部分可辨識的任務。

外部工具持有工作紀錄的寫入權，Board 可保存某一個來源版本，供同一產品的使用者檢索、閱讀任務及核對原始文件。來源可以是 SQLite 邏輯快照，也可以是指定的 Git commit。每次複製的範圍由清單明定。來源的狀態、作者欄位、檔案模式、工作對應及原始位元組都是歷史資料。登記副本不會建立協作流程、改變 task 狀態或移交寫入權。

操作欄位、回覆、雜湊及容量依[來源副本契約](../../../src/BC-Contracts/SourceReplica/README.md)。來源清單查詢另見[來源目錄](queries/catalog.spec.md)。

## 範圍與身分

每一個命令或查詢都指定 `{store_id, namespace:"personal", project_id}`。此參照必須是目前可信任使用者可存取、已登錄的專案。讀取需要 `read`，寫入另需 `plan`。另一個使用者、store 或專案即使有同名來源、workflow 或操作，資料仍各自隔離。瀏覽器須明確選擇專案，不能以「第一個專案」替代缺漏範圍。HTTP、CLI 與 MCP 都受相同限制。

同一副本的 head 由 owner、store、project、source_id 與 workflow_id 界定。已發布的版本再由 source_revision 指定，操作回執則以 owner、store、project 與 operation_id 定位。來源版本是外部識別值，Board 的 revision 是整數並從 0 開始，兩者用途不同。

## 從暫存到發布

| 操作 | 可觀察的結果 |
| --- | --- |
| `replica.begin` | 驗證 manifest 與其 hash、workflow 識別、路徑唯一性及容量。保留額外 metadata。相同來源版本的內容一經接受即固定。 |
| `replica.chunk.put` | 依指定檔案路徑及 index 接收規範 base64 編碼的原始 bytes。每個 chunk 以原始 bytes 驗 hash。整批寫入與回執共用同一結果。空檔案的 chunk 數為零。 |
| `replica.activate` | 按清單與 index 重建所有檔案，核對大小及 hash。完整性及預期 head revision 都通過，才一次發布版本、遞增 head 並保存成功回執。 |

begin 與 chunk.put 不推進 head，讀者只會看到已發布版本。缺件、錯誤 bytes、衝突寫入、並行競爭落敗或交易中斷，都不能用部分資料取代目前已發布的版本。成功發布下一版後仍可指定舊 source_revision 讀回舊內容。檔案路徑使用相對路徑，symlink mode 作為來源資料保存。複製時不追蹤連結。

所有寫入須有 expected_revision 與 operation_id。先比對可信任 principal 與完整命令 digest 的既有回執，再比較 head。相同命令於回應遺失後重送可取得相同結果。重用操作 ID 改內容會衝突，CAS 拒絕也保留結果。CLI 首次發送前保存完整命令，回覆缺少識別或內容不符時保留結果未知。恢復順序為查 `replica.operation.get`、必要時重送原檔，保留原預期版本。

## 發現、讀回與呈現

| 查詢 | 可觀察的結果 |
| --- | --- |
| `replica.capabilities`、`replica.list` | 查閱專案可用操作和精確上限，分頁列出目前已發布的 workflows。游標綁定 owner、store、專案與頁大小。 |
| `replica.read`、`replica.manifest` | 讀回固定版本的 metadata、檔案總數、總 bytes、manifest hash、Board revision，以及分頁檔案清單。以原順序合併可重建完整 manifest。 |
| `replica.file.chunk`、`replica.chunks.read` | 分次或批次取得指定檔案內容。批次在回覆上限內提供已返回和剩餘 refs。讀者須取完剩餘 refs，驗證 chunk hash、檔案大小與 hash、完整 manifest hash。 |
| `replica.board` | 依固定版本的原文與 manifest 產生 task、來源檔、選取位置與識別依據。可讀先前發布而尚未投影的副本。 |
| `replica.operation.get` | 按專案與 operation_id 回報 accepted、rejected 或 unknown，已知操作附原回執。 |

選擇專案後可以開啟固定版本的來源任務看板。卡片保留來源狀態、相依關係與結果，可開原始文件、查看 metadata、驗證並下載固定版本檔案。歷史 `done`、延期、未記錄及未知值分別顯示，原始結果不參與原生任務的狀態轉換。CLI、MCP/plugin 及網頁以同一 `replica.board` 資料為準。

任務來自 JSON、YAML、Markdown frontmatter、workflow 的 tasks/steps 或 manifest metadata。正式 tasks/ 內的定義優先於摘要。無法解析、格式或大小不支援、定義衝突等問題會給出 `projection_complete:false`、問題總數及受限的診斷清單，仍能查閱已辨識卡片和原文。顯示截短另標 `details_truncated`。副本 `complete:true` 只表示原始 bytes 已驗證。分頁以實際回傳卡數推進 offset，直到 `has_more:false`。

## 將一批來源保存為獨立工作區

先預覽指定來源的原生工作、歷史工作和根索引數量。每個單位的身分含種類，兩筆原始識別相同的工作仍可分別查閱。預覽不建立工作區。使用者確認批次指紋後才可開始保存。前後清單、原生修訂、文件身分或內容有矛盾時，不得交付部分工作區，也不得更改來源、既有工作區或把來源任務重播為新工作。

成功交付後，關閉原始來源仍可依版本查閱成果、文件與附件。文字可分段閱讀，空檔與無法解讀的文件應可區別，另存須重新核對原文。查無符合工作時不得顯示先前的任務。重新讀取只更新本份副本的畫面。要取得後續狀態須另行選擇新批次。

[桌面批次工具與隔離方式](../../guides/framework-workspaces.md)提供此操作的實作與重驗入口。可編輯練習區採獨立的合成工作，沒有修改來源或該副本的權限。

## 在「管理與資料 → 來源副本」操作

預設開啟「修訂瀏覽與任務看板」。未發布任何副本時顯示空清單提示。展開「產品識別與權限」可核對目前專案、資料範圍與讀寫權。展開「匯入大小與檔案數限制」可查看服務宣告的限制，讀取失敗時須提示目前使用規格預設值。

- 在「本地 Manifest 與檔案匯入」指定來源版本與檔案。唯讀使用者無法暫存或發布。啟用成功後回到瀏覽頁，選取剛發布的固定版本。回覆遺失時先查原操作，確認已啟用就直接讀回該版。也可在「操作狀態查詢」輸入操作編號，區分已接受、已拒絕和結果未知。
- 來源清單與詳情在寬版並排，在狹窄工作區改為上下排列。當頁卡片的搜尋、原始狀態、來源路徑與每頁筆數控制隨可用寬度換行。切換版面保留所選版本。長識別與限制資訊不應把整頁撐寬。

畫面與驗證範圍見 [FT-S05、FT-S06](../tests/source-catalog/catalog.test-spec.md#ft-s05)。

## 可觀察驗收

1. 專案 A 發布來源版本 X，接著暫存缺少末段的版本 Y。啟用 Y 失敗時，清單仍指向完整的 X。補齊資料並發布 Y 後，指定 X 仍能取得原來的檔案及任務狀態。
2. 同一帳號在專案 B 使用相同 source_id 與 workflow_id。A 的游標不能列出 B 的紀錄，A 的回執也不能證明 B 的操作完成。傳給 replica HTTP 路由的協作命令會遭拒，原生 workflows 和 projects 維持原狀。
3. 啟用已提交但回覆遺失時，用同一 operation_id 查得或重送原回執，head 只增加一次。改用不同 manifest 或收到另一 source_revision 的回應，都不能當成這次操作成功。
4. 同一版本含空檔、二進位附件、已完成任務及一份格式錯誤的任務文件。下載的 bytes 與 manifest 相符，卡片保留原狀態，看板提示部分投影失敗。從 CLI、MCP 與瀏覽器讀回的固定版本卡片一致。
5. 以同名的原生及封存工作建立副本，關閉來源後可分別讀回，索引不計為一件工作。切換篩選和跨頁搜尋後仍能核對選定原檔。另在練習區認領任務並重開，副本的內容和版本不變。
6. 預覽後任一來源版本改變、傳輸中斷、分塊錯置或原文與摘要不符時，不得公布該工作區。既有目的地拒絕覆寫。
