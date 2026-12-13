# LLMZIP 0.3.0 CE — 最新狀況審計（2026-12-06，第五輪）

> 基準：`docs/BUG_AUDIT_v0.3.0_CE.md`（12/03 第四輪）
> 對象：HEAD `452fdb2` + 工作區 35 檔未提交修改（+904/-398）+ 新增 `deny.toml`、`dist/RELEASE_NOTES_v0.3.0.md`、簽章档
> 方法：git diff 逐檔走讀 + 當前源碼逐項複核（**不採信任何「已修復」登載**）+ 動態驗證 + 發布產物指紋實測
> 配套：`BUG_AUDIT_v0.2.0_CE.md`、`PERF_SECURITY_REVIEW_v0.2.0_CE.md`、`REAUDIT_v0.2.0_CE.md`、`BUG_AUDIT_v0.3.0_CE.md`

---

## 零、結論摘要

**這一輪修復的誠實度與完整度是五輪以來最好的一次**：上輪 P0 五項全部有實質落地，`cargo test --workspace` 從「連續兩次 LNK1104」變成 **75 passed / 0 failed**，clippy / fmt / cargo-deny 全綠，ADR 與文件也把「未啟用功能」講清楚了。

**但「程式修好了」不等於「可以出貨」——本輪實測抓到一個全新的發布阻斷項：**

> 🔴 **X-1：即將發布的 0.3.0 CE 安裝包是 11/24 的舊二進位，且與 12/05 產生的 SHA256SUMS / 簽章完全對不上。**
> `dist/llmzip-v0.3.0-windows-x86_64.zip` 與 `dist/bundle_v0.3.0/llmzip.exe` 的指紋是 `7972313F…`（11/24），而 `target/release/llmzip.exe` 與 `dist/SHA256SUMS.txt` 是 `06BE3471…`（12/05）。使用者下載後用 checksums 驗證**必然失敗**，而且拿到的是**不含 12/03–12/06 任何修復**的執行檔。

| 分級 | 數量 | 發布阻斷 |
|---|---|---|
| Critical | 1 | ✅ X-1 |
| High | 3 | ✅ X-2 / X-3 / X-4 |
| Medium | 5 | 建議 |
| Low | 4 | 可排程 |

---

## 一、12/03 → 12/06 變更盤點

- **無新提交**：HEAD 仍是 `452fdb2`，tag 仍只有 `v0.1.0` / `v0.2.0`，**尚未打 `v0.3.0` tag**（35 檔修改全為 uncommitted）。
- 版本仍為 `0.3.0`（workspace / pyproject / install 腳本已同步）。
- **依賴 major 升級**：`safetensors 0.4 → 0.8`（lock 0.8.0）、`object_store 0.10 → 0.14`（0.14.2，補 `ObjectStoreExt` import）、`pyo3 0.22 → 0.29`（0.29.3，全面改 `Python::detach` / `PyDict::new` / `Py<PyAny>` / `skip_from_py_object`）。
- 新增 `deny.toml`（cargo-deny 授權白名單）、`dist/RELEASE_NOTES_v0.3.0.md`、`dist/SHA256SUMS.txt(.sig)`、`dist/llmzip-release-key.asc`。
- `docs/reports/AUDIT_ATTESTATION.md` 整份重寫（見第二章）。

---

## 二、上輪 P0 / P1 修復閉環核查（逐項對照當前源碼）

### P0 五項

