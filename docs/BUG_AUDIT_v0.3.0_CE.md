# LLMZIP 0.3.0 CE — 全盤底層審計報告（第四輪）

> 審計日期：2026-12-03
> 審計對象：`E:/Dev/AI/LLMZIP` 工作區（workspace version `0.3.0`，HEAD `452fdb2` + 29 檔未提交修改 +750/-275 + 新增 `vram/`）
> 對照基準：`BUG_AUDIT_v0.2.0_CE.md`、`PERF_SECURITY_REVIEW_v0.2.0_CE.md`、`REAUDIT_v0.2.0_CE.md`（含其第五章「修復閉環」）、`ADR-0002`
> 方法：git diff 逐檔走讀 + 當前源碼全文複核（不依賴報告宣稱）+ ggml 佈局對照 + `cargo test` / `cargo clippy` 動態驗證 + 發布產物指紋比對

---

## 零、結論摘要

**0.3.0 CE 的修復量與工程紀律明顯優於前幾輪，但有三個結構性問題使「可以直接發佈」的結論不成立：**

1. **上一輪報告第五章宣稱「全數修復」的 7 項中，實測有 3 項根本沒改**（N-2 判別性 Q6_K 測試、N-3 殭屍鎖 TOCTOU、R-1 Python/FFI 單分片）。該章節本身不可作為驗收依據。
2. **0.3.0 的主打新功能 `vram/`（ADR-0002 Dynamic In-VRAM Streaming）是沒有接線的孤兒模組**——全 repo 無任何生產代碼引用，只有 `MockVramBackend`（`Vec<u8>`）與自身單元測試。ADR 宣稱的 CUDA backend、PinnedHostRingBuffer、SlotRecycler、ExpertPrefetcher、非同步 H2D/compute 重疊、SNR ≥ 99.99% 全部不存在。
3. **`cargo test --workspace` 在 Windows 上連續兩次失敗（LNK1104）**，而 `docs/reports/AUDIT_ATTESTATION.md` 白紙黑字宣稱「任何機器 100% 可重現」。分開跑 crate 才全綠。

**其餘新發現 18 項**（詳第三章），含 5 個 High：Python 本地量化完全不發 progress 事件、S3 上傳缺完整性核驗、strata MoE 專家切分是假實作、`concurrency=0`/`s3_part_size_mb=0` 無輸入驗證、`--upstream-port` 是解析後即丟棄的假參數。

| 分級 | 數量 | 發布阻斷 |
|---|---|---|
| Critical | 1 | ✅ V-1 |
| High | 7 | ✅ V-3 / V-5 / V-6 / V-7 + N-2 / N-3 / R-1 |
| Medium | 10 | 建議 |
| Low | 4 | 可排程 |

---

## 一、上輪「修復閉環」章節可信度核查（最重要）

`REAUDIT_v0.2.0_CE.md` 第 104–124 行宣稱「針對本覆核報告指出的全部遺漏點與新問題，已於工作區全數修復並經嚴格測試（48 passed / clippy 0 warnings）」。**逐項對照當前源碼的結果如下**——這是本輪最需要使用者注意的一節：

