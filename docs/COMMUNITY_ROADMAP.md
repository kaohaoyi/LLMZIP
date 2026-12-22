# LLMZIP Community Roadmap (v0.3.0-CE+)

> Updated for v0.3.0-CE. Previous marketing/feedback notes have been retired; see `README.md` and `dist/RELEASE_NOTES_v0.3.0.md` for canonical release status.

## Released Milestones

- [x] **v0.1.0**: Zero-Temp SafeTensors streaming engine with GGUF & NVFP4 support, Micro-WAL crash recovery, and `UNVF` -> `GGUF` commit lock.
- [x] **v0.2.0**: Cloud object storage (`s3://` for S3/R2/MinIO), inverse SafeTensors export (`llmzip dequantize`), and Python SDK (`llmzip-py` via PyO3).
- [x] **v0.3.0-CE**: Native Hugging Face parallel Range streaming (`HF_TOKEN` support, backpressure), local inference plugins (Ollama, LM Studio, Jan, DeepSeek SGLang config), Named Pipe / Unix FIFO streaming, and experimental `vram` API skeleton.

## Planned Milestones

- [x] **v0.3.0-CE post-release hardening** (in `v0.3.0` tag & `main`): Install script SHA-256 checksum verification, portable packaging script, multi-language doc sync, `.deb` metadata alignment, Windows UNC path rejection, Docker CI build check, and 5-platform native wheel runtime tests.
- [ ] **v0.3.1**: Optional GPG release signing (`.sig` assets via `GPG_PRIVATE_KEY`).
- [ ] **v0.4.0**: Open server inference clusters (vLLM / SGLang IPC, TP=2/4/8) and decentralized P2P swarm distribution (`llmzip cluster` / `llmzip swarm`).
- [ ] **v0.5.0**: Dynamic In-VRAM streaming execution (ADR-0002) with real GPU backend integration.
