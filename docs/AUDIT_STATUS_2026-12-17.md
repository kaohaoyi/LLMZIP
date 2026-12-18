# LLMZIP 0.3.0 CE — 最新審計（2026-12-17，第八輪）

> 基準：`docs/AUDIT_STATUS_2026-12-08.md`（第七輪）。
> 依據：**git 狀態、當前源碼、實際執行**，不採信任何既有報告或 commit message 的「已修復」登載。
> 範圍：12/08 → 12/17 的實際變更 + 上輪 P0/P1 逐項回訪 + 全盤複查。

---

## 0. 一句話結論

**七輪以來第一次 P0 全數閉環**：單一提交 `c21bf2a` 修掉 Z-1/Z-2/Y-1/Y-3/X-1/X-4 等全部阻斷項，`v0.3.0` tag 重新指向它，GitHub Actions 4 個 run 全部 success（Release workflow 6 jobs + Wheels 6 jobs），tag 與 Release 二進位同版可追溯。**0.3.0 CE 可以對外宣稱可用**；但 CI 產出的 `SHA256SUMS-*.txt` 全是 CRLF，標準 `sha256sum -c` 在 Linux/macOS 全數失敗（A-1），建議出貨前先修。

---

## 1. 變更盤點

| 維度 | 12/08 狀態 | 12/17 狀態 |
|---|---|---|
| HEAD | `2f6712a` | **`c21bf2a`**（+1 提交，2026-12-13 15:49） |
| `v0.3.0` tag | 指向 `2f6712a` | **指向 `c21bf2a`**（與 HEAD 同 commit） |
| 提交內容 | — | `fix(security,ci,swarm,docs): remediate P0+P1 (Z-1/Z-2/Y-1..Y-7/X-1/X-4..X-7)`，**34 檔 +2209/-97** |
| 工作區 | 乾淨 | 僅 2 個 untracked：`dist/RELEASE_NOTES_v0.1.0.md`、`v0.2.0.md` |
| CI runs | 近期 14 個，success = 0 | **c21bf2a 的 4 個 run 全部 success**；舊的 12 個 failure/cancelled 仍在歷史 |
| Release 資產 | 16 個、缺 macOS x64 | **21 個**，含 `x86_64-apple-darwin` 的 `.pkg` / `.tar.gz` / `SHA256SUMS` |
| 本地 dist | 11/24 舊 exe `7972313F…` | **12/13 15:48 重打包**，三方自洽（見 §3） |
| 版控資產 | `docs/` + `dist/` 被忽略、tag tree 零命中 | **tag tree 含 21 個 docs + 4 個 dist + `Cargo.lock`** |

---

## 2. 上輪 P0 逐項回訪：**全數真修**