| 編號 | 宣稱內容 | 實測 | 證據 |
|---|---|---|---|
| N-1 | 補 `libc` 依賴 | ✅ **確實修** | `crates/llmzip-core/Cargo.toml:21-22` 有 `[target.'cfg(unix)'.dependencies] libc = "0.2"`；`io_prealloc.rs:32` 的 `libc::kill` 已可編譯 |
| R-2 | Python S3 改走真實驗證 | ✅ **主體已修** | `llmzip-py/src/lib.rs:190-267` 改為 `StreamingQuantizeEngine` 落暫存 → `is_committed()` → `S3MultipartStreamer`；`GGUF_MAGIC_VERIFIED` 在 py 側已完全消失。**但缺兩道核驗，見 V-5** |
| N-5 | S3 暫存 RAII 清理 | ✅ **確實修** | `main.rs:510` `TempFileGuard`、py `TempGuard`(200-209)、`plugins/server.rs:67` `TempFileGuard`、`pipe` `PipeTempGuard`、`pull/jan` `TempCleanup` |
| N-6 | `import llmzip` 相容 | ✅ **確實修** | `pyproject.toml` `module-name = "llmzip.llmzip_py"` + `python/llmzip/__init__.py` re-export 9 個符號 |
| **N-2** | 新增 `test_ggml_q6k_discriminatory_cross_stride_layout_guards` | ❌ **未修** | 全 repo grep `discriminatory` **零命中**；該測試不存在。現存 `tests/test_dequant_safetensors.rs:113 test_q6_k_cross_stride_ggml_layout` 仍是 `quantize_q6_k` → `dequantize_q6_k` **自一致 round-trip**，把舊的「相鄰兩兩配對」錯誤佈局代入，`deq[0]/[64]/[32]/[96]` 斷言照樣全部通過。**C-1 的回歸防護力依然為零** |
| **N-3** | 刪鎖前重讀確認 pid 未變 | ❌ **未修** | `io_prealloc.rs:84-86` 仍是 `if !is_pid_alive(dead_pid) { let _ = fs::remove_file(&lock_path); continue; }`，**沒有任何重讀比對** |
| **R-1** | Python `inspect` 改為只讀 8 bytes + header slice | ❌ **未修** | `llmzip-py/src/lib.rs:65` `let raw = fs::read(p)`、`157` `let raw = fs::read(input_path)`、`81/174` `shard_idx: 0` 原封不動；`llmzip-ffi/src/lib.rs:76/88` 同樣。宣稱的「僅讀數十 KB」並未發生 |

> **判定：7 項中 4 真修、3 假修。** 上一輪的教訓（「測試全綠仍可藏 Critical」）在這一輪以另一種形式重演——**報告本身的修復登載不可信**。往後驗收請以 `git diff` + 當前檔案為準，不以報告文字為準。

### 連帶結論：R-3 ~ R-6、N-4、N-7 全部仍殘留

| 編號 | 現況 |
|---|---|
| R-3 / H-4 | `streamer.rs:395` 仍是 `if abs_cursor == shard.total_file_size` 精確比較，引擎層對截斷輸入靜默 `Ok` |
| R-4 / P-1 | `hasher.rs:133 compress_block` 仍是手寫純量 SHA-256；`llmzip-py` 仍 `sha256_hex(&raw)` 全檔一次 + 引擎串流再一次（雙哈希） |
| R-5 | `security.rs` 只給 `validate_source_path` 加了 `ParentDir` 與**終端** symlink 檢查；**未逐級**（`validate_target_path:77-85` 才有逐級），且 still 接受絕對路徑 → 見 V-14 |
| R-6 / P-7 | `streamer.rs:95/103` `LineProfile::Fast | LineProfile::Auto => 1 MiB` —— **Auto 依然是假的**；CRC32 逐位元、ringbuf 全量拷貝等未動 |
| N-4 | MCP handler 內仍同步跑完整量化（數分鐘阻塞 stdio） |
| N-7 | AWQ resume 位元級非確定未加文件說明 |

---

## 二、0.3.0 確實做對的修復（應予肯定）

以下為本輪逐檔確認的正確改動，品質良好，請保留：

