# LLMZIP 0.3.0 CE — 第六輪最新確認審計（2026-12-07）

> 基準：`docs/AUDIT_STATUS_2026-12-06.md`（第五輪）
> 方法：以 **git 狀態、當前源碼、實際執行結果** 為唯一依據，不採信任何報告／證書中的「已修復」登載
> 範圍：4 個新提交、`v0.3.0` annotated tag、GitHub Release 資產、CI workflow、本地 `dist/` 產物、MCP stdio 實測
> 版本：HEAD `2f6712a` = `v0.3.0^{commit}`，工作區乾淨（僅 `.workbuddy/` 未追蹤）

---

## 0. 一句話結論

**上輪最大的阻斷（所有修復未 commit、無 tag）已解決，但新提交的 `e02d7df` 引入了一個實測可重現的 MCP 功能癱瘓，且 CI 從未成功跑完、tag 與 Release 資產不同步、本地 `dist/` 仍是 11 月舊檔。** 程式碼品質檢查全綠，出貨鏈仍斷。

---

## 1. 上輪 P0 五項閉環核查

| 項 | 上輪建議 | 12/07 實況 | 判定 |
|---|---|---|---|
| **X-1** 重新打包 + 重新簽章，三方指紋一致 | `package_release.ps1` 重跑、bundle/zip/SHA256SUMS 一致 | ❌ **本地 `dist/` 完全沒動**：bundle exe 仍 `7972313F…`（11/24）、zip 內同一舊 exe、`SHA256SUMS.txt` 仍 `06BE3471…`（12/05，僅 1 行）、`.sig` 也是 12/05。GitHub Release 端有 17 個新資產且 `windows-x64.zip` 與 `SHA256SUMS-windows-x64.txt` 自洽（`a9460738…`），但**無任何 `.sig`**、**缺 `x86_64-apple-darwin` 資產** | ⚠️ 部分：對外 Release 自洽，本地 dist 與簽章仍錯 |
| **X-2** `Cargo.lock` 進版控 | 提交或移除 `--locked` | ✅ `Cargo.lock` 已在 `v0.3.0` tree（2369 行）；`cargo metadata --locked --no-deps` EXIT=0；`install.sh` 兩處 `--locked` 現在可用 | ✅ **真修**（但 `.gitignore:56 *.lock` 未移除，靠 force-add） |
| **X-3** CI 測試拆獨立 job | 單一 test job + `setup-python` + `--target` | ❌ 5 個 matrix job **仍各跑一次** `cargo test --workspace`，無 `--target`、無 `setup-python`。`59916ce` 的兩個 release run 為 **failure**（job-level `if: ${{ secrets.GPG_PRIVATE_KEY != '' }}` 在 GitHub Actions 非法），`9473f10` 已改成 step 內 PowerShell 判斷（正確）；`e02d7df` / `2f6712a` 的 8 個 run 全部 **queued 逾 13 小時** | ❌ **未修** |
| **X-4** `.gitignore` negation | 加回 `docs/`、`dist/` | ❌ `.gitignore` 原封不動（`docs/`、`dist/`、`AGENTS.md`、`CONTEXT.md`、`test_sandbox_qa.ps1`）。`git ls-tree -r v0.3.0` 中 **dist/ 與 docs/ 零命中** → tag 不含任何發布資產、簽章、Attestation、四輪審計報告、ADR | ❌ **未修，且打 tag 後更嚴重** |
| **X-5** commit + 打 tag | 提交 35 檔並打 `v0.3.0` | ✅ `59916ce` → `9473f10` → `e02d7df` → `2f6712a` 四個提交；annotated tag `v0.3.0`（`a858b19`）已推上 origin，deref = `2f6712a` = HEAD；工作區無未提交修改 | ✅ **真修** |

### 其餘 X 項（12/06 已登載，12/07 仍在）

