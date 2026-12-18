# LLMZIP 0.3.0 CE — Audit Attestation

This file is **not** a cryptographic signature. It records reproducible verification commands and current scope limits.

## Version

- Workspace / Python SDK version: `0.3.0`
- Community Edition license: `AGPL-3.0-or-later`
- Commercial license process is not inferable from this repository alone.

## Reproducible checks

```powershell
$env:CARGO_INCREMENTAL="0"
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
powershell -NoProfile -ExecutionPolicy Bypass -File .\test_sandbox_qa.ps1
```

## Current test scope

- Rust workspace tests are required to pass in CI before packaging.
- Python SDK tests require a built `llmzip` module; tests must not be accepted if skipped due to `ImportError`.
- Sandbox QA checks CLI help, version, error paths, pickle rejection, WAL CRC handling, and all six quantization presets on synthetic SafeTensors.

## 0.3.0 CE scope limits

- Multi-shard SafeTensors discovery is complete for the CLI; FFI / Python `quantize_stream` are single-shard and `inspect` must not be treated as multi-shard.
- `llmzip cluster`, `llmzip swarm`, Strata MoE, and vLLM/SGLang streaming are **not enabled in 0.3.0 CE**.
- `LineProfile::Auto` is an alias for `Fast`, not bandwidth auto-tuning.
- `verify` checks GGUF/UNVF commit magic, not post-commit content integrity; `--deep` full-file verification is not provided.
- `vram` is experimental API skeleton + `MockVramBackend`, not GPU execution.
- S3 integrity for Python requires staged GGUF magic + size checks + uploaded byte count before `complete()`.

## Cryptographic artifact fingerprints

Do not use stale hashes. Regenerate after a clean release build:

```powershell
Get-FileHash target\release\llmzip.exe -Algorithm SHA256
Get-FileHash target\release\llmzip_ffi.dll -Algorithm SHA256
```

Publish per-platform `SHA256SUMS-<platform>.txt` with the release tag and verify install scripts against it. Note: `dist/SHA256SUMS.txt` applies only to local developer bundles (`cd dist && sha256sum -c SHA256SUMS.txt`), whereas GitHub Release downloads must be verified against the matching `SHA256SUMS-<platform>.txt` asset (CI builds are not bit-for-bit identical to local builds). Detached `.sig` signatures are generated in CI only when `GPG_PRIVATE_KEY` is configured in GitHub repository secrets.

## Historical note

The previous `D3AB22DE...` fingerprint, `25 passed`, and `35 passed` claims are not valid for 0.3.0 CE. See `docs/BUG_AUDIT_v0.3.0_CE.md` for detailed findings.