| 項 | 判定 | 具體證據 |
|---|---|---|
| **Z-1** CI 缺 `setup-python` → macOS 找不到 `_PyExc_*` | ✅ 真修 | `release.yml` 新增獨立 `test` job（`ubuntu-latest` + `actions/setup-python@v5` 3.11 + fmt/clippy/test），`build` 加 `needs: [test]`；5 個 matrix job **不再**跑 `cargo test --workspace`，只 `cargo build --locked -p llmzip-cli -p llmzip-ffi --release --target`。`macos-13` → `macos-latest`。 |
| **Z-2** aarch64 Linux `ring 0.17.14` 交叉編 `__ARM_ARCH` | ✅ 真修 | `python_wheels.yml` 加 `CFLAGS_aarch64_unknown_linux_gnu: "-D__ARM_ARCH=8"`、`sccache: ${{ matrix.target != 'aarch64-unknown-linux-gnu' }}`；成功 run `49085444255` 的 `Build Wheels (aarch64-unknown-linux-gnu)` = success。 |
| **Y-1** MCP 絕對來源路徑癱瘓 | ✅ 真修（實測） | `has_windows_prefix()` 移除 `starts_with('/')` 等；`validate_target_path` 才檢查 `raw.starts_with('/')`，`validate_source_path` 只保留 `has_windows_parent_dir`；補 `source_absolute_paths_are_accepted` 測試（Unix root / Windows drive / 相對 3 個 assert + `../` 拒絕）。**MCP stdio 三組對照實測**：`nonexistent.safetensors`、`E:/Dev/AI/LLMZIP/nonexistent.safetensors`、`/tmp/nonexistent.safetensors` 三者都到達 `fs::read`（`Failed to read source file ...`），不再出現 `Security violation`。 |
| **Y-3** Windows LNK1104 間歇性 | ✅ 緩解 | 測試抽成單一 Linux job（避免 Windows 多 crate 併行連結）。本輪本機 `cargo test --workspace` **一次即 EXIT=0 / 76 passed**；CI 只在 ubuntu-latest 跑，該風險路徑已移除。間歇性本質未除，但不再影響 CI。 |
| **X-4** `.gitignore` 排除 docs/dist | ✅ 真修 | 移除 `docs/` 規則；`dist/` 改為只忽略二進位（`dist/bundle_*/`、`*.zip`、`*.tar.gz`、`*.deb`、`*.pkg`、`*-setup.exe`）；加 `!Cargo.lock`；另加 `.workbuddy/` 忽略。四輪審計報告、ADR、Attestation、Release Notes、打包腳本全部進 tag（`git ls-tree -r HEAD` 已核）。 |
| **X-1** 本地 dist 過時 + sums 矛盾 | ✅ 主體已修 | 12/13 15:48 重跑打包：`zip c149652e…`、`exe 14958a62…`、`dll be7d408f…` 三行 sums **全部對得上**；`bundle_v0.3.0/llmzip.exe` == `target/release/llmzip.exe` == zip 內 `llmzip.exe` == sums 第 2 行；`llmzip.exe --version` 回報 `v0.3.0`。舊的 `7972313F…`（11/24）/ `06BE3471…`（12/05）已消失。**但格式有缺陷 → A-1**。 |
| **Y-2** CI 從沒成功跑完 0.3.0 | ✅ 閉環 | `gh run view 49085444310`：`completed / success / push / c21bf2acc…`，6 jobs 全 success（1 test + 5 build）；`gh run view 49085444255` 的 6 個 wheel jobs 全 success。tag、CI、Release 三者現可按 `c21bf2a` 串起來。 |

### P1 回訪

| 項 | 判定 |
|---|---|
| X-5 Python `OK (skipped=2)` 假綠 | ✅ CI 新增 `Test built wheel (fail on skip)`，`LLMZIP_REQUIRE_PY_MODULE=1`；`_import_llmzip` 在該模式下 `self.fail(...)`。本機實測：一般模式 `OK (skipped=2)`（未裝 wheel，預期）、`=1` 模式 `FAILED (failures=2)` → 機制有效。 |
| X-6 `chunk_size=0` 靜默 fallback | ✅ `Chunker::split` 改回傳 `Result<_, LlmZipError>` 並明確 `SwarmError`；`seeder.rs`、`llmzip-py/lib.rs`、`test_p2p_swarm.rs` 三處呼叫端同步；補 `chunk_size=0 must be rejected` 斷言與 Python `assertRaises(ValueError)`。 |
| X-7 README 過時話術 | ✅ badge `tests-76 passed`（**實測 76**）、「re-quantize using v0.3.0+」、`Rayon Parallel Quant`（移除 SIMD）、`Stream SHA-256 Verified`（移除 upstream LFS）、`Configurable Batch Pipeline` + `auto aliases fast`、benchmark 環境改 Rayon parallel。 |
| Y-4 source symlink 只查頂層 | ✅ 抽出 `reject_symlinks(path)` 逐級 `symlink_metadata`，target 與 source 共用。 |
| Y-5 `*.lock` 規則未清 | ⚠️ 功能已修（`!Cargo.lock` negation 生效、`cargo metadata --locked` EXIT=0），但 `*.lock` 規則本身仍留在 `.gitignore`，屬語義殘留、低風險。 |
| Y-6 CONTRIBUTING 矛盾 | ✅ 改成 `cargo clippy --locked --workspace --all-targets -- -D warnings` / `cargo test --locked --workspace`，並說明 pyo3 `extension-module` 只存在於 `[tool.maturin] features`。 |
| Y-7 雙重前綴 + dead condition | ✅ `mcp.rs` 四處 `format!("Security violation: {}", sec_err)` → `sec_err.to_string()`；錯誤文字改為 `disallowed root, prefix drive or symlink`。 |

