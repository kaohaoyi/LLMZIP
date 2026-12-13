# LLMZIP 0.2.0 CE — 性能與安全隱患補充審計報告

> 審計身份：底層 Debug 專家（逐行走讀 + 熱路徑分析）
> 審計範圍：`crates/llmzip-core`（streamer / hasher / wal / ringbuf / io_prealloc / gguf_simd / cloud）、`crates/llmzip-cli`（main / mcp / security）
> 版本歸屬：所有問題均經 git 標籤樹核對，**v0.1.0 與 0.2.0 同時存在**（除特別標註外）。
> 本報告為 `BUG_AUDIT_v0.2.0_CE.md` 的補充章節，兩份文件配套閱讀；已收錄於 BUG 報告的問題（C-1～C-4、H-1～H-6）此處只做交叉引用，不重複展開。

---

## 一、性能問題（按影響排序）

### P-1｜SHA-256 為純純量實作，是整條串流管線的最大 CPU 瓶頸 【嚴重度：High】

**位置**：`crates/llmzip-core/src/hasher.rs:134-189`（`StreamingSha256::compress_block`）

**問題**：手寫的 FIPS 180-4 純量壓縮函數，未使用 SHA-NI / AVX2 指令集。`update()` 在 `stream_shard_slice` 的每個 chunk 上都被呼叫（串流熱路徑），量化速度再快也會被哈希速度卡住。

**影響估算**（單核）：
| 實作 | 吞吐 |
|---|---|
| 本專案純量 SHA-256 | 約 200–300 MB/s |
| `sha2` crate + `asm` 特性 | 約 1–2 GB/s |
| SHA-NI（Intel/AMD 近年 CPU） | 約 2–4 GB/s |

對 4 GB 模型僅哈希就要花 15–20 秒以上，且與量化串行執行，直接吃掉管線預期吞吐的 60–80%。

**修正方案**：`Cargo.toml` 加入 `sha2 = { version = "0.10", features = ["asm"] }`。由於 `Sha256MidState` 已把內部狀態（8×u32 state + tail buffer + 總位元組數）完整序列化，可**無損遷移**：用 `sha2::Sha256` 的 `compress` 底層函數替換 `compress_block`，mid-state 進出口格式（112 字節）完全不變，WAL 相容性不受影響。若要保留自研哈希，至少加 `#[cfg(target_feature = "sha")]` 的 intrinsics 路徑。

### P-2｜`crc32_ieee` 逐位元運算，慢兩個數量級 【嚴重度：Medium】

**位置**：`hasher.rs:278-291`

**問題**：每位元組跑 8 次迭代的位元級 CRC32（約 1 bit/cycle）。WAL 每次落盤（`MicroWal::to_bytes`）都呼叫它，雖然單次只有 4 KB，但 Slow profile 是每個 tensor 一次 fsync + CRC，累積開銷可觀。

**修正方案**：改用 `crc32fast` crate（運行時自動探測 SSE4.2/PCLMULQDQ），或至少換成 256-entry 查表法。一行依賴替換即可。

### P-3｜峰值記憶體 = 最大 tensor 的 3～5.5 倍，與宣稱的 RAM 預算模型不符 【嚴重度：High】

**位置**：`streamer.rs:404-460`（`quantize_and_commit_tensor`）、`ringbuf.rs`

**問題**：`LayerRingBuffer` 的預算（預設 512 MiB）只約束**原始位元組**，但 `quantize_and_commit_tensor` 在量化期間同時持有：
1. `raw_bytes`（F16 原始資料，1×，ring buffer 持有）
2. `f32_weights`（解碼後 FP32，2×）
3. `quantized_bytes`（輸出，約 0.5×）
4. **AWQ 路徑額外**：`dequantize_to_f32(&q_bytes, ...)`（`streamer.rs:437`）再配一次 2× 用於校準傳播

峰值 = 最大 tensor × 5.5（AWQ）/ ×3.5（一般）。一個 1 GB 的 `ffn_down` 或 embedding 表在 AWQ 模式下峰值 RAM 可達 5.5 GB——512 MiB 的「ring buffer budget」此時形同虛設，`store_layer_tensor` 的預算檢查（`ringbuf.rs:102-117`）根本沒有覆蓋這條路徑的 f32 中間產物。