| 項 | 現況 |
|---|---|
| X-5 Python skip 假綠 | `python -m unittest` → **`OK (skipped=2)`**；`python_wheels.yml` 只 build wheels + upload，從未執行 unittest；`AUDIT_ATTESTATION.md:24` 明寫「tests must not be accepted if skipped」→ 自相矛盾 |
| X-6 `chunk_size=0` | `swarm/merkle.rs:27` 仍是 `if chunk_size == 0 { 8 MiB }` 靜默 fallback；`dist/RELEASE_NOTES_v0.3.0.md:10` 仍寫「reject `chunk_size=0`」 |
| X-7 README 過時 | 第 16 行「請用 **v0.2.0** 重新量化」、第 11 行 badge `tests-74`（實測 **75**）、第 45/75 行「Rayon SIMD」（實為純量）、第 51/57 行「LFS SHA-256 Verified / every shard matches upstream LFS SHA-256」（自算自驗）、第 436 行「line-adaptive tuning」（`LineProfile::Auto` 是假的） |

---

## 2. 本輪新發現

### 🔴 Y-1〔Critical｜功能性回歸，實測確認〕`e02d7df` 讓 MCP 三個工具無法接受任何絕對來源路徑

**根因**：`crates/llmzip-cli/src/security.rs:45-51` 新增

```rust
fn has_windows_prefix(raw: &str) -> bool {
    raw.starts_with('/')                    // ← 無條件拒絕所有 Unix 絕對路徑
        || raw.starts_with('\\')
        || raw.starts_with("\\\\")          // 冗餘（已被上一條覆蓋）
        || raw.starts_with("//")            // 冗餘（已被第一條覆蓋）
        || (raw.len() >= 2 && raw.as_bytes()[1] == b':' && raw.as_bytes()[0].is_ascii_alphabetic())
}
```

commit 意圖是「在 Unix 上擋 `C:\...` 這類會被當成合法相對檔名的字串」，但這個檢查被**無條件套用到 `validate_source_path`（第 136 行）**，而 `validate_source_path` 原本是**允許絕對路徑**的（只擋 `ParentDir`、DOS device、頂層 symlink）。結果：

- Unix：`/home/user/models/qwen.gguf` → `starts_with('/')` → 拒
- Windows：`E:\models\qwen.gguf` → drive letter → 拒
- 相對路徑：`models/qwen.gguf` → 可通過

**MCP stdio 實測**（`target/debug/llmzip.exe mcp`，`llmzip_inspect`）：

| 傳入 `source` | 回應 |
|---|---|
| `nonexistent.safetensors` | `Failed to read source file ... (os error 2)` → **通過驗證，到達讀檔** |
| `E:/Dev/AI/LLMZIP/nonexistent.safetensors` | `Security violation: Security violation: Path traversal ... in **output** path` → **被擋** |
| `/tmp/nonexistent.safetensors` | 同上 → **被擋** |

**影響**：`mcp.rs:198 / 356 / 523` 的 `llmzip_inspect`、`llmzip_quantize`、`llmzip_verify` 直接把 client 給的 `source` 原樣餵入，之後 `std::fs::read(&safe_source)`，**沒有任何相對化處理**。MCP client 實務上几乎都傳絕對路徑 → 三個工具等於癱瘓。而 `cargo test --workspace` **75/75 全綠**：`test_mcp.rs` 只測 `validate_target_path`（相對 + 惡意），完全沒有 `validate_source_path` 的絕對路徑用例 → 這正是前幾輪「測試全綠但功能壞掉」的同一模式。

**附帶缺陷**：錯誤訊息 `SecurityError::PathTraversalDetected` 的 Display 固定寫 "output path"，且 `mcp.rs` 又補一層 `format!("Security violation: {}", ...)` → 畫面出現雙重 `Security violation: Security violation:`。

**修補建議**（一次性修好，不動 target 端的安全強度）：