### 其他確認做對的

- `crates/llmzip-core/Cargo.toml` 移除重複的 `thiserror = "1.0"`，`Cargo.lock` 收斂到單一 `thiserror 2.0.21`（移除 1.0.69 與重複 impl）—— 依賴樹變乾淨，編譯通過。
- `dist/RELEASE_NOTES_v0.3.0.md` 誠實列出「Not enabled in 0.3.0 CE」（cluster / swarm / strata / VRAM / Auto / `--deep`）。
- `docs/reports/AUDIT_ATTESTATION.md` 已改寫為誠實版：明確「**not** a cryptographic signature」、不要用 stale hashes、`D3AB22DE...` / `25 passed` / `35 passed` 全部標為無效、`.sig` 只在 `GPG_PRIVATE_KEY` 配置時產生、Python skip 不可算通過。
- `on.push.tags` 之外新增 `branches: [main]`，但 `Upload artifacts to Release` 有 `if: startsWith(github.ref, 'refs/tags/')` guard，不會誤傳 Release。

---

## 3. 三方指紋對照（本輪實測）

| 對象 | SHA-256 |
|---|---|
| `dist/SHA256SUMS.txt` 第 1 行 ↔ `dist/llmzip-v0.3.0-windows-x86_64.zip` | `c149652e…` ✅ |
| 第 2 行 ↔ `bundle_v0.3.0/llmzip.exe` ↔ `target/release/llmzip.exe` ↔ zip 內 `llmzip.exe` | `14958a62…` ✅ |
| 第 3 行 ↔ `bundle_v0.3.0/llmzip_ffi.dll` ↔ `target/release/llmzip_ffi.dll` | `be7d408f…` ✅ |
| GitHub Release `llmzip-v0.3.0-windows-x64.zip` ↔ `SHA256SUMS-windows-x64.txt` | `046792bd…` ✅（自洽） |
| Release zip 內 `llmzip.exe` | `80a5e4f8…`（與本地不同建置，見 A-2） |

**mtime**：`dist/SHA256SUMS.txt`、`bundle exe`、`target/release exe`、zip 全為 `2026-12-13 15:48` → 同一次打包。

---

## 4. 本輪新發現

### 🔴 A-1〔High〕所有 `SHA256SUMS-*.txt` 為 CRLF，標準 `sha256sum -c` 在 Unix 全失效

CI 用 `Set-Content -Path $sumFile -Value $lines -Encoding ascii`（Windows pwsh 寫 `\r\n`），本地 `package_release.ps1` 用 `Out-File -Encoding utf8`（PS 5.1 寫 **UTF-8 BOM** + CRLF）。實測：

```
# 本地
cd dist && sha256sum -c SHA256SUMS.txt
sha256sum: 'llmzip.exe'$'\r': No such file or directory
sha256sum: WARNING: 1 line is improperly formatted     # BOM 讓第 1 行格式錯誤
sha256sum: WARNING: 2 listed files could not be read

# Release（抽查 3 個平台，CR=3 全部 CRLF）
sha256sum -c SHA256SUMS-windows-x64.txt          → 3 listed files could not be read
```

`xxd` 確認本地檔首 3 bytes = `ef bb bf`；`SHA256SUMS-windows-x64.txt`、`SHA256SUMS-x86_64-unknown-linux-gnu.txt`、`SHA256SUMS-x86_64-apple-darwin.txt` 每行皆帶 `\r`。

**影響**：Release 上 5 個平台的 checksum 檔，Linux/macOS 使用者照 README / Attestation / Release Notes 建議執行 `sha256sum -c` **全部失敗**；hash 值本身正確，是格式讓驗證流程不可用 —— 又一個「內容對、但流程走不通」的假綠。

