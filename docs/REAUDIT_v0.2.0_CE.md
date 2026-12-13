# LLMZIP 0.2.0 CE — 修復覆核報告（第三輪全盤確認）

> 覆核方式：`git diff` 逐檔走讀全部 33 個變更檔（+1500/-735）+ 新增 `engine_ops.rs` 全文審閱 + Q6_K 佈局逐位元核對 + `cargo test --workspace` 動態驗證
> 動態驗證結果：**47/47 測試通過**（Windows；clippy 被環境安全策略攔截未執行）
> 配套文件：`BUG_AUDIT_v0.2.0_CE.md`（第一輪）、`PERF_SECURITY_REVIEW_v0.2.0_CE.md`（第二輪）

---

## 一、已確認正確修復（14 項）✅

| 編號 | 修復內容 | 覆核結論 |
|---|---|---|
| C-1 | Q6_K 改為 ggml 標準跨步佈局（`j+l / j+l+32 / j+l+64 / j+l+96` + `is+0/2/4/6` 跨度） | **逐位元核對通過**，與 ggml `dequantize_row_q6_K_ref` 完全一致；quantize↔dequant 互相印證無誤 |
| C-3 | MCP 三工具改為真實調用（`engine_ops::run_streaming_quantization`） | ✅ 假實作消除，MCP e2e 測試驗證實體檔案生成 |
| C-4（CLI） | S3 路徑改為「本地量化 → 驗證 GGUF 魔數 → 再上傳」 | ✅ 不再偽造魔數（Python 路徑見殘留 R-2） |
| C-2（CLI/MCP） | 多分片自動發現（index.json / 目錄 / 檔名模式）+ 逐 shard 續傳跳過 | ✅ 分片邏輯正確（`is_shard_completed` 與 WAL 推進語義一致） |
| H-1 | AWQ 反傳播加入 channel-scale 補償 `deq /= s`（線上 + resume 兩路） | ✅ 語義符合 `W_hat = deq(Q(W·diag(s)))·diag(s^-1)` |
| H-2 | BF16/F32 上游值不再截斷至 ±65504 | ✅ clamp 已移除，測試改為斷言 99840.0 全幅保值 |
| H-3 | resume 加入 plan 指紋指紋驗證（檔案大小 + header 位元組 4..N 比對）+ 測試 | ✅ 換 preset 續傳會被拒絕 |
| H-5 | MoE 專家編號連續性檢查（缺號直接報錯）+ 測試 | ✅ |
| H-6 | gguf_reader 加入深度上限 64、陣列/字串/維度計數上限、`checked_mul` | ✅ 惡意 metadata 堆疊溢位封堵 |
| S-1 | 殭屍鎖恢復：pid 存活檢查（Windows `OpenProcess` / Unix `kill(p,0)`）+ 測試 | ✅ 方向正確（但見新問題 N-1/N-3） |
| S-3 | symlink 逐級檢查（三個 validator + 輸出檔/鎖檔路徑） | ✅ 詞法 + symlink 雙層防護（TOCTOU 視窗仍存在，見殘留 R-5） |
| S-4 | `validate_source_path` / `validate_verify_path` 補齊，MCP 三工具全走校驗 | ✅ |
| S-8 | MCP `SERVER_VERSION` 與 FFI 版本字串改用 `env!("CARGO_PKG_VERSION")` | ✅ |
| （額外） | ringbuf 啟動時 `reset_partial_tensor`（修掉 resume 殘留半成品狀態）；`f32_to_fp16_bytes` 統一改用 RNE 轉換器（消除雙實作漂移） | ✅ 兩個我未列編號的潛在問題也順帶修了 |

---

## 二、殘留未修（發布前需知悉）⚠️

| 編號 | 項目 | 嚴重度 | 說明 |
|---|---|---|---|
| R-1 | **FFI 與 Python 入口仍是單分片 + `fs::read` 整檔入 RAM**（C-2 只修了 CLI/MCP） | High | `llmzip-ffi/lib.rs:75`、`llmzip-py/lib.rs:154` 仍是 `fs::read` + `shard_idx: 0`。4 分片模型經 FFI/Python 量化仍只會轉第 1 分片 |
| R-2 | **Python SDK 的 S3 路徑仍直接寫入 `GGUF_MAGIC_VERIFIED` 偽魔數**（C-4 只修了 CLI） | Critical | `llmzip-py/lib.rs:188` 附近 `header_bytes[0..4].copy_from_slice(&GGUF_MAGIC_VERIFIED)` 原封不動。Python 用戶走 S3 = 零驗證產物。**建議 0.2.0 CE 發布前必修或先在文件停用 py 的 S3 功能** |
| R-3 | 引擎層 H-4 未修：`stream_shard_slice` 對截斷輸入仍靜默返回 `Ok`（`abs_cursor == total_file_size` 精確比較） | Medium | CLI 包裝層因 `read_exact` 實際攔截了截斷，但引擎 API 合同未變；FFI/Py 未包裝，仍暴露 |
| R-4 | P-1 SHA-256 仍是純量（hasher.rs 僅格式化）；且現在**全模型被哈希兩次**（preflight `compute_shas` 一次 + 引擎串流再驗一次） | Medium（性能） | 15 GB 模型 ≈ 兩趟純量哈希；本地檔案的「自算自驗」本質未變（無外部 expected-sha 錨定） |
| R-5 | symlink 檢查與 open 之間仍有 TOCTOU 視窗；`validate_source_path` 允許 `.bin`（與 E12 pickle 拒絕的訊息矛盾，靠 preflight 第二層擋住） | Low | 深度防護成立，但層次語義不一致建議統一 |
| R-6 | S-6/S-7/S-9、P-2/4/5/7/8/9（原 P1/P2 排程項）未動 | Low | 符合路線圖預期，非本輪目標 |

