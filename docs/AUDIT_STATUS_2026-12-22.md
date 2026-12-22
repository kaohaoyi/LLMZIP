# LLMZIP 0.3.0 CE — 審計（2026-12-22，第十三輪）

> 基準：`docs/AUDIT_STATUS_2026-12-21.md`（第十二輪）。本輪以 git 狀態、當前源碼、GitHub Release/CI 實際資產與**實跑結果**為唯一依據，不採信任何「已修復」登載。
> 範圍：12/21 09:44 → 12/22 09:05。

## 0. 一句話結論

**D-2/D-3 大部分已真修、原始碼零回歸（76 passed、clippy/fmt/deny/--locked 全綠），但 tag 重打時用了 `[skip ci]`，導致 12/22 兩個提交完全沒有任何 CI run、20 個對外 Release 資產仍是 12/20 舊建置**；tag 訊息卻宣稱「includes A-6/B-3/A-8/D-2/D-3」。這是本輪唯一需要決策的發布完整性問題（🟠 Medium，非程式碼缺陷），其餘為 Low 與既有待辦。

## 1. 變更盤點

工作區乾淨、`origin/main` = HEAD = `ef83741`，**tag `v0.3.0` 已重指向 HEAD**（annotated tag object `8bc8fd0`，deref `ef83741`），`git diff --stat v0.3.0..HEAD` 為空。

| 提交 | 時間 | 內容 |
|---|---|---|
| `73118d0` | 12/22 08:47 | `chore(release): pin rust 1.98, align stream SHA-256 docs & roadmap (D-2/D-3) [skip ci]` — 5 檔（Dockerfile、streamer.rs 註解、COMMUNITY_ROADMAP、agents/domain.md、12-21 報告） |
| `ef83741`（HEAD／tag） | 12/22 08:55 | `chore(dist): update local SHA256SUMS after A-6 rebuild [skip ci]` — 只改 `dist/SHA256SUMS.txt` 3 行 |

tag message：`Release v0.3.0-CE (includes A-6/B-3/A-8/D-2/D-3) [skip ci]`（tagger 12/22 08:55:19 +0800）。

**Release 物件**：`created_at` = `2026-12-22T00:55:19Z`、`updated_at` = `00:55:23Z`、`published_at` 仍 `2026-12-20T07:13:14Z`、`target_commitish` = `main`；**20 個資產的 createdAt 全為 12/20 07:13~07:16Z**，沒有一個被重建。`digest` 與上輪一致（windows-x64.zip `980f7db7…`）。

**CI**：`gh run list` 最新一筆仍是 12/21 01:33 UTC（`14271a5`），**12/22 沒有任何 run**。`73118d0`、`ef83741` 的 commit message 與 tag message 皆含 `[skip ci]` → push 事件被 GitHub Actions 整批跳過，連 `test` job 都沒跑。

## 2. 逐項回訪（上輪 D-1~D-4）

