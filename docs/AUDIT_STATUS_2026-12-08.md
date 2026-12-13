# LLMZIP 0.3.0 CE — 第七輪最新確認審計（2026-12-08）

> 基準：`docs/AUDIT_STATUS_2026-12-07.md`（第六輪）
> 方法：以 **git 狀態、當前源碼、實際執行結果、GitHub Actions run log** 為唯一依據，不採信任何報告／證書中的「已修復」登載
> 版本：HEAD `2f6712a` = `v0.3.0^{commit}`＝遠端 tag，工作區乾淨（僅 `.workbuddy/` 未追蹤）

---

## 0. 一句話結論

**這是一輪「原始碼零變更」的確認：12/07 → 12/08 沒有任何新提交、tag 未動、本地 `dist/` 指紋與 mtime 逐位元相同、`docs/` 無新報告、Release 資產未更新。** 但 GitHub Actions 上原本 `queued` 的 8 個 run 已結案，結論是 **`cancelled` ×2 + `failure` ×6，近期 14 個 workflow run 無一 success** —— 這把上輪 Y-2 從「未結案」升級為「已確認全滅」，並抓到兩個具體根因，其中一個**直接推翻上輪「`2f6712a` 做對了」的結論**。

---

## 1. 零變更盤點（四個維度）

| 維度 | 12/07 狀態 | 12/08 狀態 | 判定 |
|---|---|---|---|
| git | HEAD `2f6712a`、tag `v0.3.0`、4 提交 | **完全相同**，`git status` 僅 `?? .workbuddy/` | 無新提交 |
| 本地 `dist/` | bundle `7972313F…`（11/24 08:45）、sums `06BE3471…`（12/05 13:44）、zip `82B7EFE1…`（11/24） | **SHA-256 與 mtime 逐項相同** | 未重新打包 |
| `docs/` | 最新為 `AUDIT_STATUS_2026-12-07.md`（12/07 08:52） | 無新增檔案 | 無修復說明 |
| GitHub Release `v0.3.0` | 16 assets、publishedAt `2026-12-06T06:15:03Z`、無 `.sig`、無 `x86_64-apple-darwin` | **完全相同**，tag remote 仍 `a858b19` | 未重建 |

`.gitignore` 仍是 `dist/`（第 10 行）、`docs/`（第 36 行）、`*.lock`（第 56 行），**沒有任何 negation rule**；`git ls-tree -r v0.3.0 | grep -cE "^(docs|dist)/"` = **0**。

---

## 2. 🔴 本輪最重要：CI 結案 = 全滅，且根因指向上輪被判定「做對」的提交

12/07 時 `gh run list` 顯示 8 個 run 為 `queued`（當時無法判定成敗）。12/08 全部 `completed`：

| run | commit | 結論 | workflow |
|---|---|---|---|
| 47643171876 / 47643165382 | `2f6712a` | **cancelled ×2** | Release Multi-Platform |
| 47643165326 / 47643142383 | `2f6712a` | **failure ×2** | Build Python Wheels |
| 47630856118 / 47630836290 | `e02d7df` | **failure ×2** | Release Multi-Platform |
| 47630836353 / 47630813911 | `e02d7df` | **failure ×2** | Build Python Wheels |
| 47616538053 / 47616530561 / 47616530493 / 47616490582 | `9473f10` | **failure ×4** | Release + Wheels |
| 47616393673 / 47616392800 | `59916ce` | **failure ×2** | Wheels + workflow-level |

**近期 14 個 workflow run，success = 0。** Release 上的 16 個資產沒有任何一個成功的完整 workflow run 可背書 → 無法追溯由哪個 commit 產出，tag 與二進位同版無法保證（Y-2 正式坐實）。

### Z-1〔Critical｜新，推翻上輪結論〕`2f6712a` 讓 Release workflow 的 macOS job 連結失敗

`gh run view 47630856118 --log-failed`（`e02d7df` / Release，macOS job）：

```
"_PyExc_NotImplementedError", referenced from: ... llmzip_py ...
"_PyExc_OverflowError",  referenced from: ... libpyo3 ...
clang: error: linker command failed with exit code 1
error: could not compile `llmzip-py` (lib) due to 1 previous error
##[error]Process completed with exit code 101.
```

