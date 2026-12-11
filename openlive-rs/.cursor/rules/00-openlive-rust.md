---
description: OpenLive Rust — single source of truth
alwaysApply: true
---
# OpenLive Rust — single source of truth

OpenLive Rust code lives **only** in this repository (`openlive-rs`), on `main`.

**NEVER** edit, commit, or copy code from these frozen locations:
`~/openjavis_rust/native/*`, `~/CodeGPT/openjavis-rust/native/**`,
`~/CodeGPT/openlive/native/**`, `~/openjavis/native/**`,
`~/CodeGPT/jev-interaction-clone-2/agentring-rust`.

Workspace boundaries (breaking them breaks native builds):
- `native/openlive-cu` — its own workspace, excluded from the root on purpose.
- `tools/agentring` — its own workspace (axum 0.8 vs the root's axum 0.7).
- `native/ol-input` — build with `npm run build`, never `cargo build --workspace`.

Verify with: `cargo check --workspace`, `(cd native/openlive-cu && cargo check --workspace)`,
`(cd tools/agentring && cargo check)`.

Full policy: `AGENTS.md`.