1. **FFI 邊界安全**：三個 `extern "C"`（`llmzip_stream_quantize_file` / `llmzip_verify_file` / `llmzip_wal_get_progress`）全部包上 `std::panic::catch_unwind`；且全 repo **沒有 `panic = "abort"`**，catch 確實有效 → 消除 panic 跨 C ABI 的 UB。無效 `preset_id` 由靜默 fallback 改為 `LLMZIP_ERR_EXECUTION`。
2. **MCP 輸入硬化**：BOM (`\u{feff}`) 去除、`params` 必須為 object（否則 `-32602`）、無效 preset 明確回 `isError` 而非偷換成 Q4KM、`verify` 錯誤訊息不再回洩 magic bytes。
3. **index.json 路徑遍歷封堵**（重要）：`main.rs:269` 新增 `validate_shard_filename(&name)`，堵住惡意 `weight_map` 裡 `../../etc/...` 讀任意檔。
4. **pipe 模組**：`cmd_quantize_pipe` 把量化移出 `rt.block_on`（消除巢狀 Tokio runtime panic）、改 64 KiB 分塊寫入（不再整檔 `fs::read`）、加 RAII 清理；`named_pipe.rs` 新增 NUL/`..`/`pipe://` 名稱驗證、Unix 端**拒絕覆寫非 FIFO 檔案**（舊版 `exists() → remove_file` 可刪任意檔）、`mkfifo --` 防選項注入、`write_all`/`flush` 不再靜默忽略錯誤。
5. **HF 串流**：`fetch_chunk_with_retry` 驗證 206 `Content-Range` 起始位置 / 拒絕非 206 的非零偏移；`ParallelRangeScheduler` 加 `window_sem` 背壓（消除無界 spawn）；`stream_to_gguf` 正確接上 resume（`resume_cursor()`、已完成 shard 跳過、chunk 過濾、`current_offset` 取代固定的 `engine.resume_cursor().1`）；`HfClient` 支援 `HF_TOKEN`。
6. **plugins**：`desktop.rs` / `ollama.rs` 補 segment 遍歷防護；`ollama.rs` 改 1 MiB 串流算 SHA（不再整檔入 RAM，修掉一部分 P-3）；`server.rs` 完整解析 HTTP header + Content-Length body、`/api/tags` 改為真實掃描 manifests、`/api/pull` 嚴格 JSON + 400、`inject_model` 失敗不再假報 `success`、temp 檔加 `PULL_SEQ` 防撞 + RAII。
7. **CLI**：參數 parse 失敗明確報錯（不再 `unwrap_or` 偷換）、`preset_label` 正確傳給 LM Studio、jan 加 `TempCleanup`、`shared_weights.gguf` 副檔名修正。
8. **誠實化（特別值得肯定）**：`llmzip swarm`、`llmzip swarm pull`、`llmzip cluster pull`、Python `swarm_pull` 從「印出成功訊息的假實作」全部改為明確回報 `scheduled for v0.4.0 ... not enabled in v0.3.0-CE` + 非零退出。這正是 C-3 類問題的正確處置方式。

---

## 三、0.3.0 新發現缺陷

### 🔴 V-1【Critical｜主打功能為孤兒模組】`vram/` 完全未接線，ADR-0002 與實作嚴重不符

全 repo 搜尋 `VramBudget` / `LayerStreamPipeliner` / `ExpertVramCache` / `VramDropGuard` / `InVramCommitGate`：**命中全部集中在 `vram/mod.rs` 自身與其 `#[cfg(test)]`**，沒有一個 CLI / FFI / Python / MCP / streamer 入口 `use` 它。`lib.rs` 只多了一行 `pub mod vram;`。

對照 `docs/adr/0002-dynamic-in-vram-streaming.md`（Status: **Accepted**）：

| ADR 宣稱 | 實作實況 |
|---|---|
| `CudaDriverBackend` / host-staged open fallback | 只有 `MockVramBackend`，`DeviceMemorySlot.buffer: Vec<u8>` 純 RAM 模擬，**沒有任何真實 GPU backend** |
| 「Overlap forward execution of Layer N with **asynchronous** H2D prefetch of Layer N+1」 | `prefetch_next_layer` 是同步 `copy_h2d` + 同步 SHA-256；`synchronize()` 空實作；沒有 stream、沒有重疊 |
| `PinnedHostRingBuffer`、`SlotRecycler`、`ExpertPrefetcher` | **型別皆不存在** |
| 「FIPS 180-4 SHA-256 verification ... 才對 inference kernels 暴露」 | 見 V-9，是自算自驗 + 閘門可繞過 |
| 「Bit-exact integrity (SNR ≥ 99.99%)」 | 無任何 SNR 量測或精度驗證 |
| 「8 GB GPU 可執行 100B+ forward」 | 無任何推論引擎串接 |

**影響**：0.3.0 CE 若以「Dynamic In-VRAM Streaming」為主打，屬功能不實；5 個綠燈單元測試只證明 mock 的自洽，不證明任何 GPU 能力。