| 編號 | 上輪要求 | 實測 | 判定 |
|---|---|---|---|
| **V-1** | `vram` 接線或降級 | `ADR-0002` Status 改 `Proposed / Experimental (0.3.0 CE does not enable; API skeleton + mock only)`；README 第 1 行、301–308、448–454 四處標註；Release Notes / Attestation 明列「experimental mock-only, not wired to GPU」 | ✅ **完整修復** |
| **N-2** | 判別性 Q6_K 測試 | 新增 `tests/test_dequant_safetensors.rs:167 test_q6k_discriminatory_single_point_layout_guards`。我把舊「相鄰配對」佈局逐條代入驗算：`src[1]=1.0` 時舊碼會把非零 nibble 放進 `bytes[0]>>4`，新斷言 `== 0` 必失敗；`bytes[1] != 0` 亦必失敗。**確實能攔住 C-1 回歸** | ⚠️ **部分**：仍無 llama.cpp **golden bytes**，攔不住其他 ggml 不合規變體（ql 高低 nibble 對調、qh 2-bit 錯位、scales 排列錯等） |
| **N-3** | 殭屍鎖原子接管 | `io_prealloc.rs:101-109` 加「刪鎖前重讀 `read_to_string` 並比對 `current == content`」；同時 V-18 也修了（Windows `GetLastError` 區分 `ERROR_ACCESS_DENIED`/`ERROR_INVALID_PARAMETER`；Unix `EPERM → alive`、`ESRCH → dead`） | ⚠️ **部分**：只是「縮窗」，`比對完成 → remove_file` 之間仍可被他程換鎖，非 `flock`/`LockFileEx` 原子接管 |
| **V-2** | CI / workspace 測試 | `release.yml` 加 `env: CARGO_INCREMENTAL: "0"` + `Run workspace tests: cargo test --workspace`；**本機實測 `cargo test --workspace` EXIT=0、75 passed** | ✅ **主要症狀已修**（但 CI 步驟設計有新風險，見 X-3） |
| **V-6 / V-8 / R-1** | 補齊或明確標註 | V-6：CLI `strata` 與 Py `pull(strata)` 改為明確 `Err("not implemented in 0.3.0 CE")`；V-8：`--upstream-port` 從 `main.rs` **完全移除**；R-1：README / Attestation / Release Notes **三處明示「FFI / Python 單分片，多分片僅 CLI」** | ✅ **完整修復**（採用上輪建議的「誠實標註」路線） |

### P1 八項

| 編號 | 實測 | 判定 |
|---|---|---|
| V-3 FFI/Py 多分片 | 以文件明示取代（符合上輪「至少文檔明示」） | ✅ 文件閉環，代碼仍單分片 |
| V-4 progress | 本地分支補發 1 次事件（`lib.rs:320-330`）；測試補 `assertGreater(len(events), 0)` | ⚠️ **部分**：事件只在完成後發 1 次（非「串流中」）；`skipTest` 假綠仍在（見 X-5） |
| V-5 S3 核驗 | `lib.rs:271-297` 補 `staged_len == total_expected_bytes`、讀回前 4 bytes 比對 `GGUF`、`uploaded_bytes == total_expected_bytes`，**三道都在 `streamer.complete()` 之前** | ✅ **完整修復** |
| V-7 數值驗證 | CLI + Py `concurrency 1..=32`；`s3_part_size_mb 5..=512` + `checked_mul` | ⚠️ **`chunk_size=0` 例外**（見 X-6） |
| V-9 / V-10 vram gate / take | `vram/mod.rs` 與 12/03 逐字相同（`pub fn verify`、`take`、`saturating_sub`、`ping_gate.verify()`、自算 `expected_hex` 全在） | ❌ 未修；因已降級 experimental，優先級降 P2 |
| V-14 source 逐級 symlink | `security.rs` 這輪無變動 | ❌ 未修 |
| V-17 ollama temp 固定檔名 | `plugins/ollama.rs` 這輪無變動 | ❌ 未修 |

> **本輪與上一輪最大差別**：12/03 那次「報告說修了、程式沒改」；這一次 **P0 五項全部真的動了代碼或文件**，且文件誠實度大幅提升。這個方向請保持。

### 文件誠實度（特別肯定）

新版 `AUDIT_ATTESTATION.md` 與 `RELEASE_NOTES_v0.3.0.md` 明確寫出：單分片限制、cluster/swarm/Strata 未啟用、**`LineProfile::Auto` 只是 Fast 別名**、`verify` 只查 commit magic 不查內容完整性、`vram` 僅 mock、撤銷舊 `D3AB22DE…` 指紋與「25/35 passed」宣稱、宣告「This file is **not** a cryptographic signature」。這正是前四輪一直要求的處置。

---

## 三、本輪新發現

### 🔴 X-1【Critical｜發布產物過時 + checksums 矛盾】**

實測指紋與時間：

| 檔案 | SHA-256 | mtime |
|---|---|---|
| `target/release/llmzip.exe`（含本輪修復） | `06be3471ee8b…` | 2026-12-05 13:44 |
| `dist/SHA256SUMS.txt` 記錄值 | `06be3471ee8b…` | 2026-12-05 13:44 |
| `dist/bundle_v0.3.0/llmzip.exe` | **`7972313fead0…`** | **2026-11-24 08:45** |
| `dist/llmzip-v0.3.0-windows-x86_64.zip` 內的 `llmzip.exe` | **`7972313fead0…`** | **2026-11-24 08:46** |