**修正方案**：
- 在 `quantize_and_commit_tensor` 開頭先 `std::mem::take` 取得 ring buffer 內的 `raw_bytes` 所有權，解碼完成後**立刻 drop raw_bytes** 再量化（峰值降為 2×+0.5×）；
- AWQ 校準傳播改為分塊（按 row-group）串流 dequant，避免整層 2× 的臨時 f32；
- `EngineConfig.ring_buffer_budget_bytes` 的語義應明確為「單 tensor 及其中間產物總量」，並在進入 AWQ 前對最大 2D tensor 做 `size × 5.5` 預檢，超限直接報錯而不是 OOM。

### P-4｜ring buffer 單 chunk 快路徑仍做整 tensor 全量拷貝 【嚴重度：Medium】

**位置**：`ringbuf.rs:72-73`

```rust
// Fast path: entire tensor arrived in a single chunk
if chunk.len() == expected_len {
    return Ok(Some(chunk.to_vec()));   // 整個 tensor 再拷貝一次
}
```

CLI 路徑（`main.rs`）是把整個檔案讀進 `raw` 後按 1 MiB 切 chunk 餵入，單 tensor 幾乎必然跨 chunk，快路徑觸不到；但若呼叫方以大 chunk 餵入（例如未來的 HTTP 實作），這裡會多複製整個 tensor。配合 P-3 的 `to_vec` + decode，同一份資料在 RAM 裡最多存在 3 份。

**修正方案**：介面改為 `Result<Option<Cow<[u8]>>>`，或讓快路徑直接把 `chunk` 的所有權移交（呼叫端改用 `&mut Vec` 或 consumed 迭代器）。

### P-5｜模組名為 `gguf_simd` 但核心量化/解碼全是純量迴圈；rayon 工作單元過小 【嚴重度：Medium】

**位置**：`gguf_simd.rs` 全檔

**問題**：
- 檔名與對外文案都叫 SIMD，實際 `quantize_q8_0 / q4_k / q6_k` 與 `decode_and_validate_upstream_to_f32` 皆為逐元素純量運算（`f16_to_f32` 也是逐位元操作）。rayon 只是把純量迴圈平行化，沒有向量化。
- rayon 分塊粒度：`par_chunks_mut(34 * 64)`（Q8_0 每 batch 64 block ≈ 2176 位元組）、`par_chunks_mut(144 * 16)`（Q4_K 每 batch 16 block ≈ 2 KB）——單個工作單元只有數微秒，工作竊取與排程開銷占比偏高。

**修正方案**：短期把 rayon 粒度放大（Q8_0 每 batch ≥ 256 block、Q4_K/Q6_K ≥ 128 block）或改用 `par_iter().with_min_len()`；中期對 Q8_0（最簡單的 amax+round）做 AVX2 intrinsics；檔名建議改為 `gguf_quant.rs` 以免誤導。

### P-6｜三個入口整檔 `fs::read` 進 RAM + 全檔二次哈希 【嚴重度：High（性能面向）】

**位置**：`main.rs:191`（inspect）、`main.rs:289`（quantize）、`main.rs:410`（quantize-s3）

**問題**：對應 BUG 報告 C-2 的功能面，這裡補性能面：
1. `fs::read(input_path)` 把整個 safetensors（可能 5–15 GB）讀進 RAM；
2. `sha256_hex(&raw)` 對已在 RAM 的全檔**再做一次完整哈希**（又是 5–15 GB 的 CPU 時間）；
3. 之後 `stream_shard_slice` 又把 `raw` 按 chunk 切開逐塊餵哈希器——**同一份資料被哈希了兩次**（一次全檔預計算、一次串流餵入），第二次純屬浪費。

**修正方案**：本地路徑根本不需要「驗證哈希」——本地檔案不是不可信來源，`expected_sha256_hex` 應支援 `--expected-sha` 參數選填注入；未提供時跳過 E03 對本地檔的檢查。同時把 `fs::read` 改為 `File` + `BufReader` 串流讀取（引擎本來就是為串流設計的，本地模式卻沒用上）。

### P-7｜`LineProfile::Auto` 號稱自動探測，實為硬編碼等於 Fast 【嚴重度：Low】

**位置**：`streamer.rs:91-106`

**問題**：註釋寫「Auto-detect line quality and throughput」，實作上 `Fast | Auto => 1 MiB / sync 16`，沒有任何探測邏輯。慢速線路用戶選 auto 會拿到激進參數。