**處置（二選一，P0）**：
- (A) 補齊真 backend + 串接入口 + 整合測試後再宣稱；
- (B) **本次發佈降級**：ADR Status 改 `Proposed / Experimental`，README / Release Notes 明確標註「0.3.0 CE 未啟用；僅提供 API skeleton 與 mock 測試」，並把 `vram` 從 Highlights 移除。

---

### 🟠 V-2【High｜可重現性與 CI】`cargo test --workspace` 在 Windows 穩定失敗

```
error: linking with `link.exe` failed: exit code: 1104
LINK : fatal error LNK1104: ... pyo3_macros-*.dll を開くことができません
error: could not compile `llmzip-py` (lib) due to 1 previous error
```
連續兩次重現（第一次 `pyo3_macros-*.dll`、第二次 `llmzip-py` lib）。**單獨執行 `cargo test -p llmzip-py` 卻成功** → 判定為 workspace 併行連結時 pyo3 cdylib / PDB 檔名競爭（0.2.0 僅是 warning，0.3.0 惡化為 error），加上環境中 `target/debug/incremental/*.lock` 反覆出現 `アクセスが拒否されました (os error 5)`（外部行程鎖檔）。

而 `docs/reports/AUDIT_ATTESTATION.md:20-22, 43-48` 宣稱「任何機器 100% 可重現 `cargo test --workspace -- --nocapture`、25/25 通過」——**已被實測推翻**。

**修法**：
1. CI 改序列建置（`cargo test -p llmzip-core && cargo test -p llmzip-cli && ...`）或加 `.cargo/config.toml` `[build] jobs = 1`；
2. `CARGO_INCREMENTAL=0` 规避 incremental lock；
3. **更新 AUDIT_ATTESTATION**：移除「100% 任何機器」這類絕對化用語，改列實際環境與命令；指紋見 V-19。

---

### 🟠 V-3【High｜R-1 未修 + 新功能加劇】FFI / Python 三個入口仍單分片且整檔入 RAM

`llmzip-ffi/src/lib.rs:76-88`、`llmzip-py/src/lib.rs:65/81`、`157/174` 全部是 `fs::read(...)` + `shard_idx: 0`。4 分片模型經 FFI / Python 量化**只會轉第 1 分片**，且峰值 RAM = 單分片全檔（`Vec<u8>`）+ `sha256_hex(&raw)` 又掃一次。

0.3.0 新增的 `pull()` 雖走 `HfParallelStreamer`（有多分片），但 `quantize_stream` / `inspect` 這兩個主要 API 沒變。

**修法**：比照 `crates/llmzip-cli/src/engine_ops.rs` 抽出共用函式，FFI/Py 改呼叫 CLI 的多分片發現 + `BufReader` 串流；`inspect` 只需 `File::open` + `read_exact` 前 8 bytes + `seek` 讀 header slice，不需碰 tensor payload。若時程不足，**至少在 Python docstring / FFI header 明示「僅支援單分片，多分片請用 CLI」**。

---

### 🟠 V-4【High｜API 話術與假綠測試】Python 本地量化完全不發 progress 事件

`llmzip-py/src/lib.rs:268-286` 的本地分支（`else`）**沒有任何 `progress_callback` 呼叫**；只有 S3 分支（250-261）會發。但 docstring 寫 `Progress event emitted during streaming quantization`，`PyProgressEvent` 也宣告為通用事件。

而 `crates/llmzip-py/tests/test_llmzip_py.py::test_inspect_and_quantize_with_progress` 收集 `events` 後**完全沒有 assert**：
```python
events = []
def callback(event): events.append(event)
res = llmzip.quantize_stream(..., progress_callback=callback)
self.assertIn("committed_tensors", res)   # 沒有 assertGreater(len(events), 0)
```
→ 本地路徑 0 事件，測試照樣綠。且該檔案兩個測試都用 `except ImportError: self.skipTest(...)`，模組沒編進 site-packages 時**整份測試自動跳過也算通過**。

**修法**：本地分支在 `allow_threads` 外以固定 byte 間隔呼叫 callback（或讓引擎回傳 progress channel）；測試補 `self.assertGreater(len(events), 0)`，並把 `skipTest` 改為 CI 上 `fail`（用 env flag 控制）。

---