`dist/package_release.ps1:12-26` 會把 `target/release/llmzip.exe` 複製進 bundle、重打包 zip、並產生 **3 行** checksums（zip / exe / dll）；但目前 `SHA256SUMS.txt` 只有 **1 行**，且 `.sig` 簽的就是這 1 行 → **腳本從 12/05 之後就沒被執行過**。

**三個後果**：① 使用者下載 zip 得到的是 11/24 舊 exe，不含 N-2/N-3/V-4/V-5/V-6/V-7/V-8 任何修復；② 用 SHA256SUMS 或 `.sig` 驗證下載檔必然失敗；③ checksums 缺「zip」與「dll」條目，即使檔案一致也無從驗證 downloaded artifact。

**修法（P0，發布前必做）**：
1. 執行 `dist/package_release.ps1`（或 CI 打包流程）重新產生 bundle / zip / SHA256SUMS；
2. **重新簽章** `SHA256SUMS.txt.sig`；
3. 把 `SHA256SUMS.txt` 補回 3 行（zip / exe / dll），並確認 `Get-FileHash` 對象是「使用者實際下載的檔案」；
4. 驗證 `dist/bundle_v0.3.0/llmzip.exe --version` 與新功能字串（例如 `not implemented in 0.3.0 CE`）確實存在。

> 附：`package_release.ps1:3-5, 12-16` 全是硬編碼 `e:\Dev\AI\LLMZIP\...` 絕對路徑，只能在这台机器跑，且該腳本位於被忽略的 `dist/`（見 X-4）。建議改用 `$PSScriptRoot` 相對路徑並納入版控。

---

### 🟠 X-2【High｜可重現性】`Cargo.lock` 不在版控，`install.sh --locked` fallback 必壞

`.gitignore:56` 是 `*.lock`，實測 `git check-ignore -v Cargo.lock` 命中、`git ls-files Cargo.lock` 為空。本輪剛把三個依賴升到 `pyo3 0.29.3` / `safetensors 0.8.0` / `object_store 0.14.2`，**沒有 lock 進版控就等於不同時間 / 不同機器會解析出不同版本**，與新版 Attestation 的「Reproducible checks」直接衝突。

更直接的功能 bug：`install.sh:35, 42` 的 fallback 是
```bash
cargo install --git "https://github.com/${REPO}.git" llmzip-cli --locked
```
repo 沒有 `Cargo.lock` → `--locked` 會拒絕「需要更新 lock file」而**直接失敗**。預編譯檔不存在時，安裝腳本的第二條路是死的。

**修法**：`.gitignore` 加 `!Cargo.lock` 並提交（Rust binary 專案官方建議），同時保留 `*.lock` 給其他用途；或至少把 install.sh 的 `--locked` 拿掉（不推薦）。

---

### 🟠 X-3【High｜CI 設計】`Run workspace tests` 在 5 個 matrix job 各跑一次，且缺 Python 環境

`release.yml:73-74`：
```yaml
- name: Run workspace tests
  run: cargo test --workspace
```
- matrix 有 **5 個 job**（ubuntu / macOS×2 / windows×2），每個都重跑一次全 workspace 測試（浪費且不必要）；
- 沒有 `--target ${{ matrix.target }}` → 與前一步 `cargo build --release --target ...` 用的是**不同 target 目錄**，等於整套重編；
- 沒有 `actions/setup-python`，但 `cargo test --workspace` 會編譯 `llmzip-py`（pyo3 0.29 + `abi3-py39`）；
- Windows 上 12/03 曾連續兩次 `LNK1104`，本輪雖通過，但 `CARGO_INCREMENTAL=0` 只解決 incremental lock，不保證消除 pyo3 cdylib/PDB 併行競爭；`fail-fast: false` 會讓單一 job 失敗時仍產出部分產物，狀態更混亂。

**修法**：把測試拆成獨立 `test` job（只跑 `ubuntu-latest` 一次，序列 `cargo test -p ...`），或至少加 `continue-on-error` 隔離 + `setup-python` + `--target`；打包 job 只做 build + package。

---

