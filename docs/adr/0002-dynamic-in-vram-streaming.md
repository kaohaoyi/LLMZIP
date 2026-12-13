# ADR-0002: Dynamic In-VRAM Streaming Execution & Dual-Buffered Ping-Pong Pipeline

- **Status**: Proposed / Experimental (0.3.0 CE does not enable; API skeleton + mock only)
- **Date**: 2026-11-11
- **Constitution Ref**: Principles I, II, III, VIII, X

## Context
Consumer GPUs (e.g., 8 GB VRAM RTX 3060/4060 or unified memory workstations) cannot hold the full parameter footprint of 100B–671B class LLMs, causing immediate CUDA/Vulkan Out-Of-Memory (OOM) failures on model initialization. Traditional CPU offloading incurs heavy synchronization stalls unless Host-to-Device (H2D) transfers overlap asynchronously with forward computation inside a strictly bounded VRAM budget.

## Decision
1. **Bounded 6.0 GB VRAM Budget (`VramBudget` / `DeviceMemorySlot`)**:
   - Enforce a hard 6.0 GB usable VRAM ceiling on 8 GB GPUs (reserving 2.0 GB for OS/display/runtime context).
   - Host pinned staging (`PinnedHostRingBuffer`) is bounded strictly $\le 512\text{ MiB}$.
2. **Ping-Pong Layer Streaming (`LayerStreamPipeliner`)**:
   - Allocate at most 2 active Transformer Layer slots (`Ping`, `Pong`) in VRAM alongside KV Cache.
   - Overlap forward execution of Layer $N$ on Compute Stream with asynchronous H2D prefetch of Layer $N+1$ on Transfer Stream; immediately recycle completed slots via `SlotRecycler` in-place overwrite.
3. **In-VRAM Commit Gate (`InVramCommitGate`)**:
   - Newly uploaded VRAM slots remain in `LOCKED` state until FIPS 180-4 SHA-256 verification completes on the staged block, transitioning atomically to `VERIFIED` before exposing device handles to inference kernels.
4. **RAII Drop Guard (`VramDropGuard`)**:
   - Every device allocation and staging slot is wrapped in RAII lifetime guards that guarantee 100% VRAM release on scope exit, error, abort, or signal interruption.
5. **MoE Top-2 Dynamic Expert Cache (`ExpertVramCache` & `ExpertPrefetcher`)**:
   - Maintain a small fixed-capacity LRU ring of active routed experts in VRAM, performing zero-copy reuse on router cache hits and async H2D swap on misses.
6. **Clean AGPL-3.0 Backend Trait (`VramBackend`)**:
   - Abstract device allocation/transfer behind a portable `VramBackend` trait (`MockVramBackend` for bounded hardware simulation/testing, `CudaDriverBackend` / host-staged open fallback without proprietary GDS drivers or license checks).

## Consequences
- 8 GB consumer GPUs can execute 100B+ dense and MoE forward pipelines with zero temporary disk writes and bounded Host/Device footprints.
- Memory leaks across aborts are structurally prevented via RAII tracking counters.
- Bit-exact integrity (`SNR >= 99.99%`) is guaranteed across dynamic swaps before kernel exposure.