**修補**（CI `release.yml`）：

```powershell
$lines = foreach ($name in $names) { "$((Get-FileHash $name -Algorithm SHA256).Hash.ToLower())  $name" }
[System.IO.File]::WriteAllLines((Join-Path (Get-Location) $sumFile), [string[]]$lines, (New-Object System.Text.UTF8Encoding $false))
# 或：Set-Content -Path $sumFile -Value $lines -Encoding utf8NoBOM 後再統一轉 LF
```

本地 `package_release.ps1` 同樣改用 `UTF8Encoding($false)` + 明確 `\n`。修完請在 Linux 上實跑一次 `sha256sum -c`。

### 🟠 A-2〔Medium〕本地 bundle 與 GitHub Release 是兩套不同二進位，Attestation 會誤導

本地 exe `14958a62…`（12/13 本機 release build）≠ Release zip 內 exe `80a5e4f8…`（12/13 CI windows-latest build）。兩套 sums 各自自洽，但 `AUDIT_ATTESTATION.md` 的「Publish `SHA256SUMS` with the release tag and verify install scripts against it」配上 tag 內的 `dist/SHA256SUMS.txt`，會讓第三方拿本地 hash 去核 Release 資產而失敗。

建議在 Attestation / Release Notes 明確區分：`dist/SHA256SUMS.txt` 只適用於本地 bundle，Release 資產一律以 `SHA256SUMS-<platform>.txt` 為準；或讓 CI 產出的 Windows 資產直接進 `dist/` 取代本機打包。

### 🟠 A-3〔Medium〕Attestation 的「可重現驗證命令」仍跑不了

`docs/reports/AUDIT_ATTESTATION.md` 列了 `powershell -NoProfile -ExecutionPolicy Bypass -File .\test_sandbox_qa.ps1`，但該檔被 `.gitignore:44 test_sandbox_qa.ps1` 排除、`git ls-tree -r HEAD` 零命中（僅本機 12/05 存在，14,901 bytes）。X-4 把 docs/dist 加回版控時漏了它 → 第三方 clone 後第一條可重現命令就失敗。另兩份 `docs/reports/qa-novice-ux-audit-report*.md` 已進版控，唯獨腳本沒有。

### 🟠 A-5〔Medium〕Release 21 個資產無任何 detached signature

`gh release view` 資產清單中 `.sig` / `.asc` 零命中；`Sign SHA256SUMS (optional GPG)` 因 `GPG_PRIVATE_KEY` secret 未配置而 skip，`dist/llmzip-release-key.asc`（400 bytes 公鑰）進了版控但沒有對應簽章。Attestation 已誠實說明「.sig only when secret configured」，不算過度宣稱，但 `SECURITY.md` / Release Notes 未提示使用者「目前無簽章可驗」，與「Cryptographic Commit Lock」的品牌話術仍有落差（該詞已改指檔案魔數鎖，尚可）。

### 🟡 A-6〔Low〕Y-1 修復的副作用：source 端重新接受 UNC / drive 前綴

`validate_source_path` 現在完全不呼叫 `has_windows_prefix`，連 `\\` 開頭也不查。MCP stdio 實測：

```
\\server\share\x.safetensors  → Failed to read source file ... (ネットワーク パス...)
C:\models\x.safetensors        → Failed to read source file ...
..\secret.safetensors          → Security violation: Path traversal ...（parent dir 仍有效）
```

與 `e02d7df`「reject Windows drive and UNC paths on Unix」的意圖相反；`reject_symlinks` 對 `Component::Prefix` 以 `PathBuf::push` 重建 buffer，Unix 上 UNC 被當單一 `Normal` 組件只檢查一次。source 僅用於 `fs::read`，不寫檔，風險可控；建議在 `cfg(unix)` 下明確拒絕 `raw.starts_with('\\')` 並補一條回歸斷言，避免日後被沿用成寫入路徑。

### 🟡 A-4〔Low〕`docs/COMMUNITY_ROADMAP.md` 與現況矛盾

