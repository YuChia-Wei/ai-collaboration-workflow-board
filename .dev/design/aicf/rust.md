# 建議提供可單獨選用的 Rust 工程知識與審查規則

## 問題與範圍

Rust 專案的工作區測試全部通過，仍可能在單獨建置時少了必要功能。型別正確的 `.ok().flatten()` 可能讓讀取失敗變成查無紀錄。記憶體安全的回呼也可能操作已切換使用者的畫面。這些問題需要 Rust 實作者和審查者看到具體反例，才能判斷何時該檢查什麼。

建議新增明選的 `rust` 知識包，分開提供語言用法、Cargo 驗證及平台整合。沿用[知識選配與採用邊界](https://github.com/YuChia-Wei/ai-collaboration-framework/blob/618ad8e43a9dd2e119e997df6ddd115e1bb5a686/docs/knowledge-packages.md)。跨語言的行為預期由專案提供，共通方法可引用 `engineering-common`。以下為候選文字，正式規則識別、採用與例外由相應維護者決定。

## 語言規則候選

### 依實際呼叫者限制可見範圍

**適用條件**　將既有行為移植到 Rust，或準備擴大公開介面。

從呼叫端找出哪些操作必須經過驗證或交易。若只供相鄰模組協作，先考慮私有項目、`pub(super)` 或 `pub(crate)`。需要不同實作遵守同一行為時可用 trait。需要限制編譯相依或獨立交付時再評估 crate。審查時嘗試從不該寫入的呼叫端繞過檢查，確認限制究竟由可見性、型別、交易還是執行期授權提供。

例如將「取得最新值、做決定、保存狀態與結果」收在一次操作中，讓呼叫端傳入 `FnOnce`。它允許消耗閉包值來做一次決定，沒有保證一定會呼叫，也沒有保證業務效果只發生一次。仍要從實作、回滾和重送測試確認交易邊界。模組可見性也無法替代使用者授權。

### 查詢失敗會改變下一步時，保留失敗資訊

**適用條件**　查無紀錄、已取得的結果與無法讀取會觸發不同的操作。

使用能表達這些狀態的型別，例如 `Result<Option<T>, E>` 或領域列舉。只有已知可合併的狀態才可丟棄差異。已保存的業務拒絕也可能是一筆成功讀回的資料。遇到 `.ok()`、`unwrap_or_default()` 或忽略 `Result`，審查者應能指出遺失資訊會不會授權重試、清理或覆寫。可有意忽略的非必要遙測不受這個例子的重試政策約束。

以下例子假設呼叫端已核對身分與原請求，而且此操作允許在確認查無時原樣重送。

```rust
#[derive(Debug, PartialEq)]
enum Decision {
    Applied(u64),
    Refused(u64),
}

#[derive(Debug, PartialEq)]
enum Recovery {
    Show(Decision),
    RetryOriginal,
}

fn recover<E>(read: Result<Option<Decision>, E>) -> Result<Recovery, E> {
    Ok(match read? {
        Some(saved) => Recovery::Show(saved),
        None => Recovery::RetryOriginal,
    })
}

let cases = [
    (Ok(Some(Decision::Applied(2))), Ok(Recovery::Show(Decision::Applied(2)))),
    (Ok(Some(Decision::Refused(2))), Ok(Recovery::Show(Decision::Refused(2)))),
    (Ok(None), Ok(Recovery::RetryOriginal)),
    (Err("unavailable"), Err("unavailable")),
];
for (read, expected) in cases {
    assert_eq!(recover(read), expected);
}
```

在副本把 `match read?` 改成 `match read.ok().flatten()`，最後一列應得到錯誤的 `Ok(RetryOriginal)`。這是能編譯的反例。

### 文字與數值先按契約選單位，再做轉換

**適用條件**　長度上限、識別、修訂或序列化結果會影響接受、拒絕或去重。

- `str::len()` 計 UTF-8 位元組，`chars()` 計 Unicode 純量值，`encode_utf16()` 計 UTF-16 碼元。使用者感知的字素群另需分段規則。若限制的是傳輸位元組，在解碼前按協定計量。正規化、搜尋和身分比對各自依契約決定。
- 若協定拒絕重複鍵，需在物件建成前檢查鍵序列，例如 Serde 的 `MapAccess`。用原始文字 `{"n":1,"n":2}` 測試，先建成一般 map 就可能無法建立反例。只在契約有區別時分開處理缺欄與 `null`。
- 修訂不可溢位或縮窄時，採用 `checked_add`、`TryFrom` 或等價的可檢查轉換，明定上限行為。若規格本就允許循環計數，應明示該語意。

```rust
let text = "🦀e\u{301}";
assert_eq!(text.len(), 7);
assert_eq!(text.chars().count(), 3);
assert_eq!(text.encode_utf16().count(), 4);
assert_eq!(u32::MAX.checked_add(1), None);
assert!(u32::try_from(u64::from(u32::MAX) + 1).is_err());
```

### 以所有權區分工作存活與結果接收

**適用條件**　工作可能比發起者活得久，或識別碼可能重用。

明確指定誰持有資源、誰可取消、誰負責收尾。同步檢查常可借用輸入，已不再使用的自有資料可移入結果。若背景工作需要提交當下的快照，保留獨立副本可能是正確選擇。丟棄接收端不保證寫入已取消。

需要完成的工作應持有必要資源直到完成或可恢復的中止點。只應在原訂閱者存在時生效的回呼，可用弱引用或實例代次辨認。`Weak::upgrade` 成功只表示物件仍存活，身分或權限可能另已改變。

```rust
use std::sync::Arc;

let subscription = Arc::new(7_u32);
let callback = Arc::downgrade(&subscription);
let job = Arc::clone(&subscription);
drop(subscription);
assert!(callback.upgrade().is_some()); // 工作仍持有舊實例
drop(job);
let replacement = Arc::new(7_u32);
assert_eq!(*replacement, 7);
assert!(callback.upgrade().is_none()); // 同一識別不會讓弱引用指向新實例
```

若採用非同步執行器，另核對阻塞工作放在哪個執行緒、任務失敗如何傳遞，以及等待者離開後的實際效果。呼叫可能重入的外部回呼前，檢查是否仍持有同一把鎖。用「離開後仍完成一次」與「離開後舊動作失效」兩個不同需求檢驗設計。

### 有不安全操作時，說明安全前提如何成立

**適用條件**　自行寫入或改動 `unsafe`、外部平台呼叫或跨語言回呼。

將不安全操作限制在可審查的範圍。交代指標的來源、有效期、別名與執行緒限制，以及誰保證回呼何時停止。非同步回呼若持有區域變數位址，即使 Rust 呼叫端已返回也可能繼續使用。審查時對照實際外部契約，檢查失敗、重入和解除註冊路徑。`SAFETY` 註解、Clippy 通過和某次執行沒出錯，各自都不足以證明前提成立。

## Cargo 與工具建議

**適用條件**　專案承諾可獨立建置的入口、特定 feature 組合或多個目標平台。由專案列出受支援組合，再挑選以下檢查。

| 主張 | 要觀察的證據 | 容易漏掉的情況 |
| --- | --- | --- |
| 最小組合能用 | 單獨選 package 編譯、執行指定測試，核對確實有探索到案例及必要產物 | 其他成員啟用共同依賴的 feature，使整個 workspace 成功。`required-features` 也可能讓目標根本沒有被建置 |
| 入口不帶某選配 | 核對 `cargo metadata` 的宣告與對應 package、target、features 的 `cargo tree -e normal`。懷疑 feature 合併時用 `cargo tree -e features -i <dependency>` 追來源 | `Cargo.lock` 收錄其他組合的套件。一般相依樹未涵蓋建置腳本、開發依賴及動態載入 |
| 支援某作業系統 | 記錄工具鏈、target、feature、連結結果及該平台實際執行的案例 | `--all-targets` 選擇 Cargo 目標種類，不會遍歷作業系統。`--all-features` 也不會驗到停用功能的路徑 |

`cargo fmt --all -- --check`、`cargo check`、`cargo clippy`、`cargo test` 與實際交付建置可當作選配的預設檢查。目標專案決定最低支援的 Rust 版本（MSRV）、警告處理、鎖檔、互斥功能和平台矩陣。不要讓只建函式庫的專案必須裝 GUI 或特定 SDK。

### 可重現的 feature 合併反例

在一個 `resolver = "3"` 的 workspace 放三個 Edition 2024 函式庫。兩個消費端各用一個測試確認 `output()` 回傳 `"hello"`。不需要外部套件。

| 成員 | 設定 | 實作 |
| --- | --- | --- |
| `shared` | 在 `[features]` 宣告 `text = []` | `#[cfg(feature = "text")] pub fn title() -> &'static str { "hello" }` |
| `preview` | 在 `[dependencies]` 宣告 `shared = { path = "../shared", features = ["text"] }` | `pub fn output() -> &'static str { shared::title() }` |
| `exporter` | 在 `[dependencies]` 宣告 `shared = { path = "../shared" }` | 同樣呼叫 `shared::title()` |

在 Cargo 1.101.0 實測，`cargo test --workspace --lib` 兩個測試都通過。`cargo tree --workspace -e features -i shared` 顯示只有 `preview` 要求 `text`。單獨執行 `cargo check -p exporter` 得到 E0425，找不到 `shared::title`。讓 `exporter` 也明確要求 `text` 後，單獨測試和工作區測試都通過。若產品原意是沒有 `text` 也能執行，就應另定停用時的行為及測試。

## 如何驗收這個提案

1. 以純函式庫和有選配功能的雙入口範例各試一次。沒有不安全操作的變更不需新增安全說明。停用選配後仍能跑專案承諾的核心案例。
2. 以上三段範例可用 `rustdoc --edition 2024 --test rust.md` 離線驗證。將查詢失敗改成查無、以位元組代替純量值、讓舊訂閱額外保留一份強引用時，分別有能辨認錯誤的斷言。
3. 設計、實作及審查能依任務單獨選讀相關內容，區分人工審查、編譯器診斷及實際測試。未選用 Rust 的專案不新增工具或規則負擔。
4. 不預選特定 Web、GUI、資料庫或非同步框架。不把「禁止所有 `clone`、`unwrap`、`unsafe`」當作通則。若提議透過移交或借用減少複製，先驗證行為，再以同一工作負載量測配置、留存與延遲。