| 項 | 判定 | 實測證據 |
|---|---|---|
| **D-1**（tag 落後 HEAD） | ✅ 已解一半 | tag deref = HEAD = `ef83741`，遠端 `refs/tags/v0.3.0^{}` 同值；tag tree 現在含 `security.rs` 的 UNC 檢查、`Dockerfile` 釘版、新 sums。**但見 E-1：資產沒跟上** |
| **D-2**（Docker 浮動 toolchain） | ✅ 真修（未實建） | `Dockerfile:1` → `FROM rust:1.98-slim-bookworm`；Docker Hub API 證實該 tag 存在（amd64 digest `dacc9e51…`，last_pushed 2026-09-19）；本機 `rustc 1.98.1` 與之匹配。**但 12/22 無 CI run、本機 Docker daemon 未啟動，釘版後未經任何實建**（見觀察 §4） |
| **D-3**（CONTEXT/agent 指引過時） | 🟡 部分修 | `streamer.rs:394` 改 `full cryptographic Stream SHA-256`（原 `LFS SHA-256`）；本機 `CONTEXT.md:10` 同步改 `full Stream SHA-256 verification`；`docs/agents/domain.md` 加 `optional local workspace file; gitignored in public clones—fall back to README.md and docs/adr/ if absent`；`docs/COMMUNITY_ROADMAP.md` 補齊硬化清單並把 wheel runtime tests 從 v0.3.1 移除。**但版控內 `docs/adr/0001:15` 仍宣稱 `verifies the official LFS SHA-256`，且 `pure streaming SIMD quantization` 與實作不符 → E-3** |
| **D-4**（Release 無簽章） | ➖ 已知待辦 | 20 個資產無 `.sig`/`.asc`；`dist/llmzip-release-key.asc` 在 tag tree；roadmap 保留 `[ ] v0.3.1: Optional GPG release signing`。與上輪相同，非回歸 |
| **A-6 / A-8 / B-3 / C-1~C-4** | ✅ 保持 | 源碼未動；`security.rs:143` 的 `raw.starts_with("\\\\")` 仍在；`cargo test -p llmzip-cli --test test_mcp source_absolute_paths_are_accepted` 實跑 **1 passed**；`release.yml` 的 Docker smoke、`python_wheels.yml` 的 5 平台 fail-on-skip 步驟皆未更動 |

**話術掃描**：剩餘 `LFS SHA-256` / `CPU SIMD` 命中皆在舊版 bundle（0.1.0/0.2.0 已出貨資產）、歷史審計報告、被 gitignore 的 `marketing/`，或屬合理語境（`README.md:29` 描述競品缺陷、多語 README 描述推論框架 kernels）。`dist/RELEASE_NOTES_v0.3.0.md`、`docs/reports/AUDIT_ATTESTATION.md` 未見過時指紋或測試數宣稱；Attestation:45 已明示 `dist/SHA256SUMS.txt` 只適用本地 bundle、Release 端須用 `SHA256SUMS-<platform>.txt`，**故 tag tree 內本地 sums 更新不構成校驗衝突**。

## 3. 本輪新發現

### 🟠 E-1〔Medium〕tag 宣稱含 A-6，對外二進位卻沒有（D-1 的反向變體）

- Release zip `llmzip-v0.3.0-windows-x64.zip` 內 `llmzip.exe` = **10,544,128 bytes / `d0611d79…`**，由 12/20 的 tag push run（`50595096309`，commit `20b84a9`）產出。
- 本地 A-6 rebuild 的 `dist/bundle_v0.3.0/llmzip.exe` = **10,583,040 bytes / `e33a8a02…`**，且與 `target/release/llmzip.exe` 同 hash（確認為本次源碼建置），`--version` 正常回 `v0.3.0`。
- A-6（Windows UNC 前綴攔截）在 `14271a5`（12/21）才進 `security.rs`；Release 資產早於它一天，故**從 Release 下載的 exe 仍不擋 `\\server\share\...`**。
- 更關鍵的是 tag message 主動寫「Release v0.3.0-CE (includes A-6/B-3/A-8/D-2/D-3)」，把「tag tree 含修復」與「Release 資產含修復」混為一談。`softprops/action-gh-release@v2` 的 `if: startsWith(github.ref, 'refs/tags/')` 只在 tag push 上傳，而 `[skip ci]` 讓這次 tag push 連 workflow 都沒觸發；`workflow_dispatch` 的 `github.ref` 是 `refs/heads/main`，**也無法用來更新 Release 資產**。

→ 這是發布可追溯性／宣稱一致性的實質缺口，不是程式碼缺陷；對使用者的實際風險沿用上輪判斷（UNC 僅讀檔、風險可控）。但既然要正式對外，必須二選一處理（§5）。

### 🟡 E-2〔Medium〕tag commit 零 CI 覆蓋