```rust
// 1) has_windows_prefix 只保留「Windows 專屬前綴」，不要動 Unix 的 '/'
fn has_windows_prefix(raw: &str) -> bool {
    raw.starts_with('\\')
        || (raw.len() >= 3
            && raw.as_bytes()[1] == b':'
            && raw.as_bytes()[0].is_ascii_alphabetic())
}

// 2) validate_source_path 移除 has_windows_prefix 呼叫（來源本就允許絕對路徑），
//    只保留 has_windows_parent_dir + ParentDir + DOS device；
//    若仍要在 Unix 擋 'C:\foo' 偽檔名，用 cfg(not(windows)) 單獨判斷 drive-letter。
// 3) 逐級 symlink 檢查（見 Y-4）。
```

**必補回歸測試**（3 個断言，缺一不可）：

```rust
#[test]
fn source_absolute_paths_are_accepted() {
    assert!(validate_source_path(Path::new("/tmp/model-00001-of-00002.safetensors")).is_ok());
    assert!(validate_source_path(Path::new(r"E:\models\model-00001-of-00002.safetensors")).is_ok());
    assert!(validate_source_path(Path::new("models/model-00001-of-00002.safetensors")).is_ok());
}
```

---

### 🟠 Y-2〔High〕tag 與 GitHub Release 資產不同步，且 CI 從未成功跑完 0.3.0

| 時間（+0800） | 事件 |
|---|---|
| 12/06 14:07 | `59916ce release: prepare v0.3.0 CE` |
| 12/06 14:15 | GitHub Release `v0.3.0` publishedAt `2026-12-06T06:15:03Z` |
| 12/06 17:00 | `e02d7df` security 修正（+22 行） |
| 12/06 19:18 | `2f6712a` py link 修正 |
| 12/06 19:19 | `2f6712a` 的 4 個 CI run 建立，狀態 **queued**（至今未結案） |

- `gh run list --status completed` 最新的 `release.yml` 是 **`59916ce` / failure ×2**；`9473f10`、`e02d7df`、`2f6712a` 的 run 全部 queued，沒有任何 success 結論。
- Release 資產的 `windows-x64.zip` 內 exe mtime 是 `2026-12-06 11:20`（UTC），指紋 `e93a76d2…`，與本地 `target/release/llmzip.exe`（`06be3471…`）、本地 bundle（`7972313f…`）**三者皆不同**，無法對應到哪個 commit。
- Release 資產清單缺 `x86_64-apple-darwin`（macos-13 job 無產出），且 **沒有任何 `.sig`**（`GPG_PRIVATE_KEY` secret 未設 → 簽章 step 正確 skip，但 `AUDIT_ATTESTATION.md` 仍宣稱簽章）。
- 正面：`llmzip-v0.3.0-windows-x64.zip` 檔本身 `a9460738…` 與 Release 上的 `SHA256SUMS-windows-x64.txt` 登載值**完全一致** → Release 端自洽。

**結論**：目前「tag 原始碼」與「對外下載的二進位」不保證同版；CI 沒有一次成功的完整 release run 可背書。

---

### 🟠 Y-3〔High〕`cargo test --workspace` LNK1104 復發 → 上輪「V-2 已修」是取樣假象

- 本輪**首次** `cargo test --workspace` → **EXIT=101**，`LINK : fatal error LNK1104: 無法開啟 'target\debug\deps\llmzip-76be2aac78057b56.exe'`
- **重試** → EXIT=0 / **75 passed**
- 12/06 只跑一次就宣告「V-2 已修」；12/07 證明這是 Windows 多 crate 並行連結的**間歇性**衝突，並未根除
- CI 的 5 個 matrix job 各跑一次 `cargo test --workspace` 且**沒有 retry** → 機率性紅燈；`CARGO_INCREMENTAL=0` 只緩解 incremental lock，不解決 exe 佔用

**建議**：把 workspace 測試移到單一獨立 job（其餘 4 個 job 只 build/package），或用 `cargo test --workspace -- -j 1` / 分 crate 序列執行。

---