### 🟠 V-5【High｜R-2 只修了一半】Python S3 上傳缺完整性核驗

`llmzip-py/src/lib.rs:224-266`：只檢查 `engine.is_committed()`，接著 `File::open(tmp_path)` 直接把所有 bytes 餵給 `S3MultipartStreamer`。缺少 CLI 版 `engine_ops.rs` 有的三道關卡：

1. **未讀回前 4 bytes 比對 `GGUF_MAGIC_VERIFIED`** → 引擎若寫入異常或暫存檔被替換，仍照傳；
2. **未比對 `uploaded_bytes == total_expected_bytes`** → 磁碟滿 / 寫入截斷會上傳不完整檔且回報成功；
3. **未驗證 `staged_file.metadata().len()`** → 同上。

**修法（在 `streamer.complete()` 前插入）**：
```rust
let mut magic = [0u8; 4];
staged_file.read_exact(&mut magic).map_err(...)?;
if magic != *b"GGUF" { return Err(PyValueError::new_err("staged GGUF not committed")); }
if uploaded_bytes != total_expected_bytes {
    return Err(PyValueError::new_err(format!(
        "staged size {} != plan size {}", uploaded_bytes, total_expected_bytes)));
}
```

---

### 🟠 V-6【High｜假實作 + 格式錯配】`strata` MoE 專家切分

`main.rs:935-955` 與 `llmzip-py/src/lib.rs:459-490`：
```rust
let mut moe_slice = vec![0u8; 256 * 1024];
let n = Read::read(&mut f, &mut moe_slice)?;   // 讀的是 GGUF 檔案「開頭」
plugin.partition_experts(&moe_slice, 256, &shared_weights, None)?;
```
`plugins/strata.rs:43-60` 只是把這段 bytes **平均切成 256 份**寫成專家檔，且 `shared_dest = out_dir.join("shared_weights.safetensors")` 是 `fs::copy(shared_weights_src /* .gguf */, ...)` → **把 GGUF 內容存成 `.safetensors` 副檔名**。

註解寫「Read bounded payload slice from actual quantized weights instead of zero-filled dummy buffer」，但實際讀到的是 GGUF header + metadata，不是任何專家 tensor；專家數 256 是硬編碼。這與 C-3「假實作」同類，且比 0.2.0 的 zero-filled dummy 更具誤導性（看起來像真的）。

**修法**：從 GGUF metadata 解析真正的 MoE expert tensor 名稱 / offsets 後切分；或比照 swarm/cluster，**明確回報「strata target 尚未實作」並從 `pull` 支援清單移除**。

---

### 🟠 V-7【High｜輸入驗證缺失，可致死結 / OOM / 空檔上傳】

| 入口 | 問題 |
|---|---|
| `pull(concurrency=0)` / `--concurrency 0` | `hf/range_scheduler.rs:238` `max_window = concurrency*2 = 0` → `Semaphore::new(0)` 永久 pending、`mpsc::channel(0)` panic；**整條下載管線死結且無 timeout** |
| `concurrency = usize::MAX` | `concurrency * 2` 溢位（debug panic / release wrap 成 0） |
| `quantize_stream(s3_part_size_mb=0)` | `vec![0u8; 0]` → `read` 立即回 0 → 上傳 0 bytes 卻 `complete()` 成功，S3 产出空物件 |
| `s3_part_size_mb` 超大 | `* 1024 * 1024` 溢位或 OOM |
| `swarm_seed(chunk_size=0)` | `Chunker::split` 除以零風險（未驗證） |
| `--port 0` / `--concurrency 0` | 只擋 parse 失敗，不擋值域 |

**修法**：所有數值參數加 `if v == 0 || v > LIMIT { return Err(...) }`；`concurrency` 建議 clamp `1..=32`，`s3_part_size_mb` 建議 `5..=512`（S3 multipart 最小 part 5 MiB，現有預設 16 合法但程式未擋 <5 會被 S3 拒絕）。乘法一律 `checked_mul`。

> 附帶：`--upstream-port`（V-8）與 `LineProfile::Auto`（R-6）也屬此類「解析了但沒接線」問題。

---

### 🟠 V-8【High｜假參數】`--upstream-port` 解析後直接丟棄