`ef83741` 沒有任何 run：`test`（fmt / clippy / cargo test / Docker smoke）、`build` 6 平台打包、Wheels 6 平台測試全部缺席。本輪雖已在本機補齊等價驗證（見 §4），但**CI 對這個被標為 Release 的 commit 是零紀錄**，日後無法用 CI log 佐證該版品質。另 `[skip ci]` 也讓 `rust:1.98` 釘版後的 Docker smoke 沒有跑過一次。

### 🟡 E-3〔Low〕D-3 未延伸到 ADR，`domain.md` 的 fallback 反而指向過時內容

`docs/agents/domain.md` 新增的 fallback 是「`README.md` 和 `docs/adr/`」，但：

- `docs/adr/0001:15`：「a streaming SHA-256 state machine **verifies the official LFS SHA-256**」— 與 X-7 已澄清的「本地順序串流自算自驗、非比對上游 Git-LFS」矛盾；`:10` 的「sacrifices whole-shard LFS SHA-256 verification」是描述傳統工具，語境合理可留。
- `docs/adr/0001:17`：「**pure streaming SIMD quantization** for GGUF (`Q4_K_M`, `Q8_0`)」— `crates/llmzip-core/src/quant/gguf_simd.rs` 只有 `use rayon::prelude::*`，無 `std::arch` / intrinsic / `target_feature`，實為 Rayon 平行純量；正是 X-7 當年在 README 修掉的「Rayon SIMD」同類過度宣稱。
- `domain.md` 後段「Use the glossary's vocabulary ... as defined in `CONTEXT.md`」與「File structure」仍把 `CONTEXT.md` 當成必要檔案，未同步加上「若不存在」的對應規則。

### 🟡 E-4〔Low〕roadmap 硬化項仍標 `(on main)`

`docs/COMMUNITY_ROADMAP.md` 的 `[x] v0.3.0-CE post-release hardening (on main)` 未改，但 tag 已重指向 HEAD、硬化全在 tag tree 內；措辭與現況不符（與 C-3 當初要求的「標明歸屬」同類問題）。

### 🟡 E-5〔Low，既有〕GPG 簽章仍缺

即上輪 D-4，20 資產無 `.sig`；`release.yml:196` 的 `if (-not $env:GPG_PRIVATE_KEY) { ... skipping signing. }` 會靜略過，roadmap 列 v0.3.1。非回歸。

### 觀察（不列缺陷）

- CI 用 `dtolnay/rust-toolchain@stable`，Dockerfile 釘 `rust:1.98`；本機 `1.98.1`。一旦 stable 升到 1.99，CI test job 與 Docker build 會用不同 toolchain，可能出現「一邊過一邊掛」。若要徹底收口 D-2，可加 `rust-toolchain.toml` 並讓 `dtolnay/rust-toolchain@stable` 讀它。
- 本機 Docker daemon 未啟動（`failed to connect ... dockerDesktopLinuxEngine`），故 `docker build -t llmzip:audit1222 .` 無法實建；釘版驗證僅到「Docker Hub tag 存在 + 本機 rustc 版本匹配 + 12/21 CI 曾用 `rust:1-slim-bookworm` 實建成功」為止。
- `dist/SHA256SUMS.txt` 285 bytes、無 BOM、無 CRLF（A-1 保持），3/3 OK；Release 端 `SHA256SUMS-windows-x64.txt` 3/3 OK；`install.sh` / `install.ps1` 仍以 Release 端 `SHA256SUMS-${TARGET}.txt` 為校驗來源，未被本地 sums 影響。

## 4. 驗證結果