新進版控的文件是 `marketing/comment_watcher.py` 自動生成的舊稿：仍把 PyPI Wheel、Docker 映像列為「v0.1.1 未完成」，把 S3/HTTP Range、Safetensors 逆向匯出列為「v0.2.0 未完成」，GDS 列為「v0.3.0 未完成」；並引用不存在的 `marketing/community_feedback.jsonl`。0.3.0 已發布，這份路線圖會讓讀者誤判功能範圍。建議標註為歷史行銷資料或更新。

### 🟡 A-7〔Low〕CI / 打包的可移植性與成本

- `dist/package_release.ps1` 硬編碼 `e:\Dev\AI\LLMZIP`（7 處），換機器即失效。
- `release.yml` 在非 tag push 時 `RAW_TAG` fallback 硬編碼 `"v0.3.0"`，未來 0.4.0 push main 會產生 v0.3.0 命名的暫存產物（有 upload guard，不會誤傳）。
- `on.push.branches: [main]` 讓每次 push main 都跑完整 5 平台 build（約 6 jobs），成本偏高但功能無誤。

### 🟡 A-8〔Low〕兩個平台的 wheel 產物未功能驗證

`python_wheels.yml` 對 `aarch64-unknown-linux-gnu` 與 `x86_64-apple-darwin` 設 `test_wheel: false`（為避開交叉編譯環境限制），其餘 3 平台跑 `pip install` + unittest。這兩個平台的 wheel 只保證編得出，不保證能 import 與執行。

### 🟡 A-9〔Low〕X-4 negation 的殘留

`dist/RELEASE_NOTES_v0.1.0.md`、`v0.2.0.md` 因 `dist/` 不再整體忽略而變成 untracked，尚未進版控；`dist/bundle_*/`、`dist/*.zip` 仍被忽略（二進位不進版控，合理）。

---

## 5. 動態驗證結果（2026-12-17）

| 檢查 | 結果 |
|---|---|
| `cargo test --workspace` | **EXIT=0，一次通過，76 passed / 0 failed**（與 README badge 一致） |
| `cargo clippy --workspace --all-targets -- -D warnings` | EXIT=0，0 warning |
| `cargo fmt --check` | EXIT=0 |
| `cargo deny check licenses` | `licenses ok` |
| `cargo metadata --locked --no-deps` | EXIT=0（`Cargo.lock` 一致） |
| MCP stdio 對照實測 | 5 組（相對 / Windows drive / Unix root / UNC / parent-dir），結果見 §2、A-6 |
| Python unittest | 一般 `OK (skipped=2)`；`LLMZIP_REQUIRE_PY_MODULE=1` → `FAILED (failures=2)`（機制有效） |
| GitHub Actions | `49085444310` Release workflow 6/6 success；`49085444255` Wheels 6/6 success；兩者 headSha = `c21bf2acc…` = tag deref |
| Release 資產 | 21 個，含 macOS x64；`.sig` 0 個（A-5） |
| 指紋 | 本地三方自洽（§3）；Release sums 自洽但格式壞（A-1） |

---

## 6. 發布建議

**可以對外宣稱 0.3.0 CE 可用** —— 這是七輪以來第一次同時滿足：P0 全閉環、CI 完整成功一次、tag 與 CI 產物同 commit、本地與 Release 各自指紋自洽、76 測試全綠、clippy/fmt/deny/--locked 全通過。

**出貨前建議先修 2 件（約 20 分鐘）**

1. **A-1** 統一 `SHA256SUMS-*.txt` 為 UTF-8 無 BOM + LF，並在 Linux 實跑 `sha256sum -c` 一次；同步修 `dist/package_release.ps1`。
2. **A-3** 把 `test_sandbox_qa.ps1` 加進版控（或在 Attestation 移除該命令），讓「可重現驗證」真正可重現。

**0.3.1 待辦**：A-2 指紋歸屬說明、A-5 配置 `GPG_PRIVATE_KEY` 讓 `.sig` 落地、A-4 更新路線圖、A-6 Unix UNC 明確拒絕、A-7 移除硬編碼、A-8 補交叉平台 wheel 測試、A-9 補兩個歷史 Release Notes。