### 🟡 Y-4〔Medium｜殘留 V-14 / S-3〕`validate_source_path` 的 symlink 只查最後一段

`security.rs:152-156` 只對整體 `path` 做一次 `symlink_metadata`；若 `models/link/evil.gguf` 的 `link` 是 symlink 而 `evil.gguf` 不是，檢查不到。對照 `validate_target_path:94-102` 已有逐級檢查，source 端未對齊。修法：把 target 的逐級 `symlink_metadata` 迴圈抽成共用函式給 source 用。

### 🟡 Y-5〔Medium〕`.gitignore` 仍留 `*.lock`

`Cargo.lock` 是靠 force-add 進版控，規則本身沒改。任何新生成的 lock 檔（含 `package-lock.json`）仍會被吞；且 `Cargo.lock` 若被誤刪後重新產生，會直接變成 untracked 被忽略。建議改為：

```gitignore
*.lock
!Cargo.lock
```

### 🟡 Y-6〔Medium〕`CONTRIBUTING.md:20` 與 `2f6712a` 矛盾

仍寫「`crates/llmzip-py` uses PyO3 `extension-module`, so build and test it separately with `maturin`」。實況：`pyo3/extension-module` 已從 `Cargo.toml` 移到 `pyproject.toml` 的 `[tool.maturin] features`，`cargo test -p llmzip-py` 現在可直接連結通過（本輪實測 EXIT=0）。這是**標準解法，做對了**，但文件沒跟著改，會誤導貢獻者。

### 🔵 Y-7〔Low〕其餘

- `has_windows_prefix` 的 `starts_with("\\\\")` / `starts_with("//")` 是永遠到不了的 dead condition（前兩條已覆蓋）
- `SecurityError::PathTraversalDetected` Display 固定寫 "output path"，但 source 端也用同一 enum
- `AUDIT_ATTESTATION.md:41-42` 要求驗證 `target\release\llmzip.exe` 與 `llmzip_ffi.dll`，但本地 `SHA256SUMS.txt` 只有 1 行 exe、無 dll；且 Attestation 本身不在 tag tree（X-4）

---

## 3. 動態驗證結果（本機 Windows，12/07）

| 檢查 | 結果 |
|---|---|
| `cargo test --workspace`（首次） | ❌ EXIT=101，LNK1104 |
| `cargo test --workspace`（重試） | ✅ **75 passed** |
| `cargo test -p llmzip-core -p llmzip-cli -p llmzip-ffi` | ✅ 75 passed |
| `cargo test -p llmzip-py` | ✅ 連結 OK，0 tests |
| `cargo clippy --workspace --all-targets -- -D warnings` | ✅ 0 warning |
| `cargo fmt --check` | ✅ 通過 |
| `cargo deny check licenses` | ✅ `licenses ok` |
| `cargo metadata --locked --no-deps` | ✅ EXIT=0（Cargo.lock 一致） |
| `python -m unittest discover -s crates/llmzip-py/tests -v` | ⚠️ `OK (skipped=2)` |
| MCP stdio 實測 3 組路徑對照 | 🔴 絕對路徑全被拒（Y-1） |
| `gh release view v0.3.0` | 17 assets、publishedAt 12/06 06:15Z、無 `.sig`、缺 macOS x86_64 |

### 指紋對照表

| 對象 | SHA-256 | 時間 |
|---|---|---|
| `target/release/llmzip.exe` | `06be3471…` | 12/05 13:44 |
| `dist/SHA256SUMS.txt`（唯一 1 行） | `06be3471…` | 12/05 13:44 |
| `dist/bundle_v0.3.0/llmzip.exe` | **`7972313f…`** | **11/24 08:45** |
| `dist/llmzip-v0.3.0-windows-x86_64.zip` 內 exe | **`7972313f…`** | **11/24** |
| GitHub Release `windows-x64.zip` 檔 | `a9460738…` | 12/06 |
| `SHA256SUMS-windows-x64.txt` 登載值 | `a9460738…` | ✅ 自洽 |
| GitHub Release zip 內 `llmzip.exe` | `e93a76d2…` | 12/06 11:20 |

