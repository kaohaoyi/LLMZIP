# LLMZIP 0.3.0 CE — 審計（2026-12-21，第十二輪）

> 基準：`docs/AUDIT_STATUS_2026-12-18.md`（含 §6 第十一輪）。本輪以 git 狀態、當前源碼與**實際執行/log**為唯一依據，不採信任何「已修復」登載。
> 範圍：12/18 09:49 → 12/21 09:44。

## 0. 一句話結論

**上輪 C-1~C-5 與四項既有殘留（A-6/A-8/B-3/C-4）全數閉環，沒有新的 Critical/High 阻斷項，0.3.0 CE 維持可正式發布**；唯一需決策的是 HEAD 又比 tag 新，且差異含影響二進位的 `security.rs`，對外 Release 資產不含該修復。

## 1. 變更盤點

兩個新提交，工作區乾淨，`origin/main` 同步：

| 提交 | 時間 | 內容 |
|---|---|---|
| `20b84a9`**（tag: v0.3.0）** | 12/20 15:11 | `fix(packaging,docs): ... (C-1/C-2/C-3/C-4)` — 5 檔 +73/-7；**tag 重新指向它** |
| `14271a5`（HEAD） | 12/21 09:33 | `chore(audit): close remaining ... (A-6/B-3/A-8)` — 5 檔 +20/-8 |

`20b84a9` 也把我第十一輪續寫的 `docs/AUDIT_STATUS_2026-12-18.md` §6（+65 行）一併提交進 tag tree。

**CI**：近 16 個 run 全數 success。`20b84a9` 的 tag push run（`50595096309`）於 12/20 07:13 UTC（15:13 +8）重建 Release；`14271a5` 的 push-main 兩個 run（Release `50708291880`、Wheels）6/6 + 6/6 jobs 全綠。

**Release**：`v0.3.0` created_at `2026-12-20T07:12:00Z`、published `07:13:14Z`、20 資產、無 `.sig`。

## 2. 逐項回訪：上輪 5 項 + 既有 4 項，全部真修

| 項 | 判定 | 實測證據 |
|---|---|---|
| **C-1** deb control 不實話術 | ✅ | `packaging/linux/make_deb.sh:39` 改為 `Zero-temp-file streaming LLM weight quantizer (SafeTensors to GGUF/AWQ)` / `UNVF->GGUF commit lock and Micro-WAL crash recovery`，移除 semantic compression 與 zero-copy mmap runtime |
| **C-2** 主 README 標題 | ✅ | `README.md:163` → `Configurable Batch Pipeline (--line)`；「CPU SIMD execution」→「parallel CPU execution」；`auto` 的 `Dynamic detection` → `Default alias`。`md5` 比對 `README.md` == `dist/bundle_v0.3.0/README.md`（`9dbb6101…`），出貨包同步 |
| **C-3** 路線圖 | ✅ | 已完成項標 `[x] v0.3.0-CE post-release hardening (on main)`，v0.3.1 改為 GPG 簽章 + wheel runtime tests |
| **C-4** tag/Release 不同版 | ✅ | tag deref = `20b84a9`；tag tree 含 `docs/`（12 份報告＋ADR）、4 個 `dist/` 資產、`.github/workflows/`、`Dockerfile`、`security.rs`、`test_mcp.rs`；Release 由該 tag push run 重建 |
| **C-5** 被忽略的 spec | ➖ 非缺陷 | `.specify/memory/constitution.md` 仍被 `.gitignore:47` 排除，非出貨資產，維持既有設計 |
| **A-6** Windows UNC 前綴 | ✅ **真修且補斷言** | `security.rs:143` 加無條件 `raw.starts_with("\\\\")`；`test_mcp.rs` 的 `source_absolute_paths_are_accepted` 補 `assert_eq!(validate_source_path(Path::new(r"\\server\share\model.safetensors")), Err(PathTraversalDetected))`。**實跑** `cargo test -p llmzip-cli --test test_mcp source_absolute_paths_are_accepted` → 1 passed |
| **A-8** 兩平台 wheel 未測 | ✅ **不是假綠** | `python_wheels.yml` 三個 `test_wheel: false` 全改 true，aarch64 Linux 改 `ubuntu-24.04-arm`、x86_64 macOS 改 `macos-15-intel` 原生 runner；CI log 顯示 5 個 job 的 `Test built wheel (fail on skip)` 實際執行 `python -m pip install --force-reinstall dist/*.whl` + `python -m unittest discover -v`，且 step 帶 `LLMZIP_REQUIRE_PY_MODULE: "1"`（skip 會變 failure） |
| **B-3** Dockerfile 未實建 | ✅ **CI 實建** | `release.yml` test job 加 `Docker build and smoke test`（`docker build -t llmzip:ci .` + `docker run --rm llmzip:ci --version`）；CI log 可見該 step 執行且 job success。Dockerfile 改 `rust:1-slim-bookworm`、移除 `libssl-dev`、`cargo build --release --locked` |
| **A-2** 三套指紋 | ➖ 已澄清 | Attestation 已明示本地/Release/CI 三者非 bit-for-bit；本輪亦再次確認 Release exe `d0611d79…` ≠ 本地 `14958a62…`，屬預期 |