**不要回退的修復**：`c21bf2a` 全部、`2f6712a`（pyo3 feature 拆分 + CI setup-python 配套）、`9473f10`、`Cargo.lock` 版控、`e02d7df` 中仍有效的 parent-dir / DOS device / symlink 檢查。

---

## 7. 與前七輪的閉環曲線

| 輪次 | 日期 | 核心結論 |
|---|---|---|
| 1 | 11/15 | 0.2.0 BUG 審計：C-1 Q6_K 與 ggml 不相容等 4 Critical |
| 2 | 11/15 | 性能/安全補充：殭屍鎖、symlink、SHA 純量瓶頸 |
| 3 | 11/?? | 修復覆核：14 項修好、6 殘留、7 新問題（含 Linux 編譯斷裂） |
| 4 | 12/03 | 0.3.0 審計：`vram/` 孤兒模組、修復閉環 4 真 3 假 |
| 5 | 12/06 | P0 全落地、75 測試全綠，但發布產物過時且與 checksums 矛盾 |
| 6 | 12/07 | 4 提交 + tag；`e02d7df` 把 MCP 絕對路徑關掉（Y-1） |
| 7 | 12/08 | 原始碼零變更；CI 結案 14 run 全滅，Z-1 反轉 `2f6712a` 為元凶 |
| **8** | **12/17 07:33** | **`c21bf2a` 一次修掉全部 P0，CI 4 run 全 success，tag 與 Release 同版；僅餘 A-1 格式缺陷** |
| **9** | **12/17 14:35** | **`2176fb5` 修掉 A-1/A-3/A-9，Release 重建後 sums 3/3 OK；0.3.0 CE 可正式發布，僅餘 A-10 與既有 Low 級殘留** |

---

## 8. 補充審計（12/17 14:35，第九輪）

> 本節為同日第二次審計，盤點 07:33 → 14:35 的變更並回訪上輪建議先修的 A-1 / A-3。不另建新報告，直接續寫本檔。

### 8.1 變更盤點

| 維度 | 07:33 | 14:35 |
|---|---|---|
| HEAD / `v0.3.0` tag | `c21bf2a` | **`2176fb5`**（10:23，8 檔 +633/-4），tag 同步、工作區乾淨 |
| 提交 | — | `fix(ci,dist): enforce UTF-8 no-BOM LF checksums (A-1) and track test_sandbox_qa.ps1 (A-3)` |
| CI | 4 run success | **再 +4 run 全 success**：`49958963523`/`49958963593`（push main）、`49958975892`/`49958976094`（push `v0.3.0`）；tag run 6 jobs 全綠 |
| Release | `c21bf2a` 產物 | **12/17 02:25 重建**（`created_at 02:24:07Z`、`published_at 02:25:29Z`、`target_commitish=main`），20 個資產 |
| `dist/SHA256SUMS.txt` | BOM + CRLF，首行 `c149652e…` | **無 BOM / CR=0 / LF**，首行 `95f3a006…`（10:23 重新打包） |

### 8.2 A-1 回訪：✅ 真修（含 Release 端產物）

- `release.yml:182` 與 `dist/package_release.ps1:27` 皆改為
  `[System.IO.File]::WriteAllText(..., (($lines -join "`n") + "`n"), (New-Object System.Text.UTF8Encoding $false))`。
- 本地：`xxd` 首 3 bytes 為 hex hash（無 `ef bb bf`）、`od -c` 行尾 `\n`；zip `95f3a006…`、exe `14958a62…`、dll `be7d408f…` 三行 hash 全部對得上，bundle/target/zip 內 exe 一致（exe/dll 仍為 12/13 建置，僅重新壓縮 zip）。
- **Release 端實測**（tag push run 已重新上傳資產）：下載 3 個 windows-x64 資產到同目錄後
  `sha256sum -c SHA256SUMS-windows-x64.txt` → **3/3 OK**；`od -c` 顯示行尾純 `\n`。