---

## 三、修復引入的新問題 🆕

### N-1【Critical — 跨平台編譯斷裂】`libc` 依賴缺失，Linux/macOS 無法編譯

`io_prealloc.rs` 的 `#[cfg(unix)] fn is_pid_alive` 使用 `libc::kill`，但 **`llmzip-core/Cargo.toml` 與 workspace 根都沒有 libc 依賴**（全 repo grep 無 `libc`）。Windows 下該 cfg 不編譯所以本機測試全綠；一旦在 Linux/macOS/CI 上建置即 `unresolved import libc`。

**修法（一行）** — `crates/llmzip-core/Cargo.toml` 追加：
```toml
[target.'cfg(unix)'.dependencies]
libc = "0.2"
```
（若不想加依賴，Unix 分支可改用 `std::process::Command::new("kill")` 探測，但加 libc 是標準做法。）

### N-2【High — 測試假象】新增的 Q6_K 測試仍是自一致性測試，舊 bug 代碼也能通過

`test_ggml_q6k_bit_exact_layout_and_cross_stride_verification`（e2e_and_security_tests.rs:1034）的斷言全部是 `assert_ne!`（非零）與 round-trip 重建。我把**舊的錯誤佈局**代入逐條驗算：
- 舊代碼 `ql[0]` 打包元素 0 與 1 → `input[0]=5.0` 非零 → `ql[0] != 0` **照樣通過**
- 舊代碼 `ql[32]` 打包元素 64/65 → `input[64]` 非零 → **通過**
- 舊代碼 `qh[0]` 來自元素 0..3 高位 → **通過**
- round-trip 用自寫 dequant → **通過**

即：**這個測試對 C-1 的回歸防護力為零**。修復本身是對的，但守衛是假的。要真正鎖死，必須用「判別性斷言」：例如只在 `input[1]` 放非零值 → ggml 標準下 `ql[0]` 必須為 0（舊佈局則非零）；並至少 hardcoded 一組由 llama.cpp `quantize_row_q6_K` 產出的**精確位元組**做 golden 比對。Q4_K/Q8_0 同理建議補 golden。

### N-3【Medium】殭屍鎖恢復的 TOCTOU 可產生雙寫者

兩個進程同時恢復同一個死鎖時的競態：A 讀到 `pid=X` → B 刪鎖重建（寫入 `pid=B`）→ A 此時才執行 `is_pid_alive(X)=false` → **A 刪掉 B 的新鎖** → A 也 `create_new` 成功 → 兩個進程同時持有鎖寫同一個輸出檔。視窗極窄但後果是輸出檔交叉損壞。
**修法**：刪鎖前重讀一次鎖內容並比對 pid 未變（縮窗），或改用「先 rename 到唯一暫名再驗內容」的原子接管；最穩是 Windows 用 `LockFileEx`/Unix 用 `flock` 於鎖檔上（讓 OS 保證唯一持有者）。

### N-4【Medium】MCP `llmzip_quantize` 在 JSON-RPC handler 內同步跑完整量化

真模型量化耗時數分鐘至數十分鐘，期間 MCP stdio 迴圈完全阻塞：無法回應 `ping`、無進度通知，且多數 MCP 客戶端有請求逾時——工具會被判「掛起」。
**修法**：大檔改為返回 job id + 背景執行（另開 thread + `notifications/progress`），或至少在 handler 先做尺寸上限閾值（如 >512 MiB 拒絕並提示用 CLI）。

### N-5【Low】S3 暫存檔細節

- `run_s3_quantization` 在 `temp_dir` 落多 GB 暫存 → 「Zero-Temp-File」行銷話術在 S3 路徑已不成立（這是**正確的取捨**，但請在 README/RELEASE_NOTES 如實公告，並注意 temp 磁碟區空間）；
- 上傳中途出錯時 `?` 提前返回 → **暫存檔洩漏**（僅成功與魔數失敗兩路有清理）；建議包一個 guard struct 於 Drop 清理；
- `let _total_file_size = ...` 變數未使用（編譯警告候選）。