該 run 的 job 結果：`x86_64-pc-windows-msvc` ✅、`x86_64-unknown-linux-gnu` ✅、`aarch64-pc-windows-msvc` ✅、**`aarch64-apple-darwin` ❌ failure**、**`x86_64-apple-darwin` ⛔ cancelled**。

**因果鏈**：`2f6712a` 把 `extension-module` 從 `llmzip-py/Cargo.toml` 移除 → `cargo test --workspace`（release.yml 每個 matrix job 都跑）會編譯 `llmzip-py` 並**需要連結 libpython** → `release.yml` **沒有 `actions/setup-python`**（已 grep 確認，只有 `python_wheels.yml` 有）→ macOS runner 找不到 `_PyExc_*` 符號 → 連結失敗。

這解釋了三件事：① Release workflow 的 failure；② Release 資產**缺 `x86_64-apple-darwin`**（job 被 cancelled）；③ 上輪「`2f6712a` 是 pyo3 標準解法、做對了」**只在本機 Windows 成立，在 CI 上是錯的**。Windows 本機能過是因為系統有 Python 且 linker 找得到 libpython。

> 附帶：`cargo` 在 macOS job 另報 `unused dependency thiserror` 警告（`crates/llmzip-core/Cargo.toml:18`），本機 `clippy -D warnings` 未攔到（屬 cargo 的 unused-crate-dependencies 提示，非 clippy lint）。

**修法（一舉解決 Z-1 + Y-3）**：把 `Run workspace tests` 從 5 個 matrix job 移到**單一獨立 test job**，並在該 job 加 `actions/setup-python@v5`（`python-version: "3.11"`）；其餘 4 個 job 只做 build/package。或至少在 release.yml 每個 job 加 setup-python。

### Z-2〔High｜新〕`python_wheels.yml` 的 aarch64 Linux wheel 交叉編譯失敗

`gh run view 47643165326 --log-failed`（`2f6712a` / Wheels）：

```
ring-0.17.14/include/ring-core/asm_base.h:73:2: error: #error "ARM assembler must define __ARM_ARCH"
ToolExecError: ... "sccache" "aarch64-unknown-linux-gnu-gcc" ... aesv8-gcm-armv8-linux64.S
💥 maturin failed  → Failed to build a native library through cargo
##[error]The process '/usr/bin/docker' failed with exit code 1
```

該 run 的 job：sdist ✅、x86_64-linux ✅、windows-x64 ✅、aarch64-apple-darwin ✅、**aarch64-unknown-linux-gnu ❌**、x86_64-apple-darwin ⛔ cancelled。

與 LLMZIP 自身程式碼無關，是 `maturin-action` 的 manylinux docker + `sccache` + 交叉 gcc 編譯 `ring 0.17.14` ARM asm 的環境問題。修法：為該 target 設 `CFLAGS_aarch64_unknown_linux_gnu=-D__ARM_ARCH=8` / 改用 `cross`，或把 `ring` 換成 `aws-lc-rs`（`Cargo.lock` 中兩者並存）、或從 wheel matrix 移除該 target 並在 Release Notes 明示不支援。

### Z-3〔Medium〕`59916ce` 的 workflow-level failure

run `47616392800` 名稱直接是 `.github/workflows/release.yml`、jobs 為空 → 對應上輪已提的 job-level `if: ${{ secrets.GPG_PRIVATE_KEY != '' }}` 在 GitHub Actions 非法（`9473f10` 已修為 step 內判斷，但 59916ce 那次是壞的）。屬歷史紀錄，不影響當前 workflow 檔案。

---

## 3. 上輪 P0 五項回訪：**全部未動**

