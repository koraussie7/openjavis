# ⛔ READ THIS FIRST — OpenLive Rust lives ONLY here

**Do not edit OpenLive Rust code in any other directory.** The following are frozen
read-only copies and must NOT be modified, committed, or copied from:

- `~/openjavis_rust/native/ol-input`, `~/openjavis_rust/native/openlive-cu` (pre-merge originals)
- `~/CodeGPT/openjavis-rust/native/**` (fork copy)
- `~/CodeGPT/openlive/native/**` (upstream `katipally/openlive`)
- `~/openjavis/native/**` (service-tree copy)
- `~/CodeGPT/jev-interaction-clone-2/agentring-rust` (moved to `tools/agentring`)

All OpenLive Rust work happens **in this repository, on `main`**.
Read `AGENTS.md` in full before the first edit — it holds the workspace boundaries
(`native/openlive-cu` and `tools/agentring` are excluded workspaces on purpose),
the license split (MIT for `crates/ol-*`, Apache-2.0 for `native/*`), and the three
verification commands.

If you think a change belongs somewhere else, stop and ask. Spreading code across
directories is what produced the six divergent copies this repo just absorbed.