- 方法更正：上輪以 `grep -c $'\r'` 判定 CR 數在 Git Bash（MSYS）有假陽性；本輪以 `od -c`／`xxd` 位元組與 `sha256sum -c` 實際結果為準。上輪 Release sums 確為 CRLF（當時 `sha256sum -c` 明確報 `$'\r'`），現已修復。
- 數字更正：上輪報告寫「Release 21 個資產」，逐項清點實為 **20**，本輪亦 20，兩者一致。

### 8.3 A-3 / A-9 回訪：✅ 真修

`.gitignore` 移除 `test_sandbox_qa.ps1` 規則；367 行 QA 腳本、`dist/RELEASE_NOTES_v0.1.0.md`、`v0.2.0.md`、以及本審計報告全數進 tag（`git ls-tree -r HEAD` 已核）。`Parser::ParseFile` 回報 `PARSE_OK`，腳本參照的 `.\target\release\llmzip.exe` 存在 → Attestation 的「可重現驗證命令」現在第三方 clone 後可執行。

### 8.4 🟡 A-10〔Low/Medium，新發現〕本地 `dist/SHA256SUMS.txt` 無單一工作目錄可一次全綠

格式修好後暴露出原本被 BOM/CRLF 掩蓋的路徑問題：三行中 zip 在 `dist/`，而 `llmzip.exe` / `llmzip_ffi.dll` 在 `dist/bundle_v0.3.0/`。

```
cd dist                && sha256sum -c SHA256SUMS.txt  → zip OK；exe/dll FAILED open or read
cd dist/bundle_v0.3.0  && sha256sum -c ../SHA256SUMS.txt → exe/dll OK；zip FAILED open or read
```

**修法**：`package_release.ps1` 把第 2/3 行輸出為相對 `distDir` 的路徑（`bundle_v0.3.0/llmzip.exe`、`bundle_v0.3.0/llmzip_ffi.dll`），或在文件中明確標註驗證工作目錄。Release 端的 per-platform sums 與資產同目錄，不受影響。

### 8.5 其餘殘留（全數未動，維持既有分級）

| 項 | 現況 |
|---|---|
| A-2 | 三套不同二進位：本地 `14958a62…`、Release 12/13 `80a5e4f8…`、Release 12/17 **`e04f8ccb…`**（每次 CI MSVC 重建皆異 → 非 bit-for-bit 可重現建置）。各自 sums 自洽，Attestation 仍缺「資產歸屬」說明。 |
| A-4 | `docs/COMMUNITY_ROADMAP.md` 仍停留在 v0.1.1 舊稿、引用不存在的 `marketing/comment_watcher.py`。 |
| A-5 | 20 個資產仍無任何 `.sig`（`GPG_PRIVATE_KEY` 未配置）。 |
| A-6 | `validate_source_path` 仍接受 UNC / drive 前綴（僅讀檔，風險可控）。 |
| A-7 | `package_release.ps1` 仍有 11 處硬編碼 `e:\Dev\AI\LLMZIP`；`release.yml` 非 tag push fallback `v0.3.0`。 |
| A-8 | `python_wheels.yml` 仍有 2 個 `test_wheel: false`（aarch64 Linux / x86_64 macOS wheel 未功能驗證）。 |

### 8.6 動態驗證（14:35）

`cargo test --workspace` **EXIT=0 / 76 passed**｜`clippy -D warnings` 0 warning｜`fmt`／`cargo deny licenses`／`--locked` 全綠｜MCP 絕對路徑 smoke 到達 `fs::read`｜Release sums 3/3 OK｜QA 腳本 PARSE_OK。

### 8.7 結論

**A-1 與 A-3 已閉環，0.3.0 CE 可正式對外發布。** 這是八輪以來第一次同時具備：P0 全修、CI 完整成功（8 個 success run）、tag 與 Release 由同一 commit 觸發、checksums 在 Linux 可標準驗證、可重現 QA 腳本在版控內、76 測試與四項品質檢查全綠。

剩餘唯一影響使用者操作流程的是 **A-10**，建議 0.3.1 修；A-2（歸屬說明）、A-5（GPG 簽章）屬可追溯性與供應鏈增強，A-4/A-6/A-7/A-8 為低優先維運項。