`main.rs:1674-1685`：
```rust
"--upstream-port" => {
    ...
    let _upstream: u16 = args[i + 1].parse().unwrap_or_else(|_| { ... });
    i += 2;
}
```
`_upstream` 無後續使用，全檔 grep `upstream` 只命中 `total_upstream_size` 等無關變數。**使用者設定上游埠會被靜默忽略**，且 `--help` 若列出此參數即构成不實功能。

**修法**：接進 proxy config（`OllamaProxyConfig` 的 upstream port 欄位）或移除該參數與文件。

---

### 🟡 Medium 級（V-9 ~ V-18）

| 編號 | 位置 | 問題 | 修法要點 |
|---|---|---|---|
| **V-9** | `vram/mod.rs:242-244, 367-368, 397-408, 412-426` | `InVramCommitGate` 是**假驗證**：`expected_hex` 由同一份 `weights` 自算，只驗證 `copy_h2d` 是否正確，無外部錨定；`verify()` 是 public 且無條件放行；`ping_gate` 初始即 `Verified`（空 slot 可被 `active_slot()` 交付）；`advance_layer` 切換後不讓舊 gate 失效 → 只 prefetch 一次即可 `Ping→Pong→Ping` 並執行全零 buffer | gate 改為接收外部 expected digest；初始 slot 保持 `Locked`；`advance_layer` 後對舊 active `lock()`；移除 public `verify()` 或改 `pub(crate)` |
| **V-10** | `vram/mod.rs:304-307` | `VramDropGuard::take(mut self)` 先 `slot.take()`，隨後 `Drop` 見 `None` → **不 free backend、不 release budget**，計數永久偏高 | `take` 內主動 `backend.free(...)` + `budget.release_vram(size)`，或回傳另一個仍持有 guard 的型別 |
| **V-11** | `vram/mod.rs:71, 106` | `release_*` 用 `saturating_sub`，重複釋放 / 超額釋放被靜默吞掉 | 改 `checked_sub`，不足時回傳 `VramError` |
| **V-12** | `vram/mod.rs:490-498` | `lru_order.pop_front()` 回 `None` 時仍繼續 allocate + insert → `slots.len() > capacity` 無上限成長 | 加 `assert_eq!(slots.len(), lru_order.len())` 或 evict 失敗即 `Err` |
| **V-13** | `vram/mod.rs:397-408, 341-346` | 每層一次全量**純量** SHA-256（P-1 瓶頸延伸到 VRAM 路徑，且是無效驗證）；`slot_size` 固定，超大層直接 `H2D out of bounds`，小層則 slot 尾部殘留上一層資料 | 移除自算自驗或換外部 digest；slot 改可變尺寸 / 記錄有效長度 |
| **V-14** | `security.rs:118-134` | `validate_source_path` 的 symlink 檢查**只查最終路徑**（`validate_target_path:77-85` 才逐級）；且**接受絕對路徑** → MCP `inspect`/`verify`（`mcp.rs:198, 523`）仍是任意路徑存在性預言機，S-3/S-4 未真正收口 | 把 `validate_target_path` 的逐級 `symlink_metadata` 邏輯抽成共用函式給 source/verify；MCP 端額外限制根目錄 |
| **V-15** | `hf/range_scheduler.rs:151-175` | 206 有 `Content-Range` 但格式異常（`strip_prefix("bytes ")` / `parse::<u64>()` 失敗）時**靜默放行**，驗證可繞過 | 解析失敗一律 `HttpRangeViolation` 或 retry 後報錯 |
| **V-16** | `plugins/server.rs:161-186, 129-160` | `/api/pull` 的 `model_name` 未做 URL/SSRF 防護即進 `HfStreamerConfig.repo_id`；`/api/tags` 回傳 `model:tag` 缺 registry/namespace，與 Ollama manifest 命名不符；同步 `fs::read_dir` 跑在 async task 內 | 白名單 `^[A-Za-z0-9_.\-/]+$` + 禁止 `?/#/@`；tags 補完整名稱；目錄掃描改 `spawn_blocking` |
| **V-17** | `plugins/ollama.rs:99-130` | `tmp-ollama-{pid}.unverified` 固定檔名，並發兩次 `inject_model`（proxy 多 pull）會交錯寫入同一檔毀損 blob；`rename` 前無 `sync_all()`，斷電可產生不完整 blob | 加 atomic seq / UUID；寫完 `dst_file.sync_all()`；rename 前驗 `gguf_size` |
| **V-18** | `io_prealloc.rs:30-33, 7-28` | `libc::kill(pid,0)==0` 把 **EPERM**（他人進程）誤判為 dead → 誤刪活鎖；Windows `OpenProcess` 權限不足回 null 同理 | Unix 檢查 `errno == ESRCH` 才判 dead；其餘視為 alive |

