# Board 的 AICF 開發工具

[技能與協作規則](AGENTS.md#installed-skills) · [Python 與 PyYAML](#python-與-pyyaml) · [維護與復原](#維護與復原) · [歷次安裝與升級紀錄](.dev/guides/framework-installation-history.md)

## 目前安裝 v0.25.1（2026-12-13）

[AICF v0.25.1](https://github.com/YuChia-Wei/ai-collaboration-framework/releases/tag/v0.25.1) 的來源 commit 為 `d1d53c7204f9c59d44e0791185b14d880ed0ba17`。
[專案選配](.ai/project/installation.json) 包含 18 個技能、Codex adapter 0.2.0、original naming、
`dotnet@0.3.13` 和 `engineering-common@0.4.6`。Bindings 為空，未初始化子代理政策。

[v0.25.0](https://github.com/YuChia-Wei/ai-collaboration-framework/releases/tag/v0.25.0) 起可選用的
[`ui-ux-designer@0.1.0`](.agents/skills/ui-ux-designer/SKILL.md) 現用於 [Board 的 Web 設計與審查](.dev/standards/development.md#web-介面設計與審查)。
這次以同一份 v0.25.1 正式包追加選配，新增 6 個受管檔案，保留原 247 個，沒有移除。
`inspect` 回報 `managed-bytes-consistent`，253 個檔案逐一符合清單。官方 reader 讀回 96 個資源、0 個 bindings。
[Lock](.ai/framework.lock) SHA-256 為 `49ea7cb80bb7034de2426096531f6ca563d90656e304afeb06a1ce4cbe55de96`。

## Python 與 PyYAML

Board 的[本機啟動](README.md#本機啟動)和 [`ai-context-auditor` 的文件稽核](.ai/core/skills/ai-context-auditor/skill-package.yaml)都不需要 Python。
執行技能時，依該技能 `skill-package.yaml` 的 `runtime` 與 `for_operations` 核對相依套件。
下列 PowerShell 範例適用於 **AICF 0.25.1 安裝器**，需要 Python 3.11 以上與 PyYAML 6.x。

先用 `uv` 尋找已安裝的直譯器。若已知維護用虛擬環境的位置，將 `$PythonRequest` 設為該環境的絕對目錄。
用同一個執行檔核對套件位置和隔離模式下實際載入的模組。

```powershell
$PythonRequest = '>=3.11'
$PythonExe = $null
$Candidate = uv python find --no-python-downloads $PythonRequest
if ($LASTEXITCODE -eq 0 -and $Candidate) {
    uv pip show --python $Candidate PyYAML
    if ($LASTEXITCODE -eq 0) {
        & $Candidate -I -B -c 'import sys, yaml
print(sys.executable, sys.version, yaml.__file__, yaml.__version__)
sys.exit(sys.version_info < (3, 11) or not yaml.__version__.startswith("6."))'
        if ($LASTEXITCODE -eq 0) { $PythonExe = $Candidate }
    }
}
if (-not $PythonExe) { uv python list --only-installed }
```

通過後，後續安裝命令都用 `& $PythonExe -I -B`。若變數為空，從列出的直譯器或已知虛擬環境另選路徑，再跑一次檢查。
若找不到 `uv`，先用 `Get-Command uv -All` 核對 PATH，仍可用已知的直譯器絕對路徑做相同的匯入檢查。
缺少 `python3` 命令或單一環境缺套件，都不足以判定整台機器無法執行。
若現有環境都不符，列出已查過的版本和缺件，再依授權用 `uv venv` 與 `uv pip install --python` 準備隔離環境，避免修改全域安裝。

## 維護與復原

1. 依目標版本的發布包核對來源、雜湊與配套引擎。保留舊選配、lock 及復原資料，在專案外準備候選選配和工作目錄。
2. 依序執行 `derive-subset`、`inspect`、`plan`。核對受保護輸入、客製內容、衝突和移除項目。發現漂移或中斷紀錄時先釐清原因。
3. 取得授權並確認受影響的工作階段、工具和外部寫入者已停用後，依原計畫雜湊執行 `apply`。不要手改受管檔案或 lock。
4. 再跑 `inspect`，核對 lock、選配、實際入口與專案自有文件。另用 `read_installed_resources` 確認知識包可讀。

若操作中斷，先停止相關寫入，保留 marker，使用該次操作的原始引擎、pin 和 journal 復原。
