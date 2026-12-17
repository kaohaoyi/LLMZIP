# LLMZIP v0.1.0 — Initial Release

HatchZip-inspired Zero-Temp-File Streaming Quantizer & Model Loader for extreme disk-constrained environments.

## Highlights
- **Zero-Temp-File Streaming**: Quantize directly into pre-allocated output files (`pwrite`) as bytes stream through memory. Peak disk footprint is strictly `1.0x` final output size + `<4KB` WAL.
- **6 Quantization Presets**:
  - `q4_k_m`: Standard GGUF Q4_K_M (Q6_K on attention_v, ffn_down, lm_head).
  - `q8_0`: Standard GGUF Q8_0 (32-element blocks).
  - `awq`: AWQ W4G128 (Single-layer sliding-window forward calibration with embedded high-entropy calibration tokens).
  - `nvfp4`: NVIDIA Blackwell two-level microscaling (E2M1 weights + FP8 E4M3 micro-scales + FP32 global scale).
  - `mxfp4`: OCP Microscaling Formats (MX) v1.0 standard (E2M1 weights + E8M0 shared power-of-two exponent).
  - `fp8`: FP8 E4M3FN (32-element blocks with FP16 scales).
- **Zero-Re-Download Resume**: Micro-WAL (`.wal`) persists completed tensor bitset and **112-Byte SHA-256 internal mid-state** for instant HTTP `206 Partial Content` resume without re-downloading a single byte.
- **Cryptographic Security Guardrails (E01–E12)**:
  - Complete rejection of PyTorch Pickle (`.bin`/`.pt`) RCE vectors.
  - SafeTensors header size cap (100 MiB) against header-bomb OOM.
  - `UNVF` unverified header locked until all shard LFS SHA-256 hashes match upstream.
  - Vectorized `NaN`/`Inf` sanitization and non-aligned dimension fallback hierarchy.
- **Enterprise C ABI SDK**: `include/llmzip.h` with `llmzip_ffi.dll` for drop-in embedding in C/C++/Python inference engines.

## Assets & Checksums (Windows x86_64)
- **`llmzip-v0.1.0-windows-x86_64.zip`**: Complete standalone bundle (`llmzip.exe`, `llmzip_ffi.dll`, `llmzip.h`, `architectures.toml`).
- **`llmzip.exe`**: Standalone CLI binary.
- **`llmzip_ffi.dll`**: Native C ABI shared library.
- **`SHA256SUMS.txt`**: Cryptographic checksum attestation file.

```text
Algorithm       Hash                                                             Path
---------       ----                                                             ----
SHA256          68217890585340312076B48A9F3BAB0DBEE8FE18A6C4543F09E4D714A387C5FE llmzip-v0.1.0-windows-x86_64.zip
SHA256          185120FD81C3B9D73FE425BF5945A63EC9873621022AFE6CC993F27CD32A7314 llmzip.exe
SHA256          AAB65CCA089FCE905AFD643EB898C7BA1E6119FB6FABC647A7E411EB7CC02D85 llmzip_ffi.dll
```

## Getting Started
```bash
# Inspect upstream SafeTensors virtual tensor layout
llmzip.exe inspect model.safetensors

# Stream and quantize into GGUF / AWQ / NVFP4 in-place
llmzip.exe quantize model.safetensors model.gguf --preset q4_k_m
llmzip.exe quantize model.safetensors model.gguf --preset nvfp4

# Verify cryptographic commit lock
llmzip.exe verify model.gguf
```