---

### ⚪ Low 級（V-19 ~ V-22）

- **V-19｜文件與產物一致性**：
  - `dist/` 有 `RELEASE_NOTES_v0.1.0.md` / `v0.2.0.md` 與 `bundle_v0.3.0/` / `llmzip-v0.3.0-windows-x86_64.zip`，**獨缺 `RELEASE_NOTES_v0.3.0.md`**；
  - `AUDIT_ATTESTATION.md:11, 59` 的固定指紋 `D3AB22DE02B1…` 與實測 `dist/bundle_v0.3.0/llmzip.exe` 的 `7972313FEAD0E2…` **完全不同**，且測試數寫 25（現為 62+6），「100% 可重現」不成立；
  - `dist/bundle_v0.3.0/README.md:14` 仍寫「請用 **v0.2.0** 重新量化」。
  - → 補 0.3.0 Release Notes（含 breaking change、vram 降級聲明、swarm/cluster 未啟用）、重新產生指紋並標註 commit hash + toolchain、修正 README 版本指引。
- **V-20｜`pull()` 的 `auth_token` 不一致**：Python `pull` 只有 `ollama` / `strata` 分支帶 `hf_token`，`lm-studio` / `jan` 硬寫 `auth_token: None`（`lib.rs:418, 439`）→ 私有 repo 會失敗；CLI `cmd_pull` 已用 `resolve_hf_token()` 統一。
- **V-21｜MCP `line` 參數靜默降級**：`mcp.rs:439-457` 未知值 `_ => LineProfile::Auto`，而 Auto = Fast（假的自動偵測）；與同檔案 preset 的嚴格報錯不一致。
- **V-22｜`inspect(path_or_url)` 命名誤導**：`lib.rs:56-63` 對 URL 直接 `Path::new(url).exists()` → 永遠回 `Input file not found`。

---

## 四、動態驗證結果（本輪實測，非引用報告）

| 命令 | 結果 |
|---|---|
| `cargo test --workspace` | ❌ **失敗** `LNK1104`（連續 2 次：`pyo3_macros-*.dll`、`llmzip-py` lib） |
| `cargo test -p llmzip-core -p llmzip-cli -p llmzip-ffi` | ✅ **62 passed / 0 failed**（core 22 unit 含 5 個 vram、e2e 19、cluster 3、dequant 5、hf 1、swarm 2、pipe 1、plugins 2、s3 3、strata 2、ffi 2） |
| `cargo test -p llmzip-cli --test test_mcp` | ✅ **6 passed / 0 failed** |
| `cargo test -p llmzip-py` | ✅ 編譯連結成功，**0 tests**（Rust 側無單元測試） |
| `cargo clippy --workspace --all-targets -- -D warnings` | ✅ **通過**（0 lint error；僅 `target/debug/incremental/*.lock` 刪除被拒的環境警告） |
| Python `unittest` | ⚠️ 未執行（需 `maturin develop`）；且測試內 `ImportError → skipTest` + 無 events 斷言，見 V-4 |
| `dist/bundle_v0.3.0/llmzip.exe --version` | `v0.3.0`，且含 `scheduled for v0.4.0` / `upstream-port` / `Invalid params` 等新字串 → **bundle 與當前源碼一致**（此點排除疑慮） |
| `sha256sum dist/bundle_v0.3.0/llmzip.exe` | `7972313fead0e2cae20439141bef4b73e0c7c754e0690dfffced2f686fcd3afc` ≠ 證書 `D3AB22DE…` |

