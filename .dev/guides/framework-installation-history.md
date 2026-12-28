# Board 的 AICF 安裝與升級歷史

[現行版本、Python 環境與維護流程](../../FRAMEWORK-INSTALLATION.md) · [開發文件索引](../README.md)

以下按版本保留當時的選配、操作、復原紀錄與驗收限制。各節中的「目前」指當次操作。
舊版路徑與相依版本只適用於該次紀錄。專案內的相對連結開啟目前工作樹的檔案。

## v0.25.1 追加 Web 設計技能（2026-12-13）

以同一份 [AICF v0.25.1 正式包](https://github.com/YuChia-Wei/ai-collaboration-framework/releases/tag/v0.25.1)加裝
[`ui-ux-designer@0.1.0`](../../.agents/skills/ui-ux-designer/SKILL.md)，用於 [Board 的 Web 設計與審查](../standards/development.md#web-介面設計與審查)。
選配從 17 個技能增至 18 個，新增 6 個受管檔案，原 247 個保持不變。
`inspect` 回報 `managed-bytes-consistent`，官方 reader 讀回 96 個資源、0 個 bindings。
追加後的 lock SHA-256 為 `49ea7cb80bb7034de2426096531f6ca563d90656e304afeb06a1ce4cbe55de96`。

## v0.25.1 首次升級（2026-12-13）

從 v0.25.0 升級至 [AICF v0.25.1](https://github.com/YuChia-Wei/ai-collaboration-framework/releases/tag/v0.25.1)，來源 commit 為 `d1d53c7204f9c59d44e0791185b14d880ed0ba17`。
當時沿用 17 個技能，更新其中 10 個，`ai-context-auditor@0.1.1` 保持原版。沿用 Codex adapter 0.2.0、original naming 和空的 bindings。
知識包更新為 `dotnet@0.3.13` 和 `engineering-common@0.4.6`。未初始化子代理政策。

核對官方 ZIP、校驗檔、release manifest、412 個封存成員與 engine pin 的 29 個檔案後，
以同版引擎新增 10 個、更新 47 個、保留 190 個受管檔案，沒有移除。選配檔只更新 catalog 的三個欄位。
套用後 `inspect` 回報 `managed-bytes-consistent`，逐檔核對 247 個受管檔案與 17 個 Codex 入口。
官方 reader 讀回 96 個資源、0 個 bindings。
追加 Web 設計技能前的 lock SHA-256 為 `1b479634c61916c781737f74ec73eb17acd8273a7b435750aadf6882fba39780`。

## v0.25.0 升級歷史（2026-12-12）

Board 從 v0.24.2 升級至 [AICF v0.25.0](https://github.com/YuChia-Wei/ai-collaboration-framework/releases/tag/v0.25.0)，來源 commit 為 `9c05034add792c1fe28f1a22e82080ab5073ce8c`。
[專案選配](../../.ai/project/installation.json) 保留原有 16 個技能，新增
[`ai-context-auditor@0.1.1`](../../.agents/skills/ai-context-auditor/SKILL.md)，共 17 個。
沿用 Codex adapter 與 original naming。選配知識為 `engineering-common@0.4.5`
和 `dotnet@0.3.11`，`bindings: []`。稽核與前後比對只讀取指定範圍，文件修正另依授權執行。

本次核對官方 ZIP、sidecar、release manifest、engine pin 和封存成員雜湊。
安裝計畫新增 7 個、更新 44 個、保留 186 個受管檔案，沒有移除。
套用後 `inspect` 回報 `managed-bytes-consistent`，另以
[lock](../../.ai/framework.lock) 核對全部 237 個檔案與選配檔。
本次 lock SHA-256 為 `3e96dd56b2a232ec3d4fa96e6bbe70f02a23213d9c4ea294383ea701f661d2b1`。

## v0.24.2 升級歷史（2026-12-11）

從 v0.23.1 升級至正式 v0.24.2，來源 commit 為 `f9fe9f5a1ae39e7f0192f98f2b38394737b7e129`。沿用 16 個 skills、Codex adapter 與 original naming，選配 `engineering-common@0.4.4`、`dotnet@0.3.9`，bindings 為空。[官方 Release](https://github.com/YuChia-Wei/ai-collaboration-framework/releases/tag/v0.24.2) · [專案選配](../../.ai/project/installation.json)

本機以 release manifest、sidecar、engine pin 和成員雜湊校驗封存檔，再使用同版引擎 derive、inspect、plan、apply、inspect。計畫新增 63 個、更新 52 個、保留 115 個受管檔案。安裝後 230 個檔案為 `managed-bytes-consistent`。官方 reader 以 lock SHA-256 `c9d743967cc78fbbe5c9c33c1abb7c2310720f50b6a3feb4df8c6dafaea8074e` 讀回 94 個資源和 0 個 bindings。

## v0.23.1 升級歷史（2026-11-21）

Workflow Board 直接從 v0.20.1 升級至正式
[v0.23.1](https://github.com/YuChia-Wei/ai-collaboration-framework/releases/tag/v0.23.1)，
來源 commit 為 `5616b9236ab15cf41d16e16eca79f9171e039f3d`。
原 `ddd-ca-hex-architect` 已退役，選配 `domain-model-designer` 和
`software-architect` 接續既有領域建模與架構用途。其餘 skill ID 沿用。
選擇為 Codex、original naming、`engineering-common`、`bindings: []`。

| 套件 | 版本 |
| --- | --- |
| adr-author | 0.1.0 |
| ai-context-init | 0.2.6 |
| code-reviewer | 0.2.17 |
| diagnostic-analyst | 0.1.0 |
| domain-model-designer | 0.1.12 |
| lesson-author | 0.2.0 |
| local-change-implementer | 0.2.19 |
| pr-author | 0.1.2 |
| problem-frame-author | 0.1.0 |
| requirement-author | 0.2.6 |
| slice-implementer | 0.2.19 |
| software-architect | 0.1.12 |
| software-development-orchestrator | 0.5.0 |
| spec-author | 0.3.3 |
| spec-compliance-validator | 0.1.0 |
| test-designer | 0.4.15 |
| engineering-common | 0.4.3 |
| Codex adapter | 0.1.0 |

專案選配儲存在 [.ai/project/installation.json](../../.ai/project/installation.json)。
安裝器將原 `.ai/custom/` 搬到 `.ai/project/`，保留
[初次採用證據](../../.ai/project/adoption-evidence.json) 的原始位元組。
Codex 入口位於 `.agents/skills/<id>/SKILL.md`。`.ai/framework.lock`
記錄受管清單並綁定新路徑的選配檔。既有 Board 協作規則與初始化沿用。

### 本機升級驗證

- GitHub 資產、sidecar 與 release manifest 的 ZIP SHA-256 相符，並逐檔核對了
  378 個封存成員。計畫為 19 新增、53 更新、5 移除與 95 相同的受管檔案。
- 安裝器回報 `directory-drift` 後，使用同一份 engine、pin 與原 journal
  執行 `recover finish` 完成。最終 `inspect` 確認 167 個受管檔案
  `managed-bytes-consistent`，安裝前後 285 個其餘既有 tracked
  檔案的 raw SHA-256 相符。
- 官方 reader 讀回 36 個 resources、0 bindings。已安裝的 `adr-author explain`
  回報 `succeeded`，`mutation_state` 為 `none`。
- 本機協作試行 `start → validate → resume` 完成。來源快照讀取新路徑的
  選配檔，並記錄 `software-development-orchestrator@0.5.0` 與
  `slice-implementer@0.2.19`。試行執行的 `npm test`、`npm run build` 與
  `npm run validate` 均通過，另有 5 項 `npm run test:tooling` 檢查通過。
- 新 Codex 對話的自動 skill discovery 留待實際載入時確認。

Lock SHA-256 為
`f9b92e77f2ad3cb98852d55c8faf2bb0ed9cfb5f8bce10853fbd67ed845dc676`。
原始封存檔、計畫、回應與本次復原紀錄存放在 RAMDISK
`F:\wb-aicf-0231-20261121`。

## v0.20.1 升級歷史（#18，2026-10-20）

依 owner「開始處理」授權，從 v0.19.1 直接升級至正式
[v0.20.1](https://github.com/YuChia-Wei/ai-collaboration-framework/releases/tag/v0.20.1)。
來源 commit 為 `fba2f031f1c969cd5788af924e307ffebf553422`。
原 15 項 skill 選配保留；依該版手冊將退役 ID
`bdd-gwt-test-designer` 明確替換為 `test-designer`，沒有安裝 alias。

| 套件 | 當時版本 |
| --- | --- |
| adr-author | 0.1.0 |
| ai-context-init | 0.2.1 |
| code-reviewer | 0.2.4 |
| ddd-ca-hex-architect | 0.3.1 |
| diagnostic-analyst | 0.1.0 |
| lesson-author | 0.2.0 |
| local-change-implementer | 0.2.5 |
| pr-author | 0.1.0 |
| problem-frame-author | 0.1.0 |
| requirement-author | 0.2.1 |
| slice-implementer | 0.2.5 |
| software-development-orchestrator | 0.3.2 |
| spec-author | 0.2.0 |
| spec-compliance-validator | 0.1.0 |
| test-designer | 0.4.1 |
| engineering-common | 0.3.0 |
| Codex adapter | 0.1.0 |

選擇仍為 Codex、original naming、`bindings: []`；未新增知識包、
sub-agent profiles、Claude、`user-story-author` 或 `workflow-records`。
測試設計與 formal-test specification 由 `test-designer` 負責；
`spec-author` 保留 production／entity／adapter 規格責任。
既有初始化與 Board 自有規則保留，未重新初始化專案或採納 normative rules。

### 升級驗證

- 正式 ZIP SHA-256：
  `e60b53e83e89ee3742e5ff4b20b5a28037ffef3cf8b12817dcb40c869b89be80`；
  sidecar、release manifest 相符，481 個封存內容成員及 23 個 engine pin
  成員逐檔核對成功。
- 使用同一封存檔 derive、inspect、plan、apply、inspect。升級前沒有
  managed drift；預覽與套用皆為 22 add、43 change、6 remove、88 unchanged，
  沒有 unknown collision；最長操作路徑 168 UTF-16 code units。
- 移除項目為舊測試設計 skill／entry，以及轉移至 `test-designer` 的
  formal-test template。最終 153 個 managed files 通過
  `managed-bytes-consistent`。
- Installer 套用前後比對 219 個其他既有 tracked files，全數 bytes 相符。
  隨後僅另行更新 AGENTS、README 與本頁的目前版本／路由與驗收資訊。
- 公開 `read_installed_resources` 以實際 lock hash 讀回 33 個 resources、
  0 bindings；這是資源可讀取證據，不表示全部知識已採納。
- 已讀取並依新版 `software-development-orchestrator@0.3.2` 接續本次工作。
  Installed `adr-author explain` 實際執行 succeeded、mutation none；
  未建立 ADR store。第一次沿用歷史 request 的雙重反斜線路徑遭拒，
  改用有效絕對路徑的新 request 後成功，失敗輸出保留。
- 本次為 Windows／Python 3.13.14／PyYAML 6.0.3。沒有執行應用程式
  測試、build、全套安裝矩陣、跨平台或中斷復原試驗；沒有產品程式變更。
  新 session 自動 skill discovery 尚未驗證，直接讀取新版 entry 不替代此證據。

本次 lock SHA-256：
`69dda105328c8904d5b5f50a84f2357022898b4dfc1ae8b9e0e97fc0f6f61eb7`。
持續綁定的 project input 只有 `.ai/custom/installation.json`，不把一般
產品與文件檔案加入知識 reader 的永久 hash 前置。

原始套件、before snapshot、requests/responses、精確 plan 與讀取結果保留在
本機 `C:\wb-fw0201`；operation journal 位於
`C:\wb-fw0201\recovery\i-85a5626e3b3aedf1e2b9c9771ef1a65c`。
這些是本機操作證據，未宣稱為 GitHub 附件。
必要時依 [v0.20.1 復原手冊](https://github.com/YuChia-Wei/ai-collaboration-framework/blob/v0.20.1/docs/recovery.md)
綁定原 operation 與當前 hashes；不刪 marker、不手改 lock，
已完成操作不能直接當成任意降版工具。

本節證明本機升級與上述操作；Git 整合、hosted CI、Issue 關閉與部署
須另有實際結果。#18 → #16 CLI → #17 MCP 的執行順序不變。

## v0.19.1 安裝與初始化歷史（#9）

以下保留當時的版本、驗證與維護紀錄。目前安裝狀態見[現行指引](../../FRAMEWORK-INSTALLATION.md)。

2026-10-12 依專案擁有者指示完成選配安裝。來源為正式發布的
[Framework v0.19.1](https://github.com/YuChia-Wei/ai-collaboration-framework/releases/tag/v0.19.1)，
來源 commit：`42b99e954e3d6fbf595075a079357f0ce1df057f`。
此頁記錄 Board 的開發工具採用；不更動 Board 產品版本、部署或資料模型。

2026-10-13 追加 `ai-context-init@0.2.0` 並執行其指令型 `initialize`，
目前為 15 個 skills、engineering-common 與 Codex adapter。首次 #9
安裝的歷史驗收保留於下方；它與本次追加／初始化的結果分開。

### 精確選擇

| 套件 | 版本 | 用途 |
| --- | --- | --- |
| ai-context-init | 0.2.0 | 建立協作起點與 factual refresh |
| requirement-author | 0.1.0 | 需求與驗收條件 |
| spec-author | 0.1.0 | production／entity／adapter／formal-test 規格 |
| problem-frame-author | 0.1.0 | 問題與系統邊界 |
| ddd-ca-hex-architect | 0.2.0 | 領域、架構與依賴方向 |
| bdd-gwt-test-designer | 0.2.0 | 行為情境與測試設計 |
| diagnostic-analyst | 0.1.0 | 問題診斷 |
| local-change-implementer | 0.2.0 | 局部修改 |
| slice-implementer | 0.2.0 | 行為 slice 實作 |
| code-reviewer | 0.2.0 | 缺陷審查 |
| spec-compliance-validator | 0.1.0 | 規格與實際證據對照 |
| software-development-orchestrator | 0.2.0 | 適用階段選擇與交接 |
| pr-author | 0.1.0 | PR 內容與操作 |
| adr-author | 0.1.0 | 架構決策紀錄 |
| lesson-author | 0.2.0 | 有證據的觀察與經驗 |
| engineering-common | 0.1.0 | 共通工程、領域語言、GWT 交接及操作指引 |
| Codex adapter | 0.1.0 | 14 個原始名稱 runtime entries |

不選 ai-context-auditor、ai-context-governance、local-backlog、dotnet-backend、Claude adapter 或
sub-agent profiles。五個工程 skills 的 .NET optional coverage 因未選套件而
`unavailable`，不會自動補安裝。必要 package dependencies 為空；不需要 .NET SDK。
選定 skill 自帶的 optional .NET profile（例如 spec-compliance-validator 的
`profiles/dotnet.md`）保留原套件 bytes，但未啟用；它不是 dotnet-backend 知識包。
Framework 安裝工具需要 Python ≥3.10 與 PyYAML 6.x；已裝 ADR／Lesson／PR
工具另需要 Python ≥3.11 與 jsonschema ≥4.18,<5。它們不是 Board runtime 相依。
本次使用 Windows、Python 3.13、PyYAML 6.0.3、jsonschema 4.26.0。

### 檔案與保留

- `.ai/custom/installation.json`：project-owned 明確選擇；含 catalog raw hash pins。
- `.ai/framework.lock`：installer 生成的實際選擇、來源與逐檔 inventory。
- `.ai/core/`：122 個 payload files；包含 15 skills 和 engineering-common。
- `.agents/skills/`：15 個 Codex entries。
- `AGENTS.md`：Board 自有協作入口；不是來源庫 AGENTS 的副本。
- `.gitattributes`：managed bytes 使用 `-text`，避免 checkout 換行轉換。
- 原 `check_repository.py` 及其測試已由 owner 在 `3e7ee13` 移除；
  安裝完整性使用原 pinned engine 的 `inspect`。

首次安裝前沒有既有 AGENTS／CLAUDE、Framework lock 或 managed payload。
首次 preview 只有 121 個 `add`，沒有 `change`／`remove`；對 107 個既有 tracked
檔案加 selection 共 108 個 protected inputs 核對 raw hashes，安裝後全數相符。
之後由本次工作明確編輯 README、CI 與 source-policy checker，並新增本頁與
AGENTS；它們不是 installer 覆寫的內容。Board 應用程式與原有契約 bytes 未變。
ZIP、engine、candidate、操作 journal 及原始測試輸出不提交；本機證據在已忽略的
`.runtime/framework-install/`，公開可審核摘要為
[adoption-evidence.json](../../.ai/project/adoption-evidence.json)。

### 使用與 spec 起點

從 `.agents/skills/<id>/SKILL.md` 讀取本次安裝入口，再載入所選作業需要的
reference。新 entries 在本次 chat 的初始 skill catalog 中未列出；本次已直接
讀取 installed entry 並呼叫三個 installed tools。重新載入專案／新 chat 後仍需
確認 runtime discovery，不能以檔案存在宣稱自動 discovery 已通過。

`engineering-common` 安裝為可明確選讀的 guidance，`bindings: []`；沒有採納
新的 normative engineering rules，也沒有隱含更換 Board 技術棧。
ADR、Lesson 與 PR 本次只驗證 `explain`，未建立 store、決策或紀錄；後續
要持久化時，明確選擇 project/package roots、設定與授權範圍。

未來為一個 Issue 建立 spec，可要求：

```text
使用 spec-author draft 一份 production specification。
依指定 Issue、已接受契約及實際來源，保留規則 ID、領域詞彙與未知事項。
描述輸入輸出、不變量、成功／失敗行為與驗證方式；實作語言和 adapter
放在技術 binding 區。先在對話中回傳草稿，不自動初始化其他文件。
```

建立行為 spec 可以讓未來以另一種語言重新實作相同契約；仍須補足新的
adapter、平台特性與測試證據。本次沒有回溯完成所有 Board 領域／功能 spec。
`spec-author` 的行為 smoke 為 #9 的 formal-test 草稿，留在 ignored evidence，
不成為額外產品要求，也不以作者草稿宣稱規格符合性。

### 首次 #9 安裝驗收讀回（2026-10-12 歷史）

| #9 條件 | 實際證據與界線 |
| --- | --- |
| AC01 精確版本、清單、相依及差異 | 正式 ZIP／sidecar／manifest SHA-256 相符；engine pin 相符；明確 selection；preview 121 add |
| AC02 只有選定內容 | lock 的 14 skills、engineering-common 及 Codex adapter 相符；未安裝 dotnet-backend 知識包、AI-context routes、Claude entries 或 sub-agent profiles；選定 skill 的 optional profile 未啟用 |
| AC03 保留、衝突及選定復原 | 108 protected inputs 安裝後相符；隔離合成專案自有 AGENTS 保留；已完成 operation 的 `recover finish` 回報 `already-matching`，再次 inspect 相符 |
| AC04 分開報告檔案、discovery、行為 | 121 managed files inspect 相符；自動 runtime discovery 未驗證；三個 installed tool 的 explain succeeded／mutation none；spec-author 指令操作產出 bounded draft |
| AC05 不阻擋 Board 或加入 runtime 相依 | 既有 Python 3+15+10 測試通過；Board npm test、build、validate 通過；只在 source-policy job 增加 7 個 inventory regression tests |

CI regression scenarios 包含 modified member、未列入 managed/code path、
非 src provenance、越界 destination、selection drift，以及 runtime template／
core binding；完整 package member bytes 也由本機 engine inspect 實際讀回。
Hosted CI 另以 PR 的真實結果為準，不能從本機成功推定。

### 追加安裝與初始化（2026-10-13）

本次使用同一份已校驗的 v0.19.1 catalog／engine，selection 僅追加
`ai-context-init`。Preview／apply 為 16 add、121 unchanged、0 change、
0 remove；原 121 個 managed files 與 111 個 protected inputs hash
全數相符。Post-apply inspect 為 `managed-bytes-consistent`。
Raw requests/responses 留在 ignored `.runtime/framework-init-20261013/`。

安裝後由 Agent 明確讀取 `.agents/skills/ai-context-init/SKILL.md` 及
installed initialize／structure 方法，再以一般檔案工具執行 `initialize`。
這個 skill 沒有初始化程式；實際操作是依方法整理 project-owned 文件：

| 初始化責任 | 實際處理 |
| --- | --- |
| 產品背景、使用者、邊界 | 重用 README、Board／local 說明、ARCHITECTURE 與協作契約，不複製另一份背景文件 |
| 最小協作基線與導航 | 保留既有 AGENTS，追加 repository-specific reading map、必要上下文、證據及適量驗證指引 |
| 第一個有界任務 | 新增 `.dev/guides/first-task.md`，提供既有接受協定的唯讀理解與 production spec 草稿範例 |
| 目前檔案與命令 | 更新 15-skill inventory，修正 README／ARCHITECTURE 對已刪除 checker 的引用；既有 application commands 記為 discovered |

維持英文 AGENTS 與繁體中文 human guides 的既有語言分工。
只補缺少的起點，不建立空白規格／ADR／Lesson／workflow 目錄，不建立
framework operation config 或紀錄 store，也不執行 first-task examples。
未追加其他 AI-context skill、技術棧、規範 bindings 或 Claude adapter。

驗證範圍為 installed bytes inspect、初始化文件與 local links 的讀回，
以及 diff／JSON 檢查。本次未執行 application tests、build、部署、
fresh-chat behavior check 或 hosted CI；不以文件存在宣稱這些狀態通過。

### 安裝後知識讀取修復（2026-10-13）

初始化後，`inspect` 仍回報 `managed-bytes-consistent`，但同版公開
`distribution.catalog.read_installed_resources(project_root, expected_lock_sha256, authorities)`
實際回報 `installed project-input drift`。兩者檢查範圍不同：知識 reader
另檢查 lock 的 `project_inputs`，不能以 managed 檔案一致取代知識讀取驗收。

前次安裝把 111 個專案檔案列為 `protected_inputs`；Engine 2 會把這些
非空雜湊持久化為 `project_inputs`。初始化後修改 AGENTS、ARCHITECTURE、
FRAMEWORK-INSTALLATION 與 README，便使該持續綁定失效。這不是 managed
skill／knowledge bytes 損毀，也不是新規格變更造成的錯誤。

依使用者修復授權，沿用原 v0.19.1、原 subset、原 23-file engine pin，
以新的 plan／apply 正式重新生成 lock：

- `project_inputs` 縮到 `.ai/custom/installation.json`；選擇仍為 15 skills、
  engineering-common、Codex adapter，`bindings: []`，未新增 normative adoption。
- 137 個 managed 檔案全部 unchanged，0 add／change／remove；installer
  未編輯產品或專案文件。套用前後另外核對 324 個其他 tracked 檔案，bytes 全相同。
- 原失敗已重現；apply 後 inspect 一致，公開知識 reader 成功回傳 19 個
  resource entries。這證明本次安裝讀取可用，不宣稱所有知識已採用或產品測試通過。
- 本頁補記維護方式後再執行同一 reader，以確認一般文件更新不再觸發此問題。
- 另發現 Windows `core.autocrlf=true` 將 selection 的 Git LF bytes 轉為 CRLF。
  `.gitattributes` 已明列 `.ai/custom/installation.json text eol=lf`，工作樹選擇檔
  回復成既有 Git blob 的 LF bytes，再以同版 installer 更新其 hash 綁定。
  選配 JSON 值沒有變更；Git checkout filter 在 autocrlf true／false 下均產生
  相同 LF bytes。這是 Git 換行檢查，不宣稱其他作業系統的 native 安裝驗收。

本次 lock SHA-256：
`967f5ee3274068ead7da412155a2372300e32abef18144de20051cf34159c16a`。
原 lock、plan／apply／inspect、失敗與成功 reader 輸出、逐檔保留證據留在
ignored `.runtime/framework-repair-20261013/`；原 installer 的 operation journal
繼續保留，不手動改 lock 或清除 recovery markers。

後續安裝維護只將需要持續綁定的 selection／實際 framework configuration／
明確採用的 authority inputs 交給 installer。一般程式、README 或規格的
安裝前後保留比對在操作證據中完成，避免把全 repository 變成知識 reader
的永久雜湊前置條件。有 framework configuration 或已採用 authority 時，
仍須依 installer／binding 契約提供其精確輸入，不能省略來繞過檢查。

### 後續維護與復原

依所選發布版本的[安裝手冊](https://github.com/YuChia-Wei/ai-collaboration-framework/blob/v0.19.1/docs/installation.md)
保留原 ZIP、manifest、pin、requests/responses、operation journal。版本升級或
取消選配皆使用新 selection → derive → inspect 現有 lock → plan → 授權 apply
→ inspect，不手改 managed files 或 lock；既有 lock hash 要從 raw bytes 取得。
工作目錄須互不重疊，並符合 engine 的 240 UTF-16 path budget。

本次復原驗證只涵蓋 Windows 合成 fixture 上「已完成操作的 finish 重播」，
沒有驗證 interrupted restore、斷電 durability、Linux／macOS 或跨電腦復原。
若實際操作失敗，停止相應 writer，保留 marker、原 engine/pin 及 journal，
依[復原手冊](https://github.com/YuChia-Wei/ai-collaboration-framework/blob/v0.19.1/docs/recovery.md)
綁定 operation.json、當前 lock/marker raw hashes，再選定 finish／restore。
不要刪除 marker 或使用另一份 engine 猜測復原。
已提交的採用變更可在 owner 明確選定後透過 Git revert 還原；後續如果已有
規格、紀錄或 managed drift，須先盤點，不自動清除新內容。
