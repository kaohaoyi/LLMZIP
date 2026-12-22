# ADR-0001: Zero-Temp-File Streaming Quantization & Cryptographic Resume Architecture

- **Status**: Accepted
- **Date**: 2026-10-25

## Context
Downloading and quantizing a 16 GB FP16 LLM on consumer hardware traditionally requires:
1. 16 GB disk space for the raw `.safetensors` shards.
2. 4.5 GB disk space for the quantized `.gguf` / AWQ output (and often another 16 GB intermediate file).
Total peak disk usage reaches 20.5 GB to 36 GB. Furthermore, naive byte-range streaming sacrifices whole-shard LFS SHA-256 verification or requires re-downloading entire 5 GB shards after a network drop.

## Decision
1. **SafeTensors-Only Upstream (`[E12]`)**: Reject PyTorch `.bin` (Pickle) files entirely. Inspect only the 8-byte header size (`<= 100 MiB`, `[E01]`) and JSON header of each `.safetensors` shard to construct the **Virtual Tensor Address Space (VTAS)** (`[E02]`).
2. **Deterministic Pre-Allocation (`[E05, E08]`)**: Calculate the exact quantized byte size and 32-byte aligned offset of every output tensor upfront (applying automatic alignment fallback `256 -> 32 -> 1` for non-multiple inner dimensions), pre-allocate the final file on disk (`fallocate` / `SetEndOfFile`), and write MoE 3D stacked experts directly to `base_offset + expert_id * stride`.
3. **Sequential Shard Hasher + Magic Commit Lock (`[E03]`)**: Stream each `.safetensors` shard sequentially from byte 0 to EOF so a streaming SHA-256 state machine verifies the locally computed stream SHA-256 over the sequential shard stream without storing the raw shard. Keep the output file header marked `"UNVF"` until all shards pass SHA-256 verification.
4. **112-Byte SHA-256 Mid-State WAL (`< 4KB`)**: Persist the internal FIPS 180-4 registers (`H[0..7]`, byte counter, and `<64B` tail buffer) plus the completed tensor bitset in `.wal` after each tensor flush, enabling zero-byte-redownload HTTP `206 Partial Content` resume (`[E09]`).
5. **Hybrid Dual-Track Quantization**: Support parallel CPU quantization (Rayon) for GGUF (`Q4_K_M`, `Q8_0`) and both pre-computed scales and Single-Layer Sliding-Window Calibration for AWQ (`AwqW4G128`).

## Consequences
- Peak disk footprint equals **1.0x the final quantized file size + 4 KB `.wal`**.
- Peak RAM footprint is strictly bounded to a single Transformer layer (`LayerRingBuffer`) plus optional Ping-Pong calibration activations.
- Any tampering in transit is caught deterministically before the `"GGUF"` magic header is unlocked.
