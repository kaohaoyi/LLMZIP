# LLMZIP 0.3.0 CE — 審計（2026-12-18，第十輪）

> 基準：`docs/AUDIT_STATUS_2026-12-17.md`（含 §8 第九輪補充）。
> 依據：git 狀態、當前源碼、實際執行，不採信任何「已修復」登載。

---

## 0. 一句話結論

**這是一輪「原始碼零變更」的驗證輪**：HEAD/tag 仍 `2176fb5`、CI 無新 run、Release 20 資產與 dist 指紋/mtime 全與昨日相同。把時間投入前九輪從未實跑過的角落，結果 **`test_sandbox_qa.ps1` 實跑 35/35 全綠**、Rust 全檢 76 passed 全綠；但在「安裝腳本、多語文件、CI 自動回覆」三處抓到 4 個前九輪未覆蓋的一致性缺陷，其中 `issue_responder.yml` 會對每個新 issue 自動發送與 0.3.0 實況矛盾的資訊。**0.3.0 CE 發布狀態不變（仍可發布），但 B-1 / B-6 建議列 0.3.1 優先。**

---

## 1. 變更盤點（12/17 14:35 → 12/18 09:02）

| 維度 | 昨日下午 | 現在 | 判定 |
|---|---|---|---|
| HEAD / `v0.3.0` tag | `2176fb5` | `2176fb5` | 未動 |
| 工作區 | 僅報告 §8 未提交 | 仍僅 `M docs/AUDIT_STATUS_2026-12-17.md`（+64/-1） | 唯一差異 |
| CI runs | 8 個 success（最近 12/17 02:24Z） | 無新 run | 未動 |
| Release | 20 資產，`published_at 2026-12-17T02:25:29Z` | 完全相同 | 未動 |
| `dist/SHA256SUMS.txt` | `95f3a006…` / 無 BOM / LF，10:23 | 相同 mtime 與內容 | 未動 |
| `release.yml` / `package_release.ps1` / Attestation / Roadmap | 12/17 10:23 等 | mtime 全同 | 未動 |

**觀察**：昨天追加的報告 §8 尚未 commit → tag 內的 `docs/AUDIT_STATUS_2026-12-17.md` 仍是 197 行版本，第九輪結論不在版控。低優先，但若要讓 CI checkout 拿到完整審計軌跡，應補一次提交（此提交只動文件，不影響任何二進位指紋）。

---

## 2. 首次實跑驗證（本輪核心價值）

### 2.1 `test_sandbox_qa.ps1` — A-3 從「可解析」升級為「真的全綠」

第九輪只做到 `Parser::ParseFile = PARSE_OK` 與檔案進版控，**從未實跑**。這輪按 Attestation 的命令原樣執行：

```
powershell -NoProfile -ExecutionPolicy Bypass -File .\test_sandbox_qa.ps1
Total Tests: 35   Passed: 35   Failed: 0      （約 11 秒）
```

七個 Part 全數通過：CLI help/version 人體工學、新手錯誤情境（含 `.bin` pickle 拒絕 E12）、合成 923,814 bytes 多 tensor SafeTensors、`inspect`、**六個量化 preset（q4_k_m / q8_0 / awq / nvfp4 / mxfp4 / fp8）各自的 quantize + verify**、`verify` 三種失敗模式、`wal-info` 有效與 CRC32 損壞。腳本執行後 `git status` 無新增 untracked（`.scratch/` 已正確忽略），無副作用。

> 這是十輪以來第一次讓 Attestation 的「可重現驗證命令」真正跑通，A-3 可判定完全閉環。

### 2.2 全量動態驗證

| 檢查 | 結果 |
|---|---|
| `cargo test --workspace` | EXIT=0 / **76 passed** |
| `cargo clippy --workspace --all-targets -- -D warnings` | 0 warning |
| `cargo fmt --check` / `cargo deny check licenses` / `--locked` | 全綠 |
| MCP 絕對路徑 smoke（`E:/...`） | 到達 `fs::read`，無 Security violation |
| A-10 兩目錄複測 | 結果不變（`dist/` 下 1 OK 2 失敗；`bundle_v0.3.0/` 下 2 OK 1 失敗） |

---

## 3. 新發現（前九輪未盯到的角落）

### 🟠 B-1〔High〕安裝腳本完全不校驗 checksum，且 Windows 版有固定暫存路徑競態

