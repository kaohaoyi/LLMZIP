# LLMZIP v0.3.0 Community Edition

## 0.3.0 CE scope

- Version `0.3.0`, AGPL-3.0-or-later.
- Native Hugging Face parallel range streaming; `HF_TOKEN` / `HUGGING_FACE_HUB_TOKEN`.
- CLI multi-shard SafeTensors discovery; FFI / Python `quantize_stream` remain single-shard.
- Ollama / LM Studio / Jan pull plugins; Ollama `/api/pull` proxy; llama.cpp named pipe; DeepSeek MLA + SGLang export.
- Python SDK `import llmzip`; `ProgressEvent` / `PyProgressEvent`; Python local progress emits at least one event; Python S3 staged GGUF checks.
- Python `concurrency` 1..32; `s3_part_size_mb` 5..512; reject `chunk_size=0`.
- Stale `.lock` recovery re-reads lock content before removing; Unix EPERM/ESRCH handling.
- Q6_K discrimination regression test.

## Not enabled in 0.3.0 CE

- `llmzip cluster pull`
- `llmzip swarm seed` / `llmzip swarm pull`
- Python `swarm_pull`
- Strata MoE `--target strata`
- v0.5.0 VRAM streaming; `vram` is experimental mock-only and not wired to GPU inference
- `LineProfile::Auto` = `Fast`, not auto-tuned
- Transparent forwarding of arbitrary requests to native Ollama
- Post-commit full-content `verify --deep`

## Security / release notes

- Run `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` with `CARGO_INCREMENTAL=0`.
- Regenerate release checksums; do not trust stale `AUDIT_ATTESTATION` hashes.
- Review `docs/BUG_AUDIT_v0.3.0_CE.md`.
- **Binary provenance**: Pre-built GitHub Release binaries (20 multi-platform assets) were built from commit `20b84a9` (verified via per-platform `SHA256SUMS-<platform>.txt`). Post-build source hardenings starting at `14271a5` (Windows UNC `\\` source path rejection, pinned `rust:1.98-slim-bookworm` Dockerfile, 5-platform native wheel CI tests, and doc alignments) are present in the `v0.3.0` tag / `main` source tree and local `dist/` Windows bundle, not in the pre-built `20b84a9` GitHub Release binaries.