### 🟠 X-4【High｜「可重現」承諾落空】驗證命令依賴被 `.gitignore` 排除的檔案

`.gitignore` 刻意排除：`:10 dist/`、`:36 docs/`、`:37 CONTEXT.md`、`:38 AGENTS.md`、`:39 test_sandbox_qa.ps1`、`:56 *.lock`。實測 `git ls-files` 對 `docs/reports/AUDIT_ATTESTATION.md`、`dist/RELEASE_NOTES_v0.3.0.md`、`dist/SHA256SUMS.txt` **全部為空**。

而新版 `AUDIT_ATTESTATION.md:13-19` 的「Reproducible checks」第 18 行就是要執行 `.\test_sandbox_qa.ps1`，且該證書自己也在 `docs/` 裡 → **第三方 clone repo 後既看不到證書，也跑不了它列的命令**。四輪審計報告、`docs/adr/`（AGENTS.md 指定的 domain docs）、Release Notes、checksums、公鑰也全都不在版控。

**修法**：用 negation rules 把「需要公開的驗證資產」加回版控，例如
```gitignore
!docs/reports/
!docs/reports/AUDIT_ATTESTATION.md
!docs/adr/
!dist/RELEASE_NOTES_*.md
!dist/SHA256SUMS*
!dist/llmzip-release-key.asc
!test_sandbox_qa.ps1
!Cargo.lock
```
其餘機密 / 產物（`bundle_*`、`*.zip`、`*.exe`）維持忽略。

---

### 🟡 Medium（X-5 ~ X-9）

| 編號 | 問題 | 實測證據 |
|---|---|---|
| **X-5** | Python 測試 **skip 假綠仍在**。Attestation:24 寫「tests must not be accepted if skipped due to `ImportError`」，但 `test_llmzip_py.py` 兩個測試仍是 `except ImportError: self.skipTest(...)` | 本輪實跑 `python -m unittest discover -s crates/llmzip-py/tests -v` → `Ran 2 tests ... OK (skipped=2)` |
| **X-6** | **文件與實作不符**：`RELEASE_NOTES_v0.3.0.md:10` 宣稱「reject `chunk_size=0`」 | `swarm/merkle.rs:27-31` 是 `if chunk_size == 0 { 8 MiB }` **靜默 fallback**，不是 reject |
| **X-7** | 上輪 V-19 部分未收口：README:16 仍寫「請用 **v0.2.0** 重新量化」；:45/:71 「Rayon SIMD」（實為純量）；:57 「matches **upstream LFS SHA-256**」（實為本地自算自驗）；:58 「Line-Adaptive ... **Dynamically tunes**」（Auto = Fast，Attestation 已自承、README 未同步）；badge `tests-74` 實測 **75** | README.md 全文 |
| **X-8** | **N-3 重讀比對仍非原子**：`io_prealloc.rs:103-109` 比對 `current == content` 後才 `remove_file`，兩個進程在「比對 → 刪除」之間仍可交錯（機率極低但後果是雙寫輸出檔） | 建議 v0.4.0 改 `flock` / `LockFileEx` |
| **X-9** | 上輪 V-20 未修：Python `pull` 的 `lm-studio`(`:471`) / `jan`(`:492`) 仍 `auth_token: None`，私有 HF repo 會失敗；CLI 已用 `resolve_hf_token()` 統一 | `llmzip-py/src/lib.rs` |

### ⚪ Low（X-10 ~ X-13）

- **X-10**：`vram/mod.rs` 的 V-9 ~ V-13 五項缺陷全未動（假驗證 / `take` 洩漏 budget / `saturating_sub` / LRU 不同步 / 每層全量純量 SHA）→ 已降級 experimental，**v0.5.0 啟用前必修**，建議在 ADR 加一條「啟用前 gate 清單」。
- **X-11**：V-14（source symlink 未逐級、接受絕對路徑）、V-15（206 Content-Range 格式異常靜默放行）、V-16（`/api/pull` repo_id 未白名單、`/api/tags` 名稱格式）、V-17（ollama temp 固定檔名並發毀損）全未修。
- **X-12**：長期殘留 R-3（`abs_cursor == total_file_size` 精確比較）、R-4（純量 SHA + 雙哈希）、R-6（`LineProfile::Auto` = Fast，已在文件坦承）、N-4（MCP 同步阻塞）、N-7（AWQ resume 非位元一致）。
- **X-13**：`package_release.ps1` 硬編碼絕對路徑（見 X-1 附註）。