`install.sh` / `install.ps1` 下載 Release 資產後**直接解壓安裝**，零 `sha256sum -c` / `Get-FileHash` 比對：

```sh
# install.sh
curl -fsSL "$URL" -o "$TMPFILE"
tar -xzf "$TMPFILE" -C "$INSTALL_DIR" llmzip
```
```powershell
# install.ps1
Invoke-WebRequest -Uri $Url -OutFile $TempZip -UseBasicParsing
Expand-Archive -Path $TempZip -DestinationPath $env:TEMP\llmzip_extracted -Force
```

而 `AUDIT_ATTESTATION.md:45` 明寫「Publish `SHA256SUMS` with the release tag and **verify install scripts against it**」、Release 上已有 5 份 `SHA256SUMS-<platform>.txt`（第九輪實測 3/3 OK 可用）——**校驗資產齊備，唯一該消費它的兩個腳本卻沒接線**。這是「內容對、流程沒接」的典型，且正好發生在使用者下載的第一入口。

附帶問題：
- `$env:TEMP\llmzip.zip` 與 `$env:TEMP\llmzip_extracted` 為**固定檔名/目錄**，兩人同時安裝或前次異常中斷會互相踩；`Expand-Archive -Force` 不清空目標目錄，舊 `llmzip.exe` 可能殘留被複製。
- fallback `cargo install --git ... llmzip-cli --locked` **現在可用**：`Cargo.lock` 已進版控（第五輪 X-2）、`crates/llmzip-cli/Cargo.toml:12` 有 `[[bin]] name = "llmzip"`。資產命名也與 Release 一致（`llmzip-v0.3.0-x86_64-unknown-linux-gnu.tar.gz`、`llmzip-v0.3.0-windows-x64.zip`），这部分无缺陷。

**修補方向**：下載對應的 `SHA256SUMS-<target>.txt` 後先 `sha256sum -c`／`Get-FileHash` 比對再解壓；暫存改用 `New-TemporaryFile` / `mktemp -d` 唯一目錄。

### 🟠 B-2〔Medium〕多語 README 與 `llms.txt` 未同步 X-7 修正

X-7 只修了 `README.md`。四個本地化版本與 AI agent 入口仍保留 0.1.0/0.2.0 時期的話術：

| 檔案 | 殘留宣稱 |
|---|---|
| `README.zh-TW.md:16/51/57/75` | 「需以 **0.2.0** 重新量化」、「**LFS SHA-256** 全量校驗」、「Git-LFS SHA-256」、「**Rayon SIMD**」 |
| `README.zh-CN.md:16/51/57/75` | 同上（簡體） |
| `README.ja.md:26/48/54/72` | 「Git-LFS SHA-256検証」、「Rayon SIMD」 |
| `README.ko.md:42/48/54/72` | 「Rayon SIMD 양자화기」、「LFS SHA-256 전량 검증」 |
| `llms.txt` | 「only upon passing full **official Git-LFS SHA-256** verification」、「`--line <fast\|standard\|slow\|auto>` **tunes** chunk and batch sizes」（實際 Auto = Fast） |

`llms.txt` 是給 AI agent 讀的引導檔，錯誤的完整性宣稱會直接影響自動化決策。主 README 已改為「Stream SHA-256 Verified」／「Rayon Parallel Quant」／「v0.3.0+」／「Configurable Batch Pipeline」，這五份應同步。

### 🟠 B-6〔Medium〕`issue_responder.yml` 對每個新 issue 自動發送過時且錯誤的資訊

`.github/workflows/issue_responder.yml` 在 `issues: [opened, reopened]` 時以 `actions/github-script@v7` 自動回覆，內容停留在 0.1.0 行銷稿：

```
S3/HTTP → "Remote S3 / HTTP virtual mounting is currently scheduled for v0.2.0.
           v0.1.0 focuses on local NVMe deduplication and zero-copy mmap runtime."
pip/python → "Python PyO3 bindings are planned for v0.1.1. ..."
hardlink → "LLMZIP does semantic chunk deduplication on tensor blocks."
```

實況：0.3.0 已有 `cloud/`（S3/R2/MinIO）與 `import llmzip`；「local NVMe deduplication / zero-copy mmap runtime / semantic chunk deduplication」根本不是本專案功能（源自 `docs/COMMUNITY_ROADMAP.md` 的舊行銷稿，即 A-4）。**這比靜態文件更嚴重 —— 它是主動推播給每位回報者的錯誤資訊**，會損害社群信任並誤導支持流程。建議改為指向 `docs/COMMUNITY_ROADMAP.md`（更新後）或直接回覆中性樣板。