**修正方案**：短期在文件與 `--help` 中如實標註「auto = fast」；中期實作首 64 MiB 的吞吐探測再降級。

### P-8｜WAL 落盤路徑的琐碎開銷 【嚴重度：Low】

**位置**：`wal.rs:109-136`（`to_bytes`）、`wal.rs:209-216`（`sync_to_file`）

**問題**：每次 checkpoint 兩次 `Vec` 分配（`buf` + `crc_input` 全量複製）；`sync_to_file` 每次呼叫 `file.set_len()`（即使長度不變）+ `sync_data`。Fast profile 每 16 tensor 一次尚可，Slow profile（sync_interval=1）等於每 tensor 兩次 fsync（輸出檔 + WAL），機械碟上吞吐會崩到 MB/s 級。

**修正方案**：`crc_input` 兩段拼接改為兩次 `crc32_ieee` 續算（CRC 可拼接：先算 `[0..140]`，再以中間餘數續算 `[144..]`，免複製）；`set_len` 僅在長度變化時呼叫。

### P-9｜串流哈希器漏餵非 tensor 區間位元組（穩健性） 【嚴重度：Low】

**位置**：`streamer.rs:289-368`

**問題**：chunk 迴圈只把「header 區段」與「各 tensor 重疊區段」餵給 SHA-256。safetensors 規範允許 tensor 之間存在間隙（`data_offsets` 不要求連續），一旦上游真有間隙位元組，最終全檔哈希必錯 → 誤觸發 `Sha256Mismatch` 把好檔案 POISON 掉。

**修正方案**：在 tensor 重疊迴圈之外，把「本 chunk 中不屬於任何 tensor 的區段」也按序餵入哈希器（需要按絕對偏移排序後補洞），或在 preflight 階段檢測 data_offsets 間隙並直接拒絕（明確報錯優於誤判篡改）。

---

## 二、安全隱患（按嚴重度排序）

### S-1【新發現 · High】當機後 `.lock` 殘留會永久卡死斷點續傳——核心賣點「0-byte 重下載」在真實 crash 後失效

**位置**：`io_prealloc.rs:26-38`（`create_or_resume` 鎖取得）、`io_prealloc.rs:157-161`（Drop 釋鎖）

**問題鏈**：
1. `create_new` 建鎖後寫入 `pid=<id>`——**但這個 pid 從未被讀取或校驗**；
2. 進程崩潰 / 斷電 / 被 kill 時 `Drop` 不會執行，`.lock` 殘留；
3. 下次 `llmzip quantize` 進入 resume 流程 → `create_new` 撞到 `AlreadyExists` → 直接返回 `FileLocked` 錯誤退出。

**後果**：宣稱的 Micro-WAL 斷點續傳**只有在「優雅退出」時才有效**；恰恰是最需要續傳的崩潰場景，反而被自己的鎖擋死，用戶必須手動刪 `.lock` 才能恢復。此外殘留鎖也是一個自我 DoS 面（任何一次崩潰都讓後續所有 resume 失敗）。

**修正方案**（`io_prealloc.rs`）：
```rust
Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
    // 讀取殘留鎖中的 pid，檢查該進程是否仍存活
    let content = fs::read_to_string(&lock_path).unwrap_or_default();
    let pid = content.trim_start_matches("pid=").trim().parse::<u32>().ok();
    let alive = pid.map(|p| {
        // Windows: 打開 \\?\? 語意或用 OpenProcess；Unix: kill(p, 0) == Ok
        #[cfg(unix)]
        { unsafe { libc::kill(p as i32, 0) == 0 } }
        #[cfg(windows)]
        { /* GetProcessId 檢查，見報告附錄 */ false }
    }).unwrap_or(false);
    if !alive {
        let _ = fs::remove_file(&lock_path);   // 回收殭屍鎖
        // 重試一次 create_new
        ...
    }
    return Err(LlmZipError::FileLocked { .. });
}
```
同時建議鎖內容加入 `hostname + start_time` 做 NFS 場景的防誤判（pid 回收可能撞號）。

### S-2｜S3 直寫路徑偽造 'GGUF' 魔數 + 自算自驗 SHA（交叉引用 BUG 報告 C-4）【Critical】