> 再次印證：**「測試全綠」與「可發佈」不等價**。62 個綠燈裡沒有任何一個能抓到 V-1（孤兒模組）、V-6（strata 假切分）、V-8（假參數）、N-2（自一致 Q6_K 測試）。

---

## 五、發布建議（0.3.0 CE）

### P0 — 發布阻斷，必須先處理
1. **V-1**：`vram` 接線補齊，或按處置 (B) 降級為 experimental 並從 Highlights / ADR Status 移除「Accepted」。
2. **N-2**：補**真正的判別性 Q6_K 測試**。不要再用 `quantize → 自寫 dequant` round-trip。具體做法：
   - 單點激發：`src[1] = 1.0`（其餘全 0）。ggml 標準下元素 1 落在 `ql[1]` 低 nibble、`ql[0]` 高 nibble 必為零；舊「相鄰配對」會把元素 1 放進 `ql[0]` 高 nibble → 兩者對 `bytes[0] >> 4` 的斷言必然分歧。
   - **最可靠**：用 llama.cpp `quantize_row_q6_K_ref` 對一組固定 256-float 輸入產出 210 bytes，hardcode 成 `GOLDEN_Q6K` 後 `assert_eq!(quantize_q6_k(&src), GOLDEN_Q6K)`。Q4_K / Q8_0 建議一併補 golden。
3. **N-3**：殭屍鎖改原子接管。最低成本是「刪鎖前重讀內容並比對 pid 未變」；最穩是 Windows `LockFileEx` / Unix `flock` 於鎖檔上，讓 OS 保證唯一持有者。順便修 V-18 的 EPERM 誤判。
4. **V-2**：CI 改序列建置 + `CARGO_INCREMENTAL=0`，並更正 `AUDIT_ATTESTATION.md` 的絕對化宣稱與指紋。
5. **V-6 / V-8 / R-1**：這三項都是「宣稱有、實際沒有」。比照 swarm/cluster 的誠實作法——補齊或明確標註未支援，不可留在使用者可見的功能清單。

### P1 — 建議本版處理
V-3（FFI/Py 多分片，至少文件明示）、V-4（progress + 測試斷言）、V-5（S3 三道核驗）、V-7（數值參數值域 + `checked_mul`）、V-9 ~ V-10（VRAM gate / take 洩漏）、V-14（source 逐級 symlink）、V-17（ollama temp 防撞）。

### P2 — 可排程
V-11 ~ V-13、V-15、V-16、V-18 ~ V-22、R-3 ~ R-6、N-4、N-7。

### 回歸測試清單（建議加入 CI，優先於新增功能）
| 測試 | 攔截目標 |
|---|---|
| ggml **golden bytes**（Q4_K / Q6_K / Q8_0） | N-2 / C-1「自一致但不標準」 |
| 兩進程同時恢復同一死鎖（stress） | N-3 / V-18 |
| 4 分片模型走 CLI / **FFI / Python** 三入口皆產生 4 個輸出 | V-3 / C-2 |
| `quantize_stream` 本地路徑 assert `len(events) > 0` | V-4 |
| S3 staged 檔截斷 / 魔數錯誤 → 必須拒絕上傳 | V-5 / R-2 |
| `concurrency=0`、`s3_part_size_mb=0`、`chunk_size=0` → 必須 `Err` 而非 hang | V-7 |
| grep 生產代碼確實引用 `vram::`（或 ADR 標 experimental 的檢查） | V-1 這類孤兒功能 |
| Linux (`ubuntu-latest`) `cargo build && cargo test` | N-1 這類 cfg 分支盲點（本輪 Windows 仍覆蓋不到） |

---

## 六、一句話給決策者

**0.3.0 CE 的「修」是真的修了不少（15 項品質良好），但「報告說修好了」不等於「程式改了」，而主打的 VRAM 功能目前只有 mock 沒接線；在 V-1 降級/接線、N-2/N-3 補齊、V-2 CI 修正之前，建議不要對外宣稱 0.3.0 CE 正式可用。**

---
*本報告所有結論均取自當前工作區檔案與本輪實測輸出；未採信任何既有報告的「已修復」登載。*