### 🟡 其他（Low / 待驗證）

- **B-3** `Dockerfile` 用 `rust:1.80-slim-bookworm`，專案宣稱 Rust 1.80+；`Cargo.lock` 無 `edition = "2024"` 條目，因此**不能斷言編不過**（本環境未裝 docker，未實建）。另 `apt-get install libssl-dev` 對已改用 `rustls-tls` 的依賴樹是多餘但無害。列為「未驗證」而非缺陷。
- **B-4** `SECURITY.md` 寫「Security fixes apply to `main` and the latest tagged release (`v0.1.0`+)」，但 README 明確要求 0.1.0 `q4_k_m` 產物重新量化 → 把 v0.1.0 列為 supported 與既有公告矛盾。
- **B-5** `install.ps1` 檔案帶 UTF-8 BOM（PowerShell 可正常執行，僅記錄）。

---

## 4. 既有殘留回訪（零變更，全部維持）

| 項 | 狀態 |
|---|---|
| A-2 | 三套二進位（本地 `14958a62…`、Release 12/13 `80a5e4f8…`、Release 12/17 `e04f8ccb…`），Attestation 仍缺資產歸屬說明 |
| A-4 | `docs/COMMUNITY_ROADMAP.md` 仍停留在 v0.1.1 舊稿（且為 B-6 的錯誤來源） |
| A-5 | 20 個資產仍無 `.sig`（`GPG_PRIVATE_KEY` 未配置） |
| A-6 | `validate_source_path` 仍接受 UNC / drive 前綴（僅讀檔，風險可控） |
| A-7 | `package_release.ps1` 仍有 11 處硬編碼 `e:\Dev\AI\LLMZIP` |
| A-8 | `python_wheels.yml` 仍有 2 個 `test_wheel: false` |
| A-10 | 本地 sums 無單一工作目錄可一次全綠（複測如上） |

**已閉環不要再重開**：Z-1/Z-2/Y-1/Y-2/Y-3/X-1/X-4/X-5/X-6/X-7（僅主 README）、Y-4~Y-7、A-1（含 Release 端 sums 3/3 OK）、A-3（本輪 35/35 實跑）、A-9。

---

## 5. 發布建議

**0.3.0 CE 維持「可正式對外發布」判定** —— 本輪無任何程式碼或產物變更，且首次實跑 QA 35/35 與 Rust 76 測試全綠，進一步強化信心。

**0.3.1 優先序**

1. **B-6** 修正自動回覆內容（主動推播錯誤資訊，影響最大）
2. **B-1** 安裝腳本接入 `SHA256SUMS-<platform>.txt` 校驗 + 唯一暫存目錄（供應鏈第一入口）
3. **A-10** sums 改相對路徑，讓一次 `sha256sum -c` 全綠
4. **B-2** 同步 4 份本地化 README 與 `llms.txt` 的 X-7 話術
5. 其餘：A-2 歸屬說明、A-4 路線圖更新、A-5 配置 GPG、A-6/A-7/A-8、提交報告 §8

**交付清單**

- [x] `docs/AUDIT_STATUS_2026-12-18.md`（本報告）— 零變更盤點、35/35 QA 實跑、4 類新發現
- [x] `cargo test --workspace` 76 passed｜clippy / fmt / deny / --locked 全綠
- [x] `test_sandbox_qa.ps1` 35/35 PASSED（首次實跑）
- [x] MCP smoke、A-10 兩目錄複測、Release / CI / 指紋交叉核對
- 已知限制：`Dockerfile` 未實建（環境無 docker），僅靜態檢查

---

## 6. 第十一輪補充審計（12/18 09:49，同日第三次）

> 本節於 09:49 追加，**尚未提交**；基準為本報告 §0–§5 與提交 `2176fb5`。

### 6.1 變更盤點：第十輪的 0.3.1 建議在 23 分鐘內全部落地

`5cd0528`（12/18 09:25，`fix(install,ci,docs,security): remediate 0.3.1 audit items`）— 16 檔 **+374/-123**，已推 `origin/main`，工作區乾淨；`v0.3.0` tag **仍指向 `2176fb5` 未動**。