**未動但保持修好的**：B-1 安裝腳本端到端 checksum 校驗、B-2 多語 README、B-4/B-5/B-6、A-1/A-3/A-4/A-7/A-10、全部 P0（C-1~C-4 早期版、Y-1、Z-1/Z-2 等）。

## 3. 本輪新發現（全為 Low/Medium，無阻斷項）

### 🟠 D-1〔Medium〕C-4 再現：HEAD 比 tag 新，且差異影響二進位

`git diff --stat v0.3.0..HEAD` = 5 檔 +20/-8，其中 **`crates/llmzip-cli/src/security.rs`（A-6 UNC 檢查）會改變 CLI 二進位行為**。Release 資產由 `20b84a9` 的 tag push run 於 12/20 產出（zip 內 exe `d0611d79…`），而 `14271a5` 是 push main —— `softprops/action-gh-release` 有 `if: startsWith(github.ref,'refs/tags/')` guard，**push-main 的 CI 成功不會更新 Release**。

→ 目前從 Release 下載的 exe，其 MCP `validate_source_path` 仍不擋 Windows UNC 前綴（上輪 A-6 所述「僅讀檔、風險可控」的狀態）。若要讓 A-6 修復進對外資產，需**重打 tag 觸發 release run**，或在 Release Notes 明確標註 `14271a5` 為 main-only 強化。

### 🟡 D-2〔Low〕Docker 基礎鏡像改為浮動版本，可重現性下降

為讓 B-3 通過，`rust:1.80-slim-bookworm` 改成 `rust:1-slim-bookworm`。CI 每次會拉最新的 Rust 1.x，`--locked` 只鎖 `Cargo.lock` 的 crate 依賴、不鎖 toolchain；未來 Rust 升版可能讓 Docker build 單獨壞掉，而本機 `cargo test` 與其他 matrix job 不受影響。建議釘到具體 minor（如 `rust:1.9x-slim-bookworm`）並在 CI log 記錄版本。

### 🟡 D-3〔Low〕Agent 指引指向不在版控的檔案，且該檔內容過時

`AGENTS.md` 與版控內的 `docs/agents/domain.md` 都要求「read `CONTEXT.md` at the repo root」，但 `.gitignore:40-42` 明確排除 `CONTEXT.md`、`AGENTS.md`、`.workbuddy/`，註解為「Internal Agent Rules & Scratch QA (EXCLUDED FROM REPO)」。這是刻意的本地 IDE 設計（本輪 IDE 仍注入了 AGENTS.md），但第三方 clone 後 `docs/agents/domain.md` 的指引會指向不存在的檔案。另外 `CONTEXT.md:10` 仍寫「every upstream shard's sequential stream passes full **LFS SHA-256** verification」，與 X-7 已澄清的「本地自算自驗、非比對上游 Git-LFS」矛盾，`streamer.rs:394` 註解也沿用舊術語。