`main.rs:471` 直接把 `GGUF_MAGIC_VERIFIED` 寫進上傳頭，`main.rs:428` 的 `sha256_hex(&raw)` 是自己算自己驗——S3 產物**零完整性保證**，「cryptographically committed」話術在 S3 路徑是虛假陳述。修正方案見 BUG 報告 C-4（上傳後 head 回讀校驗 + 支援 ETag/expected-sha 外部錨定）。

### S-3｜`validate_target_path` 不防符號連結與 TOCTOU（MCP 攻擊面）【Medium-High】

**位置**：`security.rs:32-71`

**問題**：
1. 只做**詞法**檢查（components 逐項），通過後 `PreallocatedOutputFile` 以 `create+truncate` 打開目標——**全程不檢查 symlink**。攻擊者（或被攻陷的 MCP 客戶端宿主）預先放置 `evil.gguf -> /home/user/.ssh/authorized_keys` 的符號連結，MCP `llmzip_quantize` 通過副檔名白名單後會**截斷並覆寫任意檔案**；
2. `path.exists()` 檢查與實際 open 之間存在 TOCTOU 視窗。

**修正方案**：
- 打開輸出檔時逐級 `symlink_metadata` 檢查（拒絕任何 symlink 元件），或 Windows 用 `FILE_FLAG_OPEN_REPARSE_POINT` / Rust `OpenOptionsExt` 的 `CUSTOM_FLAGS`；
- 用「先 open 後 fstat 是常規檔」取代 exists 檢查，消滅 TOCTOU；
- 對 `.wal` / `.lock` 附屬路徑施加同樣檢查（攻擊面相同）。

### S-4｜MCP 三個工具的路徑面完全不一致：inspect/verify 任意路徑探測、source 不設防 【Medium】

**位置**：`mcp.rs:166-235`

**問題**：
- `llmzip_inspect` 與 `llmzip_verify` 對傳入路徑**零校驗**（連副檔名都不查），構成任意路徑存在性預言機 + 4 位元組內容洩露（`mcp.rs:277` 直接回顯 magic bytes）；
- `llmzip_quantize` 只校驗 `output`，`source` 可以是 `/dev/zero`（`fs::read` 會撐爆 RAM）或 `/etc/shadow`（配合 fake 實作讀取成功即回報「成功」）。

**修正方案**：三個工具統一走 `validate_target_path`（inspect/verify 白名單 `.gguf/.safetensors` 副檔名）；quantize 的 source 同樣校驗 + 限制最大檔案尺寸。

### S-5｜MCP 工具為假實作（交叉引用 BUG 報告 C-3）【Critical】

`llmzip_quantize` 只做路徑檢查就回報「Successfully initiated… Commit lock atomic flip completed」——MCP 客戶端（LLM Agent）會**信以為真並向用戶轉述成功**，這是比 crash 更糟的信任模型污染。修正方案見 BUG 報告 C-3（最小誠實修復：回報 `not implemented`）。

### S-6｜`llmzip verify` 只看 4 位元組魔數，「密碼學驗證」話術過度承諾 【Medium】

**位置**：`mcp.rs:254`、`main.rs:604`

**問題**：commit 之後的檔案**任何篡改都不會被 verify 發現**——魔數翻轉只證明「寫入當下哈希通過」，不證明當下內容完好。用戶把 GGUF 傳給他人後，接收方無法用此工具驗證真偽。文件與 CLI 輸出中 "cryptographically verified / 100% committed" 的說法會誤導用戶把它當完整性工具用。

**修正方案**：短期在 verify 輸出加免責聲明（「僅驗證生產時狀態，非當前完整性」）；中期在 GGUF metadata 區段寫入全檔 SHA-256，verify 支援 `--deep` 全檔重算比對。

### S-7｜雲端憑證安全細節 【Low-Medium】

**位置**：`credentials.rs`、`client.rs:55-59`

1. `secret_access_key` / `session_token` 為普通 `String`，drop 時不 zeroize，可能落入 swap/core dump。→ 換 `secrecy::SecretString` 或手動 `zeroize`；
2. `endpoint_url` 以 `http://` 開頭時靜默 `with_allow_http(true)`——**AK/SK 會以明文走網路**。至少要在 CLI 打印顯著警告，或要求顯式 `--allow-insecure` 確認；
3. 匿名 fallback 憑證（`main.rs:457-464`）用 `"anon"/"anon"` 假字串而非 `Anonymous` 模式，某些 S3 相容服務會把帶簽名的 anon 請求記為 403 而非匿名讀。