| 檔案 | 用途 |
|---|---|
| `install.sh` / `install.ps1` | B-1 / B-5 |
| 4 份多語 README + `llms.txt` | B-2 |
| `SECURITY.md` / `issue_responder.yml` | B-4 / B-6 |
| `dist/SHA256SUMS.txt` / `dist/package_release.ps1` | A-10 / A-7 |
| `crates/llmzip-cli/src/security.rs` | A-6（部分） |
| `docs/COMMUNITY_ROADMAP.md` / `docs/reports/AUDIT_ATTESTATION.md` | A-4 / A-2 |
| 2 份審計報告（含本報告 §0–§5、12/17 報告 §8） | 前輪未提交內容一併進版控 |

### 6.2 逐項回訪：10 項宣告，9 真修、1 部分（全部以實測判定）

| 項 | 判定 | 實測證據 |
|---|---|---|
| **B-1** 安裝腳本零校驗 | ✅ **真修且端到端可用** | `install.sh` 下載 `SHA256SUMS-<target>.txt`、`grep "  ${ASSET}\$"` 取 entry、比對 `sha256sum`/`shasum`、`mktemp -d` + `trap` 清理；`install.ps1` 用 GUID 唯一 `$WorkDir` + `finally` 清理、`Get-FileHash` 比對。**實跑模擬**：`ASSET=llmzip-v0.3.0-x86_64-unknown-linux-gnu.tar.gz` → `EXPECTED_HASH=4df3c2c7…`，`ACTUAL_HASH=4df3c2c7…` 完全一致；PowerShell 的 `"  $([regex]::Escape($ZipName))$"` 匹配到 `389ee59b…`。下載 Release tar.gz / zip 確認內容分別為 `llmzip` 與 `llmzip.exe`，與兩腳本的解壓／複製假設一致 |
| **B-2** 多語 README | ⚠️ **主體真修，主 README 標題溢出**（見 C-2） | 4 份多語 README 與 `llms.txt` 的 badge 67→76、Git-LFS、Rayon SIMD、Line-Adaptive、v0.2.0 重新量化全改為正確表述 |
| **B-4** SECURITY.md | ✅ | 改 `v0.3.0`+，並明示 v0.1.0 `q4_k_m` 不受支援需重新量化 |
| **B-5** install.ps1 BOM | ✅ | 位元檢查：無 BOM、CR=0、LF=70；`install.sh`／`SHA256SUMS.txt`／`package_release.ps1` 亦全部無 BOM、純 LF |
| **B-6** issue 自動回覆 | ⚠️ **主體真修，打包話術溢出**（見 C-1） | 移除 semantic chunk deduplication 不實話術；S3 / Python 從「排程 v0.2.0 / v0.1.1」改為「v0.3.0-CE 已支援」，crash 回覆加 `llmzip --version` |
| **A-10** sums 相對路徑 | ✅ **真修** | 第 2/3 行改 `bundle_v0.3.0/llmzip.exe`、`bundle_v0.3.0/llmzip_ffi.dll`；`cd dist && sha256sum -c SHA256SUMS.txt` → **3/3 OK**（第十輪是兩目錄各 1~2 OK） |
| **A-7** 硬編碼路徑 | ✅ | `package_release.ps1` 改 `$PSScriptRoot` + `$repoRoot`，11 處 `e:\Dev\...` 全消除；3 個 PowerShell 檔 `Parser::ParseFile` 全 `PARSE_OK` |
| **A-4** 路線圖 | ⚠️ 重寫但與 HEAD 不同步（見 C-3） | 移除 `v0.1.1` 舊稿，改為 Released / Planned Milestones |
| **A-2** 三套指紋 | ✅ 文字澄清 | Attestation 明示本地 `SHA256SUMS.txt` 僅適用開發者 bundle、Release 須用對應平台 sums、CI 與本地非 bit-for-bit |
| **A-6** UNC 前綴 | ⚠️ **部分**：僅加 `#[cfg(unix)] if raw.starts_with('\\')` | Windows 實測 `\\server\share\x.safetensors` 仍到達 `fs::read`（回報「找不到網路路徑」），Unix 上的 `\` 開頭已擋；Linux/macOS 分支由 CI 6/6 success 的 `x86_64-unknown-linux-gnu` / 兩個 darwin job 驗證可編譯 |

### 6.3 本輪新發現

**🟠 C-1〔Medium〕B-6 同類不實話術仍打進出貨的 `.deb`**
`packaging/linux/make_deb.sh:39` 的 dpkg control：`Description: ... semantic compression and zero-copy mmap runtime` / `High-density chunk deduplication and instant runtime for local LLMs`。本專案既無 semantic compression 也無 zero-copy mmap runtime — 這正是 B-6 在 `issue_responder.yml` 移除的行銷稿，卻會進 Release 資產 `llmzip_0.3.0_amd64.deb` 的 metadata。修法：改為實際能力（zero-temp-file streaming quantization、`UNVF`→`GGUF` commit lock、Micro-WAL resume）。

**🟡 C-2〔Low/Medium〕主 `README.md` 標題未跟著多語版本改**
`README.md:163` 仍為 `## Line-Adaptive Optimization (--line)`，而同檔案 `:172` 已自承 `auto` 是 `fast` 別名、**not bandwidth auto-tuned**；這輪 4 份多語 README 都已改成「可配置批次流水線」。`README.md` 會被 `package_release.ps1` 複製進本地 bundle 與 zip（`md5` 比對 `README.md` == `dist/bundle_v0.3.0/README.md`）→ 出貨文件內部自相矛盾。

