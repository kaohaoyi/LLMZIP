# Domain Docs

How the engineering skills should consume this repo's domain documentation when exploring the codebase.

## Before exploring, read these

- **`CONTEXT.md`** at the repo root (optional local workspace file; gitignored in public clones—fall back to `README.md` and `docs/adr/` if absent).
- **`docs/adr/`** — read ADRs that touch the area you're about to work in.

## File structure

Single-context repo:

```
/
├── CONTEXT.md  (optional, local workspace only; gitignored)
├── docs/adr/
│   └── 0001-zero-temp-file-streaming-quantization.md
└── crates/
```

## Use the glossary's vocabulary

When your output names a domain concept (in an issue title, a refactor proposal, a hypothesis, a test name), use the term as defined in `CONTEXT.md` (or `README.md` and `docs/adr/` if `CONTEXT.md` is absent in a public clone). Don't drift to synonyms the glossary explicitly avoids.

## Flag ADR conflicts

If your output contradicts an existing ADR, surface it explicitly rather than silently overriding.