| 項 | 上輪建議 | 12/08 實況 | 判定 |
|---|---|---|---|
| **Y-1** 修 `has_windows_prefix` + 3 個絕對路徑斷言 | MCP 三個工具恢復絕對路徑 | ❌ `security.rs:45-51` 原封不動、`has_windows_prefix` 仍套在 `validate_source_path`（第 136 行）。**MCP stdio 三組對照實測**：`nonexistent.safetensors` → 到達讀檔；`E:/...` 與 `/tmp/...` → 雙重 `Security violation: ... in output path` | ❌ 未修，實測復現 |
| **Y-2** 讓 release workflow 成功一次、補 macOS x64 與簽章、tag 與二進位同版 | CI 有 success run | ❌ **全滅**（見第 2 節），Release 仍無 `.sig`、無 `x86_64-apple-darwin`；且找到 Z-1/Z-2 兩個根因 | ❌ 惡化（從 queued 變 confirmed failure） |
| **Y-3** workspace 測試拆單一 job / 加 retry | 消除 LNK1104 取樣風險 | ❌ `release.yml` 未改，5 個 matrix job 仍各跑一次 `cargo test --workspace`、無 retry。本機這次兩次都過（EXIT=0 / 75 passed）→ 再次證明是**間歇性**，單次通過不能宣告修好 | ❌ 未修 |
| **X-4** `.gitignore` negation | docs/dist 進 tag tree | ❌ 無 negation，tag tree 中 docs/dist = **0** | ❌ 未修 |
| **X-1** 重產本地 dist、三方指紋一致 | bundle/zip/sums/sig 同步 | ❌ 指紋與 mtime 與 12/07 **完全相同** | ❌ 未修 |

### P1 亦全數未動

- **X-5**：`python -m unittest` → `OK (skipped=2)`；`python_wheels.yml` 只 build + upload，從未跑 unittest；Attestation「skip 不可算通過」仍自相矛盾
- **X-6**：`swarm/merkle.rs:27` 仍 `if chunk_size == 0 { 8 MiB }` 靜默 fallback；`RELEASE_NOTES_v0.3.0.md:10` 仍寫「reject `chunk_size=0`」
- **X-7**：README 第 11 行 badge `tests-74`（實測 75）、第 16 行「用 **v0.2.0** 重新量化」、第 45/75/436 行「Rayon SIMD」「line-adaptive tuning」
- **Y-4** source symlink 只查頂層、**Y-5** `*.lock` 未清、**Y-6** `CONTRIBUTING.md:20` 仍寫「uses PyO3 extension-module, test separately with maturin」、**Y-7** 雙重錯誤前綴／dead condition — 全部原樣

---

## 4. 本機動態驗證（Windows，12/08）

| 檢查 | 結果 |
|---|---|
| `cargo test --workspace` 第 1 次 | ✅ EXIT=0（本輪未復發 LNK1104） |
| `cargo test --workspace` 第 2 次 | ✅ **75 passed** |
| `cargo test -p core -p cli -p ffi` | ✅ 75 passed |
| `cargo test -p llmzip-py` | ✅ 連結 OK，0 tests |
| `cargo clippy --workspace --all-targets -- -D warnings` | ✅ 0 warning |
| `cargo fmt --check` / `cargo deny check licenses` | ✅ 通過 / `licenses ok` |
| `cargo metadata --locked --no-deps` | ✅ EXIT=0（Cargo.lock 一致） |
| `python -m unittest discover -s crates/llmzip-py/tests -v` | ⚠️ `OK (skipped=2)` |
| MCP stdio 3 組路徑對照 | 🔴 絕對路徑仍全被拒（Y-1） |
| `gh run list`（近期 14 run） | 🔴 0 success / 2 cancelled / 12 failure |
| `gh release view v0.3.0` | 16 assets、publishedAt 12/06 06:15Z、無 `.sig`、缺 macOS x86_64 |

### 指紋對照（與 12/07 完全相同，無一變動）

| 對象 | SHA-256 | mtime |
|---|---|---|
| `target/release/llmzip.exe` | `06be3471…` | 12/05 13:44 |
| `dist/SHA256SUMS.txt`（唯一 1 行） | `06be3471…` | 12/05 13:44 |
| `dist/bundle_v0.3.0/llmzip.exe` | **`7972313f…`** | **11/24 08:45** |
| `dist/llmzip-v0.3.0-windows-x86_64.zip` | `82b7efe1…`（內 exe `7972313f…`） | 11/24 |
| GitHub Release `windows-x64.zip` 檔 | `a9460738…` | 12/06 |
| `SHA256SUMS-windows-x64.txt` 登載值 | `a9460738…` | ✅ Release 端自洽 |
| GitHub Release zip 內 `llmzip.exe` | `e93a76d2…` | 12/06 11:20 |

