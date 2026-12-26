# 工作紀錄

從 YARP 開啟產品的「管理與資料 → 工作紀錄」。人工紀錄使用目前 Board 的本機使用者，可建立紀錄、依前置關係記下步驟、保存每版文件原文、追加證據與交接。選取「本機可攜紀錄」可在同產品內操作個別 namespace 的步驟、文件、附件與可攜套件。要規劃或認領協作任務，可另開同產品的「工作流」，原分頁會保留紀錄表單。

## 本機可攜紀錄的身分

建立產品後取得產品 GUID。請在 API 的主機環境設定 `Board__WorkRecordBindings__0` 底下的欄位，重新啟動服務。每一組 binding 只適用於所填的產品與 namespace。每位使用者保管自己的隨機 token，伺服器設定保存該 token 的 UTF-8 SHA-256 十六進位值。

| 欄位後綴 | 填入值 |
| --- | --- |
| `__ProductId` | 產品的 GUID |
| `__Namespace` | 可攜資料的 namespace，例如 `demo` |
| `__Principal` | 可區別作者與核准者的穩定名稱 |
| `__TokenSha256` | 隨機 token 的 SHA-256 十六進位值 |
| `__Roles__0`、`__Roles__1` 等 | 每一欄填一個角色，分別為 `read`、`write`、`approve`、`export` |

以另一索引配置獨立審閱者，授予 `approve`。曾撰寫某個 workflow 文件的使用者無法核准該 workflow 的文件。瀏覽器只在目前頁面記憶體維持 token。唯讀部署設定仍適用於 YARP 後所有寫入。

## 從其他工作階段接手

從 `src/` 執行 CLI。以下 PowerShell 範例從隱藏輸入取得憑證。

```powershell
$env:WORKFLOW_TOKEN = Read-Host "工作紀錄 token" -MaskInput
$env:BOARD_PRODUCT_ID = Read-Host "產品 GUID"
dotnet run --project WorkRecords/Presentation/WorkRecords.Client -- list --namespace demo
dotnet run --project WorkRecords/Presentation/WorkRecords.Client -- context --namespace demo --workflow inspection
```

`operation --operation <id>` 讀回操作結果，`export --out <檔案>` 寫出可攜套件，`submit --input <命令 JSON> --outbox <目錄>` 保存未確認命令並核對結果。outbox 使用 Git 管理範圍之外或明確被忽略且未追蹤的目錄。`mcp` 子命令提供 stdio JSON-RPC 的 `workflow_context`、`workflow_command`、`operation_result`。CLI 預設連到本機 YARP 的 5180 埠，其他連接埠可用 `--base` 指定。

## 匯出與還原

在來源產品匯出單一 namespace。選取另一個產品中尚未寫入的同名 namespace，以該產品的**新 binding** 登入，載入套件後執行預檢。預檢在記憶體核對命令、權限、修訂、回條、作者內容與附件。確認還原時，服務在同一筆 SQLite 交易寫入、讀回並驗證，成功後才提交。每一份歷史角色對應都保存在套件裡，目標產品的目前權限由其主機設定決定。

[可攜契約](../BC-Contracts/WorkflowPortable/README.md) · [本機紀錄測試](../Tests/WorkRecords/WorkRecords.Tests/WorkRecordScenarios.Archive.cs)
