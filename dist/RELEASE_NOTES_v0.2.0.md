# LLMZIP v0.2.0 — Release Notes

## ⚠️ Breaking Changes & Historical Corrections
- **Q6_K GGML Bitplane Layout Standard Compliance**:
  - `quantize_q6_k` and `dequantize_q6_k` now fully conform to the ggml / llama.cpp standard cross-stride 64/96 layout (`ql[l+0] = e0 | (e2 << 4)`, `ql[l+32] = e1 | (e3 << 4)`).
  - **重要提醒 / Notice**: v0.1.0 曾以 `q4_k_m` 產出的模型（受舊 Q6_K 佈局影響）在 llama.cpp 上可能異常，需提醒使用者以 0.2.0 重新量化。(Models quantized with `q4_k_m` under v0.1.0 may experience decoding anomalies in llama.cpp due to legacy Q6_K layout differences; please re-quantize using v0.2.0.)

## Highlights
- **Multi-shard SafeTensors Streaming**: CLI automatically discovers sibling shards (`model-00001-of-0000N.safetensors`, directory scanning, or `model.safetensors.index.json`) and streams them seamlessly through low-RAM `BufReader` buffers.
- **SafeTensors Inverse Export**: `llmzip dequantize` command converts GGUF models back into HuggingFace-compatible sharded SafeTensors (`BF16`, `FP16`, `F32`).
- **Official Python SDK (`llmzip`)**: PyO3 bindings with GIL release for non-blocking Python streaming quantization pipelines, inspection, and dequantization.
- **Native Model Context Protocol (MCP)**: Run `llmzip mcp` to expose sandboxed inspection, quantization, and verification tools directly to Claude Desktop, Cursor, and Zed.
- **Full Security Hardening**:
  - S3 quantization verifies cryptographic GGUF commit lock locally before upload.
  - Stale PID-based dead lock recovery on crashed processes.
  - GGUF reader DoS limits on recursion depth, array elements, and string allocations.
  - Path traversal and symlink hijacking protection across all entry points.
  - AWQ channel-scale inverse compensation for distortion-free activation propagation.