---

## 4. 出貨前 P0（按序，全部可在 1 小時內完成）

1. **Y-1** 修 `has_windows_prefix` + `validate_source_path`，並補 3 個絕對路徑回歸斷言（相對 / Windows drive / Unix root）— 這是唯一會讓使用者「功能直接用不了」的缺陷
2. **Y-2** 查明 8 個 queued run 的原因，讓 release workflow 至少成功跑完一次；補 `x86_64-apple-darwin` 資產；設定 `GPG_PRIVATE_KEY` 或從 Attestation 移除簽章宣稱；必要時重打 tag 並重建 Release，確保 tag commit 與二進位同版
3. **Y-3** workspace 測試拆成單一 job（或加分 crate 序列 + retry），別讓 5 個 matrix job 各賭一次 LNK1104
4. **X-4** `.gitignore` 加 negation，把 `docs/`、`dist/`、`AUDIT_ATTESTATION.md`、Release Notes、SHA256SUMS 加進 tag tree — 否則第三方 clone 後連驗證命令都跑不了
5. **X-1** 清掉或重新產生本地 `dist/` 舊產物，讓 bundle / zip / SHA256SUMS / `.sig` 與 Release 端一致；同步修正 `AUDIT_ATTESTATION.md` 的指紋與 dll 條目

**P1**：X-5（Python unittest 真正跑起來，CI 加 `maturin develop` + `unittest`，skip 視為 fail）、X-6（`chunk_size=0` 改成回傳錯誤而非 fallback）、X-7（README 五處過時描述 + badge 改 75）、Y-4（source 逐級 symlink）、Y-5/Y-6（gitignore 與 CONTRIBUTING 文件）。

---

## 5. 這輪確實做對的（保留，不要回退）

- ✅ **4 個提交 + annotated `v0.3.0` tag 推送、工作區乾淨** — 上輪最大阻斷已解除
- ✅ **`Cargo.lock` 進版控且 `--locked` 一致**，`install.sh` 的 `--git ... --locked` 現在可用
- ✅ **`2f6712a` 是 pyo3 的標準解法**：把 `extension-module` 從 `Cargo.toml` 移到 `pyproject.toml [tool.maturin] features`，讓 wheel 仍不連結 libpython、而 `cargo test` 能連結 libpython。實測 `cargo test -p llmzip-py` EXIT=0
- ✅ **`9473f10` 修正了 GitHub Actions 的非法寫法**：job/step-level `if: ${{ secrets.X != '' }}` 不合法，改成 step 內 PowerShell `if (-not $env:GPG_PRIVATE_KEY) { exit 0 }`，讓 workflow 至少能被解析
- ✅ `CARGO_INCREMENTAL=0`、CI 產生 per-platform `SHA256SUMS-*.txt` 且與資產自洽
- ✅ `clippy -D warnings` / `fmt` / `cargo deny` 全綠，75 個 Rust 測試沒有功能性退化

---

## 6. 一句話

**程式碼主體比前一輪更乾淨，但 `e02d7df` 一個 22 行的安全性「修正」把 MCP 三個工具的絕對路徑入口關掉了，而 75 個測試完全沒攔住；再加上 CI 沒跑完、tag 與 Release 不同版、本地 dist 還是 11 月舊檔 —— 修好 Y-1 並讓 CI 成功跑完一次之前，0.3.0 CE 不建議對外宣稱可用。**

---

*關聯報告：`docs/BUG_AUDIT_v0.2.0_CE.md`、`docs/PERF_SECURITY_REVIEW_v0.2.0_CE.md`、`docs/REAUDIT_v0.2.0_CE.md`、`docs/BUG_AUDIT_v0.3.0_CE.md`、`docs/AUDIT_STATUS_2026-12-06.md`（以上皆因 `.gitignore` 排除 `docs/` 而不在版控）*
