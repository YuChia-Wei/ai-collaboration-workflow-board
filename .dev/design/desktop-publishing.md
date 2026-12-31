# .NET 桌面版的本機封裝與驗收

[建置及啟動](../../src/README.md) · [封裝程式](../../src/Tooling/Desktop/publish.mjs) · [效能量測](desktop-performance.md)

每個作業系統和 CPU 架構各建一份 **Release 自含式資料夾與 ZIP**。直接開啟桌面程式就能使用 SQLite，不必由使用者啟動 Node.js、Web API、Gateway、瀏覽器或資料庫服務。這裡的「自含式」指封裝所需的 .NET runtime，仍需相容的作業系統、字型與圖形環境。未使用裁剪、單檔解壓或 Native AOT。詳見 [.NET 發行說明](https://learn.microsoft.com/en-us/dotnet/core/deploying/)。

## 從 GitHub Actions 下載測試包

登入 GitHub 後，開啟 [Desktop test builds](https://github.com/YuChia-Wei/ai-collaboration-workflow-board/actions/workflows/desktop.yml)。選擇要測試的提交，在該次執行的摘要按平台下載 ZIP。每個平台單獨執行桌面測試、封裝及解壓檢查。摘要提供提交識別及 ZIP 的 SHA-256，可在 Mac 用 `shasum -a 256 WorkflowBoard-osx-arm64.zip` 核對。請使用對應該次建置的雜湊。

| 主機 | 要選的檔案 |
| --- | --- |
| Mac，關於這台 Mac 顯示 Apple 晶片 | `WorkflowBoard-osx-arm64.zip` |
| Mac，關於這台 Mac 顯示 Intel 處理器 | `WorkflowBoard-osx-x64.zip` |
| Windows，Intel 或 AMD | `WorkflowBoard-win-x64.zip` |
| Windows，Arm64 | `WorkflowBoard-win-arm64.zip` |
| Linux，x86_64 或 aarch64 | `WorkflowBoard-linux-x64.zip` 或 `WorkflowBoard-linux-arm64.zip` |

完整解壓縮一次。Mac 從 Finder 開啟 `Workflow Board.app`，Windows 執行 `WorkflowBoard.Desktop.exe`，Linux 執行 `./WorkflowBoard.Desktop`。Mac 測試包未經 Developer ID 簽章或 Apple 公證，系統可能攔截。先核對來源與雜湊，保留系統保護設定。首次可用「建立範例產品」驗證，再關閉並重開檢查資料。

[建置流程](../../.github/workflows/desktop.yml)使用手動觸發，產物預設保留 30 天。有寫入權限的人可選 **Run workflow** 和 `main` 重新建置。每次建置的下載連結都不同。[GitHub 下載說明](https://docs.github.com/en/actions/how-tos/manage-workflow-runs/download-workflow-artifacts)

## 2026-12-29 外部 Sprint 本機測試包

本機分支 `feature/local-sprint-connectors` 基於 `9ab0f499420a43cc6f1961621da4e142cbc00a84`。這次以工作區內尚未提交的程式碼建置。比對儲存庫與 RAM disk 副本共 391 份 `src/` 檔案一致。使用 SDK 11.0.101、.NET 10.0.16 與 Avalonia 12.2.2，僅發行 Windows x64 自含式 Release。使用方式見[隨包指南](../../src/Clients/WorkflowBoard.SprintCli/README.md)。

| 本機 ZIP | 檔案數 | ZIP 位元組 | SHA-256 |
| --- | ---: | ---: | --- |
| `WorkflowBoard-Sprints-win-x64.zip` | 255 | 50,749,002 | `389f968400df76bc2ceeab28704f401e7c2e757d935399f4d8449e4cb939ba6d` |

在隔離的 `src/` 執行 `npm run build` 和 `npm test`。建置零警告與零錯誤，353 項 .NET 測試、34 個專案的相依檢查、54 項 Node 測試和 15 組 .NET 參考實作的整合驗收通過。使用 NuGet 弱點資料檢查桌面及 Sprint CLI 的直接與間接套件，這次未列出已知弱點。這些數字包括既有產品的回歸測試。未執行託管 CI。

以[封裝程式](../../src/Tooling/Desktop/publish.mjs)建置，完整解壓 114,134,710 位元組並逐檔比對 SHA-256。測試程序移除 PATH 中的 .NET，將 DOTNET_ROOT 指到不存在的目錄。以 `BOARD_TEST_SPRINT_EXE` 指向解壓的 `wb-sprint.exe`，重跑[兩項 CLI 測試](../../src/Tests/ExternalSources/sprint-cli.test.mjs)。用 Windows UI Automation 分開操作輕量與完整入口，從桌面建立 #101 的兩個 BE 子 Task，從另一程序以 CLI 讀到相同的 #203、#204。兩者皆從解壓位置載入 coreclr，輕量入口未載入 e_sqlite3。量測另見[外部 Sprint 測試](desktop-performance.md#external-sprint)。

本機驗證使用合成工作項目、替身 HTTP 回覆與替身認證庫，沒有登入真實來源、讀取或寫入真實認證。公司網路、企業憑證、代理驗證、Windows 認證原則、工作項目自訂規則、真實寫入及通知均待目標主機確認。此包未簽章。

## 2026-12-29 本機測試包

來源為 `feature/dotnet-desktop-baseline`，Git 的 `src` 目錄樹為 `ad6808d5d56af4d9ba1e747a2346635d58b72749`，可用 `git rev-parse HEAD:src` 比對。建置機為 Windows x64，SDK 11.0.101，自含 .NET 10.0.16 和 Avalonia 12.2.2。以下雜湊只識別本次 ZIP，重新建置時仍須另行記錄。

| WorkflowBoard 測試包 | 檔案數 | ZIP 位元組 | SHA-256 |
| --- | ---: | ---: | --- |
| `WorkflowBoard-win-x64.zip` | 248 | 50,510,059 | `bab2bbd256158cf551b8c5e200ed551f14467b0ebd30b696254c0ea44e245e99` |
| `WorkflowBoard-osx-arm64.zip` | 248 | 47,973,870 | `22c4fbd103e8086d277a580c4d254e1817455c6dc1813f30763b3d91a29076ef` |
| `WorkflowBoard-osx-x64.zip` | 248 | 50,319,229 | `348683e90383ad90211431bb833c098e0a6d03720625fe203f2d136e07f33062` |
| `WorkflowBoard-linux-x64.zip` | 247 | 48,083,395 | `0d2a0de083f06ba6b3be6b2758dd09f3a6f1738a909a80d69fdfc95a92333e74` |

四個 ZIP 的每個檔案都解壓讀取並以 SHA-256 與發行目錄逐一核對，另驗證主程式執行權限、SQLite 原生函式庫以及兩份 Mac 套件的 Info.plist 位置。發行目錄可能含原生套件帶來的 PDB，ZIP 會略過這些除錯符號。Windows 套件以同一份發行目錄重新打包，排除 SkiaSharp 及 HarfBuzzSharp 的 PDB 後由 77,171,776 降為 50,510,059 位元組。

Windows 從最終 ZIP 解開測試。將測試程序的 PATH 移除 .NET 路徑，DOTNET_ROOT 指向沒有安裝 runtime 的位置。空工作區開啟一次，另以同一份 12 產品、96 張卡片的合成資料開啟兩次。這三次視窗都能回應，後兩次標題正確顯示「診所 01」。確認 coreclr 及 e_sqlite3 均從解壓資料夾載入，檢查時未發現該程序的 TCP 監聽埠，三次正常關閉並回傳 0。機器本身裝有開發工具，這項檢查不涵蓋乾淨作業系統安裝或完整網路活動。macOS 和 Linux 尚待對應機器實測。

## 在建置機產生測試包

目前 Windows 封裝同時發行 `WorkflowBoard.Desktop.exe`、`WorkflowBoard.Sprints.exe`、`wb-sprint.exe` 和 [SPRINT-README.md](../../src/Clients/WorkflowBoard.SprintCli/README.md)。兩個視窗入口使用同一個桌面組件，輕量入口等同 `WorkflowBoard.Desktop.exe --sprints`，採軟體繪圖並跳過原生產品工作區。桌面與 CLI 共用同一份 .NET runtime。只有 Windows 套件包含這個 CLI。使用 `--no-restore` 前兩個專案都需完成指定 RID 的還原。檢查 ZIP 時，在空白資料夾解開，使用獨立的 `--data-dir` 與相應的 `--profile` 驗證桌面和 CLI 對同一份模擬資料的讀回。正式來源需各別驗收。

從 `src/` 執行。使用能還原本專案的 .NET SDK、Node.js 22.13 以上和對應 RID 的執行階段套件。替換 `<output>` 為指定的輸出父目錄。先核對建置來源、暫存、工具快取、建置中間檔和輸出目錄。這個命令會執行 `dotnet publish`，也會用到專案的 `obj/` 與 `bin/`。本專案的 Windows 大量寫入與驗證使用已確認的 RAM disk 副本。

```text
node Tooling/Desktop/publish.mjs --rid win-x64 --output <output>
node Tooling/Desktop/publish.mjs --rid osx-arm64 --output <output>
node Tooling/Desktop/publish.mjs --rid linux-x64 --output <output>
```

`--rid` 另接受 `win-arm64`、`osx-x64` 和 `linux-arm64`。可傳入 RID 不代表該平台所有原生相依項都能還原，或已經在該平台驗收。預設執行還原，若同一份來源和建置路徑已完成相符 RID 的自含式還原，可附加 `--no-restore`。

同一輸出父目錄可以放不同 RID。同名資料夾或 ZIP 已存在時程式會停止，重試請使用新目錄。只封裝到新建的資料夾，不讀取桌面使用者資料。成功時最後一行輸出 JSON，含 RID、主程式、ZIP、檔案數、ZIP 位元組數與 SHA-256。交付測試包時記下來源版本、建置環境與各檔案雜湊。完整解開 ZIP 再啟動，勿只取出主程式。

| 目標範例 | ZIP 解開後的入口 | 驗證重點 |
| --- | --- | --- |
| Windows x64 | `WorkflowBoard-win-x64/WorkflowBoard.Desktop.exe` | 檔案總管啟動，無額外執行環境提示，名稱、輸入法及縮放正常 |
| Apple Silicon | `Workflow Board.app` | 使用保留 Unix 權限的解壓工具，核對 `Contents/Info.plist` 與 `Contents/MacOS/WorkflowBoard.Desktop`，從 Finder 開啟 |
| Linux x64 | `WorkflowBoard-linux-x64/WorkflowBoard.Desktop` | 使用相容的 glibc 桌面，核對執行權限、X11 或 XWayland、系統字型與中文輸入 |

ZIP 中主程式採 `0755`，一般資料採 `0644`。Windows 交叉建置時請帶走 ZIP，直接複製 NTFS 中的資料夾可能遺失 Unix 執行權限。macOS 使用 [Avalonia 的應用程式包配置](https://docs.avaloniaui.net/docs/deployment/macos/)，這一版以 `io.github.yuchia-wei.workflowboard.desktop` 為測試識別，版本讀自本次發行的相依資訊。Linux 平台條件見 [Avalonia 桌面指引](https://docs.avaloniaui.net/docs/platform-specific-guides/linux)。實際最低版本仍需依 [.NET 與系統相容條件](https://learn.microsoft.com/en-us/dotnet/core/install/)及[控制項支援範圍](https://docs.avaloniaui.net/docs/supported-platforms)在目標裝置確認。

## 收到套件後如何判斷可用

1. 核對 ZIP 雜湊、位元數與目標平台。跨平台建置成功只代表產物可生成。
2. 在乾淨裝置解開至新目錄，斷網後開啟。以獨立資料空間建立產品、加入需求、關閉程式，再開啟同一份空間核對名稱、卡片與修訂。保留執行紀錄。
3. 兩窗開啟同一份產品，確認先改名的一窗成功，另一窗的過期修訂遭拒，原本輸入可找回。測試資料與正式工作目錄分開。
4. 分平台記下作業系統、架構、初次啟動、文字輸入、鍵盤可操作性、錯誤與任何缺少的原生函式庫。通過基本動作後再跑[桌面效能量測](desktop-performance.md)。

封裝工具沒有新增 Windows 程式碼簽章、macOS Developer ID 簽章、公證、安裝器或自動更新。對外分發前須處理相應平台的信任與簽署流程，參考 [Apple 公證說明](https://developer.apple.com/documentation/security/notarizing-macos-software-before-distribution)。不得用關閉安全檢查來替代驗收。