---

## 5. 出貨前 P0（按序）

1. **Z-1 + Y-3 一次解**：`release.yml` 加 `actions/setup-python@v5`，並把 `Run workspace tests` 抽成單一獨立 test job（其餘 matrix job 只 build/package）→ 同時消除 macOS libpython 連結失敗與 5 job 各賭一次 LNK1104 的風險
2. **Y-1**：修 `has_windows_prefix`（移除 `starts_with('/')`、僅保留 Windows 專屬前綴）、`validate_source_path` 移除該檢查，並補 3 個絕對路徑斷言（相對 / Windows drive / Unix root）
3. **Z-2**：修 aarch64 Linux wheel 的 `ring` `__ARM_ARCH` 交叉編譯，或從 matrix 移除並在 Release Notes 明示不支援
4. **讓 CI 至少成功跑完一次完整 release**，重建 Release 資產、補 `.sig`（設定 `GPG_PRIVATE_KEY`，或從 Attestation 移除簽章宣稱）、補 `x86_64-apple-darwin`，確認 tag commit 與對外二進位同版
5. **X-4 + X-1**：`.gitignore` 加 negation 把 `docs/`／`dist/`／Attestation／Release Notes／SHA256SUMS 放進 tag tree；重新執行打包腳本讓本地三方指紋與 Release 一致

**P1**（可緊接）：X-5 Python unittest 真正跑起來（CI 加 `maturin develop` + `unittest`，skip 視為 fail）、X-6 改回傳錯誤、X-7 README 五處、Y-4 逐級 symlink、Y-5/Y-6 文件與 gitignore、Z-1 附帶清掉 `thiserror` unused dependency。

---

## 6. 仍然做對、不要回退的部分

- ✅ `v0.3.0` annotated tag 已推 origin 且 `tag^{commit}` = HEAD，工作區乾淨（12/06 的最大阻斷已解除）
- ✅ `Cargo.lock` 在版控且 `--locked` 一致，`install.sh --git ... --locked` 可用
- ✅ pyo3 feature 拆分（`Cargo.toml` 不帶 / `pyproject.toml [tool.maturin] features` 帶）在**本機 Windows** 正確：`cargo test -p llmzip-py` 連結 OK、wheel 仍不連結 libpython —— 只是 CI 缺 setup-python 才爆（見 Z-1）
- ✅ `9473f10` 把非法的 `if: secrets.*` 改成 step 內 PowerShell 判斷（當前 workflow 檔案可解析）
- ✅ 本機 75 tests / clippy / fmt / deny 全綠，沒有功能性退化
- ✅ `CARGO_INCREMENTAL=0`、CI 產生的 per-platform `SHA256SUMS-*.txt` 與其資產自洽

---

## 7. 一句話

**這一輪沒有任何修復落地，但 CI 的 queued 雲霧散了 —— 露出的是 14 個 run 全滅，以及「上輪被我判定做對的 `2f6712a` 正是 macOS CI 斷裂元凶」這個反轉。在 Z-1（setup-python / 拆 test job）與 Y-1（MCP 絕對路徑）修好、並讓 release workflow 成功跑完一次之前，0.3.0 CE 仍不建議對外宣稱可用。**

---

*關聯報告：`docs/BUG_AUDIT_v0.2.0_CE.md`、`docs/PERF_SECURITY_REVIEW_v0.2.0_CE.md`、`docs/REAUDIT_v0.2.0_CE.md`、`docs/BUG_AUDIT_v0.3.0_CE.md`、`docs/AUDIT_STATUS_2026-12-06.md`、`docs/AUDIT_STATUS_2026-12-07.md`（以上皆因 `.gitignore` 排除 `docs/` 而不在版控）*