---

## 四、動態驗證結果（本輪實測）

| 檢查 | 結果 |
|---|---|
| `cargo test --workspace` | ✅ **EXIT=0，75 passed / 0 failed / 0 ignored**（含新增 Q6_K 判別性測試、MCP 6 項、core 22 unit、e2e 19） |
| `cargo clippy --workspace --all-targets -- -D warnings` | ✅ **0 warnings / 0 errors**（且本輪無 incremental lock 警告） |
| `cargo fmt --check` | ✅ 通過 |
| `cargo deny check licenses`（cargo-deny 0.22.3） | ✅ `licenses ok` |
| `python -m unittest discover -s crates/llmzip-py/tests -v` | ⚠️ `Ran 2 tests ... OK (skipped=2)` → X-5 |
| `dist/bundle_v0.3.0/llmzip.exe --version` | `v0.3.0`（但為 11/24 舊二進位） |
| 指紋比對 | ❌ `target/release` = `06BE3471…`、`SHA256SUMS` = `06BE3471…`、**bundle + zip = `7972313F…`** → X-1 |

> 與 12/03 對照：`cargo test --workspace` 從「連續兩次 LNK1104」→「75 passed」，V-2 的主要症狀已解除。但**測試全綠攔不到 X-1**（產物指紋不一致）與 **X-5**（skip 假綠），這兩項剛好都是「測試 outside 程式碼」的發布面問題。

---

## 五、發布建議（0.3.0 CE）

### P0 — 出貨前必做（預估 30 分鐘內可完成）
1. **X-1 重新打包並重簽**：執行 `dist/package_release.ps1` → 確認 `bundle_v0.3.0/llmzip.exe` 與 zip 內 exe 皆為 `06BE3471…` → SHA256SUMS 補回 3 行 → 重新產生 `.sig` → 用公鑰驗一次。
2. **X-2 提交 `Cargo.lock`**（`.gitignore` 加 `!Cargo.lock`），或移除 `install.sh` 的 `--locked`。
3. **X-3 CI 測試步驟隔離**：獨立 test job / `setup-python` / `--target` / 避免 5 job 重跑。
4. **X-4 把驗證資產加回版控**（negation rules），否則 Attestation 的「Reproducible」不成立。
5. **打 `v0.3.0` tag 並提交目前 35 檔修改**——目前所有修復都還在 uncommitted 工作區，CI checkout 會拿到舊的 `452fdb2`。

> 第 5 點其實是最容易被忽略的：上面所有修復若沒 commit，GitHub Actions / 任何 clone 都看不到。

### P1 — 建議本版處理
- X-5：`skipTest` 改為 CI 上 `fail`（用 env flag 控制），並在 CI 用 `maturin develop` 真正跑 Python 測試；
- X-6：`swarm_seed(chunk_size=0)` 真的回 `PyValueError`，或把 Release Notes 改成「falls back to 8 MiB」；
- X-7：README 四處過度宣稱與 badge 數值同步（尤其「upstream LFS SHA-256」與「Rayon SIMD」）；
- **N-2 補 golden bytes**：用 llama.cpp `quantize_row_q6_K_ref` 對固定 256-float 輸入產出 210 bytes hardcode 後 `assert_eq!`，這是唯一能攔住所有 ggml 變體的測試形態；
- **N-3 改 `flock` / `LockFileEx`** 原子接管。

### P2 — 可排程（v0.4.0 / v0.5.0）
X-8 ~ X-13、V-9 ~ V-17、R-3/R-4/R-6/N-4/N-7；`vram` 啟用前須先清完 V-9 ~ V-13。

---

## 六、一句話給決策者

**程式碼這輪修得很紮實（P0 全落地、75 測試 + clippy + fmt + deny 全綠、文件也終於誠實），但「出貨」還差最後一哩：現在 `dist/` 裡的安裝包是 11/24 的舊 exe，跟 12/05 的 checksums 和簽章對不上，而且所有修復都還沒 commit、也沒有 `v0.3.0` tag。先把 P0 五件事做完再上架。**

---
*本報告同樣位於被 `.gitignore:36 docs/` 排除的目錄，需按 X-4 建議納入版控。所有指紋、測試數、skip 結果皆為 2026-12-06 本機實測值。*