| 檢查 | 結果 |
|---|---|
| `git status` / `origin` 同步 | 乾淨；`refs/tags/v0.3.0^{}` = `ef83741` = HEAD |
| `git diff --stat v0.3.0..HEAD` | 空（tag 與 HEAD 樹一致） |
| `cargo test --workspace --locked` | **EXIT=0 / 76 passed, 0 failed**（與上輪相同，無回歸） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 warning |
| `cargo fmt --check` / `cargo deny check licenses` | 全通過 |
| A-6 回歸斷言 | `cargo test -p llmzip-cli --test test_mcp source_absolute_paths_are_accepted` → 1 passed |
| 本地 dist 三方指紋 | zip `8102584b…`、exe `e33a8a02…`、dll `fccf53a3…`；`cd dist && sha256sum -c SHA256SUMS.txt` **3/3 OK**；zip 內 exe 與 bundle 同 hash |
| Release 端 windows-x64 | 下載 4 個資產 + sums → `sha256sum -c` **3/3 OK**；zip 內 exe `d0611d79…`（≠ 本地） |
| CI | 12/22 **0 run**；最近成功 run 仍為 `14271a5`（12/21，Release 6/6 + Wheels 6/6） |
| A-6 源碼 | `security.rs:143` `raw.starts_with("\\\\")` 仍在，且已被 `14271a5` 提交進 tag tree |
| Docker | Hub tag `rust:1.98-slim-bookworm` 存在；本機 daemon 未啟，釘版未實建 |

## 5. 修正方案與發布建議

**0.3.0 CE 原始碼品質維持「可正式對外發布」**，本輪沒有任何新的 Critical/High 程式碼缺陷；唯一必須處理的是 **E-1/E-2 的發布資產歸屬**。

方案 A（推薦，讓資產真的含 A-6）：
1. 用**不含 `[skip ci]`** 的 tag message 重打 `v0.3.0` 到 `ef83741` 並 push tag（或在同一 commit 上新建一個會觸發 `on: push: tags: ['v*']` 的 ref）；`workflow_dispatch` 不行，因為 `softprops` 的 `refs/tags/` guard 不會上傳。
2. 等 `release.yml` 的 `test` job（含 Docker smoke 與 `rust:1.98`）與 6 平台 `build` 全綠，確認 20 個資產 `createdAt` 刷新為新時間。
3. 重新下載各平台 `SHA256SUMS-<platform>.txt` 交叉 `sha256sum -c`；確認 windows-x64 zip 內 exe 不再是 `d0611d79…`，並用 MCP UNC 輸入做一次行為驗證。
4. 順手把 `dist/SHA256SUMS.txt` 與 Attestation 的「本地 bundle vs Release 資產非 bit-for-bit」說明保持在 Release Notes 可見處。

方案 B（不重打，接受 UNC 風險）：
在 Release Notes 明確加一行「本版二進位基於 `20b84a9`；`14271a5` 之後的 main/tag 強化（含 Windows UNC 路徑攔截）未進入本版資產」，並更正 tag message 的「includes A-6...」用語，避免宣稱與實物不符。

其餘收口（0.3.1 或下一次 commit，皆不影響 0.3.0 發布判定）：
- E-3：`docs/adr/0001:15` 改為「verifies the locally computed stream SHA-256 over the sequential shard stream」、`:17` 改為「parallel CPU quantization (Rayon)」；`docs/agents/domain.md` 後段補 `CONTEXT.md` 不存在時的對應規則。
- E-4：roadmap 的 `(on main)` 改為 `(in v0.3.0-CE tag)` 或「tag + main 同源」。
- E-5：設定 `GPG_PRIVATE_KEY` secret 後重跑 release 以產生 `.sig`；建議把「skipping signing」改成 CI 可見的標註。
- 觀察項：加 `rust-toolchain.toml` 統一 CI / Docker / 本機 toolchain，並在 CI 啟動本機 Docker daemon 後實建一次釘版 Dockerfile。

## 交付清單

- [x] `docs/AUDIT_STATUS_2026-12-22.md`（本報告）
- [x] `.workbuddy/memory/2026-12-22.md`（專案約定補充）
- [x] 4 項上輪遺留逐項回訪 + 5 項新發現 + 全量動態驗證 + CI/Release 資產交叉核對
- 已知限制：本機僅 `x86_64-pc-windows-msvc` target；Docker daemon 未啟動，釘版鏡像未實建；Release 資產二進位未做反組譯比對，A-6 歸屬依 commit 時序、CI guard 與 hash 差異推斷
