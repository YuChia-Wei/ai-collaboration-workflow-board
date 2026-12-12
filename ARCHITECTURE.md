# Workflow Board 架構

瀏覽器透過 YARP 取得 React 靜態檔，React、CLI 與 MCP 經同一入口存取 ASP.NET Core Web API。產品、待辦、工作協作、交付、工作紀錄與來源資料各自定義寫入規則。Web API 組裝應用服務，SQLite 保存本機狀態與操作回條。固定來源目錄另由唯讀檔案介面提供。

產品總覽彙整各領域的讀取結果。把 PBI 連到 workflow 時，服務查核產品與卡片版本，再保存當次選取的快照。交付與環境讀回各自記錄證據，可從卡片追到當時的產物與範圍。

[閱讀架構圖](.dev/design/board-architecture.html) · [檢視 Mermaid 與專案路徑](.dev/design/board-architecture.md) · [本機建置與操作](src/README.md)