**🟡 C-3〔Low〕路線圖把本提交已完成的事列為 planned**
`docs/COMMUNITY_ROADMAP.md` 寫「v0.3.1: install script checksum verification, portable packaging script, multi-language doc sync, optional GPG release signing」為未完成，但前 3 項已在 `5cd0528` 落地，僅 GPG 待辦。

**🟡 C-4〔Medium〕tag 與 Release 資產不含 `5cd0528`**
Release workflow 的 `softprops/action-gh-release` 有 `if: startsWith(github.ref,'refs/tags/')` guard → `5cd0528` 的 push-main run（6/6 success）**不會更新 Release**。目前 `v0.3.0` tag = `2176fb5`、Release 20 資產仍為 2176fb5 產出，因此 A-6 的 `cfg(unix)` 修復與所有新文件不在對外資產內。所幸本提交只動安裝腳本、文件、CI 與 5 行 `cfg(unix)` 檢查，二進位行為不變，`install.sh`/`install.ps1` 下載的 2176fb5 資產與其 `SHA256SUMS-<platform>.txt` 仍自洽可用。

**🟡 C-5〔Low〕被忽略的過時 spec**：`.specify/memory/constitution.md:32`（`.gitignore:47` 排除）仍寫「to match upstream Git LFS SHA-256」，非出貨資產，僅供內部參考。

### 6.4 驗證與既有殘留

- `cargo test --workspace` **76 passed**｜`clippy --all-targets -D warnings` 0 warning｜`fmt --check`／`cargo deny licenses`／`--locked` 全綠
- CI：`5cd0528` push-main 觸發 2 個 run 全 success，Release workflow **6/6 jobs**（含 linux gnu、兩個 darwin）→ 間接驗證 `cfg(unix)` 分支可編譯；本機僅安裝 `x86_64-pc-windows-msvc` target
- `sh -n install.sh` OK；`install.sh` 語法、grep entry、hash 比對全鏈路模擬通過；3 個 `.ps1` 語法 OK
- `dist` 三方指紋自洽：zip `95f3a006…`、exe `14958a62…`、dll `be7d408f…`，`sha256sum -c` 3/3 OK
- 既有未修：**A-5**（無 `.sig`）、**A-8**（兩平台 wheel 未功能驗證）、**B-3**（`Dockerfile` rust:1.80 未實建）、**A-6 Windows 分支**

### 6.5 結論

**0.3.0 CE 維持「可正式對外發布」**，且這輪是繼 `c21bf2a` 之後品質提升最明顯的一輪：第十輪 4 類新缺陷在 23 分鐘內全部實質修掉，B-1 更做到端到端 checksum 校驗，`cargo test`／CI／QA 資產全綠。**沒有新的 Critical/High 阻斷項**；C-1 / C-2 / C-3 / C-4 屬文件與出貨一致性，建議 0.3.1 處理，優先序 **C-4（若要讓修復進對外資產需重打 tag）→ C-1 → C-2 → C-3**。

> 方法註記：本輪沿用「不採信任何已修復登載、以 git diff + 實跑為唯一依據」原則。另新增一條：修靜態話術時要連 **打包腳本產出的 metadata**（deb control、NSIS、pkg）一起查，否則會出現 `issue_responder` 修了、`.deb` 還在推播舊稿的溢出。
