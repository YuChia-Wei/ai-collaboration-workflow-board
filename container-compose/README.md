# 用 Docker 啟動 Workflow Board

需要支援 Linux 容器的 Docker 和 Docker Compose。從 repo 根目錄，在 PowerShell 7 執行：

```powershell
$env:BOARD_GATEWAY_KEY = [Convert]::ToHexString([Security.Cryptography.RandomNumberGenerator]::GetBytes(32))
docker compose -f container-compose/compose.yaml up --build -d
```

開啟 <http://127.0.0.1:5180>。只有 YARP Gateway 發布本機連接埠。頁面及靜態檔轉送到 `http://web:8080`（Nginx），`/api/` 和 `/mcp` 轉送到 `http://board:8080`（Board Web API）。此部署供本機單人使用。Gateway 與 Web API 使用同一把執行期金鑰驗證轉送請求。請保留本機連接埠限制，預設[本機 Agent 入口](../src/BC-Contracts/Board/mcp.md)允許匿名操作。

預設使用 `Planner` 模式。要提供唯讀看板，可在啟動前設定 `$env:BOARD_ACCESS = 'ReadOnly'`。Web API 會拒絕寫入，畫面也會收起編輯操作。

SQLite 資料儲存在 Compose 的 `board-data` named volume。要停止服務並保留資料，在同一個 PowerShell 工作階段執行：

```powershell
docker compose -f container-compose/compose.yaml down
```