### 🟡 D-4〔Low〕公鑰已進 tag，但 Release 仍無任何簽章

`dist/llmzip-release-key.asc` 在 tag tree，Release 20 個資產卻無 `.sig` / `.asc`。Attestation 與路線圖都已把 GPG 簽章列為 v0.3.1（`GPG_PRIVATE_KEY` secret），屬已知待辦，不是回歸。

### 觀察（不列缺陷）

全域話術掃描後，剩餘命中皆屬合理語境：多語 README 的「CUDA / CPU SIMD kernels」是描述推論框架（Ollama/vLLM/llama.cpp）而非本專案量化器；`README.md:29` 的「shard-level Git-LFS SHA-256」是描述傳統工具的缺陷；`marketing/`、`specs/[0-9]*/`、`.scratch/` 皆被 gitignore 排除，非出貨資產。`dist/RELEASE_NOTES_v0.3.0.md` 與 `AUDIT_ATTESTATION.md` 未見過時指紋或測試數宣稱。

## 4. 驗證結果

| 檢查 | 結果 |
|---|---|
| `cargo test --workspace` | **EXIT=0 / 76 passed**，0 FAILED |
| `cargo clippy --workspace --all-targets -- -D warnings` | 0 warning |
| `cargo fmt --check` / `cargo deny check licenses` / `--locked` | 全通過 |
| A-6 回歸斷言 | `cargo test -p llmzip-cli --test test_mcp ...` 1 passed |
| 本地 dist 三方指紋 | zip `ed58cb43…`、exe `14958a62…`、dll `be7d408f…`；`cd dist && sha256sum -c SHA256SUMS.txt` **3/3 OK** |
| Release 端 | 下載 3 個 windows-x64 資產 + sums → `sha256sum -c` **3/3 OK**；zip 內 exe `d0611d79…` |
| CI | `14271a5`：Release 6/6 + Wheels 6/6 jobs success；Docker smoke 與 5 平台 wheel test 皆有執行 log |
| 話術 / 文件一致性 | Release Notes、Attestation、主 README、4 份多語 README、llms.txt、deb control 全數一致 |

## 5. 發布建議

**0.3.0 CE 維持「可正式對外發布」**。這輪把第十一輪剩餘的 5 項與更早的 4 項殘留一次清空，且 A-6/A-8/B-3 都附帶可執行的回歸斷言或 CI 步驟（不是改文件了事），品質為十二輪以來最佳。

唯一決策點是 **D-1**：

1. 若希望對外資產含 A-6 修復 → 把 `v0.3.0` tag 移到 `14271a5` 並讓 release workflow 成功跑完一次（會重建 20 個資產），再重跑一次 `sha256sum -c` 交叉驗證；
2. 若判定 UNC 風險可接受 → 在 Release Notes 加一行「`14271a5` 後的 main 強化尚未進本版二進位」，避免再度出現 tag 與資產歸屬不明。

其餘 D-2 / D-3 / D-4 列 0.3.1，與路線圖既有的「Optional GPG release signing + cross-platform wheel runtime tests」合併處理即可（後者本輪已提前完成，可更新路線圖）。

## 交付清單

- [x] `docs/AUDIT_STATUS_2026-12-21.md`（本報告）
- [x] `.workbuddy/memory/2026-12-21.md`（專案約定補充）
- [x] 12 項逐項回訪 + 4 項新發現 + 全量動態驗證
- 已知限制：本機僅 `x86_64-pc-windows-msvc` target，跨平台分支由 CI 6/6 jobs 間接驗證；Release 資產二進位未做反組譯比對，D-1 依 commit 歸屬與 CI guard 推斷