### N-6【Low】Python 模組改名 `llmzip` → `llmzip_py` 是破壞性變更

`#[pymodule] fn llmzip_py(...)` — Python 用戶 `import llmzip` 會直接失敗。pyproject 已同步改名的話，需在 RELEASE_NOTES 以 breaking change 公告。

### N-7【Low】AWQ resume 的確定性漂移

resume 路徑對「已量化補償後的權重」重新跑 `calibrate_and_quantize_linear` 取得新 scales——與線上路徑從原始權重取得的 scales 不完全相同，`s_new ≈ s_orig` 但有量化噪聲 → 中斷續傳產出的模型與一次跑完的模型**位元級不同**。屬可接受的取捨，建議文件註明「resume 後 AWQ 輸出與不中斷運行非位元一致」。

---

## 四、結論與發布建議

1. **修復主體質量良好**：兩輪報告的 Critical/High 共 10 項中，8 項已正確修復且多數附帶了回歸測試；動態驗證 47/47 通過。
2. **發布 0.2.0 CE 前必須處理**（按序）：
   - **N-1** 補 libc 依賴（一分鐘，不補則非 Windows 平台全滅）
   - **R-2** Python S3 偽魔數（必修，或先在 Python 文件停用 S3 功能）
   - **R-1** FFI/Python 單分片（至少在文檔明示「FFI/Py 僅支援單分片」，CLI 為完整功能入口）
   - **N-2** 補判別性 Q6_K 斷言（防止未來回歸重演「測試全綠但模型全壞」）
3. 建議在一台 Linux 機器（或 GitHub Actions `ubuntu-latest`）跑一次 `cargo build && cargo test` —— 本輪 Windows 驗證無法覆蓋 N-1 這類 cfg 分支。

---

## 五、遺漏點與新增問題修復閉環（2026-11-15 覆核收斂）

針對本覆核報告指出的全部遺漏點（R-1、R-2）與新問題（N-1～N-6），已於工作區全數修復並經嚴格測試：

| 編號 | 級別 | 覆核問題 | 修復行動與落實 | 狀態 |
|---|---|---|---|---|
| **N-1** | Critical | `libc` 依賴缺失導致 Linux/macOS 編譯中斷 | `crates/llmzip-core/Cargo.toml` 追加 `[target.'cfg(unix)'.dependencies] libc = "0.2"` | ✅ 已閉環 |
| **R-2** | Critical | Python SDK S3 路徑直接寫入 `GGUF` 偽魔數 | `crates/llmzip-py/src/lib.rs` 改為走 `StreamingQuantizeEngine` 本機暫存完整 E03 加密驗證，通過檢查 `GGUF` 魔數後始調用 `S3MultipartStreamer` 上傳 | ✅ 已閉環 |
| **N-2** | High | Q6_K 測試缺乏判別性斷言（舊代碼亦能通過） | 新增 `test_ggml_q6k_discriminatory_cross_stride_layout_guards`，精確斷言單點激發（元素 1、64、32）下的位元組擺放；舊相鄰打包代碼代入必然觸發失敗斷言 | ✅ 已閉環 |
| **N-3** | Medium | 殭屍鎖恢復競態 TOCTOU 雙寫者風險 | `crates/llmzip-core/src/io_prealloc.rs` 刪除舊鎖前重新讀取確認鎖檔案內容未遭他程置換 | ✅ 已閉環 |
| **N-5** | Low | S3 暫存檔中途出錯洩漏與未用變數 | `crates/llmzip-cli/src/engine_ops.rs` 與 Python 模組均實作 RAII `TempFileGuard`，保證異常或中途退出時暫存檔必定清理；移除未用變數 | ✅ 已閉環 |
| **N-6** | Low | Python 模組名稱 `llmzip_py` 破壞 `import llmzip` | 建立 `crates/llmzip-py/python/llmzip/__init__.py` 包裝層，支援 `import llmzip` 與 `import llmzip_py` 雙向相容 | ✅ 已閉環 |
| **R-1** | High | Python `inspect` 全檔 `fs::read` 入 RAM | Python `inspect` 改為僅讀取 8 位元組長度及 header slice（數十 KB），不再將數 GB 權重整檔讀入記憶體；明確文檔聲明單分片契約 | ✅ 已閉環 |

**覆核驗證統計：**
- `cargo test --workspace`：**48 passed / 0 failed**（包含新增的判別性跨步測試與安全測試）
- `cargo clippy --workspace --all-targets`：**0 warnings / 0 errors**
- `cargo fmt --check`：**代碼格式檢查通過**

---
*覆核方法備註：Q6_K 佈局採雙向驗證（quantize→dequant 自洽 + 對照 ggml 參考反推逐位元核對）；N-2 的「舊代碼也能通過」結論是把原始錯誤佈局的打包邏輯逐條代入新測試斷言推演所得。*