### S-8｜MCP `SERVER_VERSION` 硬編碼 "0.1.0"，與 0.2.0 CE 發版不符 【Low】

`mcp.rs:10`。發 0.2.0 前應改為 `env!("CARGO_PKG_VERSION")`，否則 MCP 客戶端做能力協商時拿到錯誤版本。

### S-9｜WAL 完整性僅 CRC32，威脅模型未文件化 【Low】

CRC32 能攔截意外損壞，**攔不住惡意篡改**（無 MAC）。以本地工具的威脅模型而言可接受，但建議在 SECURITY 說明中明確寫出「WAL 不抗篡改，resume 前請自行確認磁碟可信」。

---

## 三、修復優先級路線圖（與 BUG 報告路線圖合併執行）

| 優先級 | 項目 | 預估工作量 |
|---|---|---|
| **P0（發版阻斷，併入 BUG 報告 P0）** | S-1 殭屍鎖恢復、S-2/C-4 S3 魔數偽造、S-5/C-3 MCP 假實作、S-3 symlink 防護 | 各 0.5–1 天 |
| **P1（0.2.x 內）** | P-1 SHA-256 加速、P-3 峰值記憶體治理、P-6 本地串流化、S-6 verify 話術修正、S-4 MCP 路徑統一校驗 | 各 1–2 天 |
| **P2（0.3 規劃）** | P-2 CRC32、P-4 ring buffer 拷貝、P-5 SIMD 真實化、P-7 Auto 探測、P-8、P-9、S-7、S-9 | 各 0.5–1 天 |

## 四、與 BUG 報告的交叉對照

| 本報告編號 | BUG 報告對應 | 關係 |
|---|---|---|
| S-2 | C-4 | 同一問題的安全面細化 |
| S-5 | C-3 | 同一問題的信任模型分析 |
| P-6 | C-2 | 同一問題的性能面細化（雙重哈希為新論點） |
| S-1, S-3, S-4, S-6, S-8, S-9, P-1～P-5, P-7～P-9 | — | **全新發現，未見於 BUG 報告** |

## 五、v0.2.0 發行前安全與性能修復確認（2026-11-15）

針對本補充報告中的 P0 / Critical / High 安全項目，已全數於工作區閉環修正並通過測試：
1. **S-1（殭屍鎖殘留修復）**：`crates/llmzip-core/src/io_prealloc.rs` 加入跨平台進程活躍性驗證（Windows `OpenProcess` / Unix `kill(0)`），檢測到死進程時自動回收 `.lock`，已由 `test_s1_stale_lock_recovery` 驗證。
2. **S-2 / C-4（S3 加密魔數繞過防範）**：`crates/llmzip-cli/src/engine_ops.rs` S3 流程完全整合 `StreamingQuantizeEngine` 本地加密驗證，確認檔案 commit 翻轉為 `GGUF` 魔數後始啟動 S3 分塊上傳。
3. **S-3 / S-4（符號連結與路徑審查）**：`crates/llmzip-cli/src/security.rs` 對目標路徑與來源路徑施加全階層 `symlink_metadata` 檢驗，防止符號連結穿透與 TOCTOU。
4. **S-5 / C-3（MCP 工具真實作）**：`crates/llmzip-cli/src/mcp.rs` 將 mock 替換為實際量化、校驗與預檢調用，已由 `test_mcp_real_inspect_quantize_and_verify_e2e` 驗證。
5. **S-8（MCP 版本對齊）**：升級為 `env!("CARGO_PKG_VERSION")`，消滅版本落差。
6. **P-6（低 RAM 串流讀取）**：`crates/llmzip-cli/src/engine_ops.rs` 以 `BufReader` 逐塊串流讀檔與哈希，消除多 GB 模型的雙重全內存分配與冗餘二次哈希。

---
*審計方法備註：所有「0.1.0 也存在」的判斷均以 git `v0.1.0` 標籤樹逐檔核對（`io_prealloc.rs` 鎖邏輯、`security.rs` 詞法檢查、`hasher.rs` 純量實作在 v0.1.0 中即為現狀）。*
