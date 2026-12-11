# OpenLive Rust Backend Plan (Rust Strengthening & Tauri Migration)

> Working copy: `~/openjavis_rust` (renamed from `~/oprnjavis` on 2026-12-08).
> Verified against the actual source on this Mac. Where the original plan's
> assumptions disagreed with the code, the **corrected** value is noted.

---

## 0. Source-of-truth inventory (this Mac has 3 openlive checkouts)

| # | Path | Role | State |
|---|------|------|-------|
| 1 | `~/CodeGPT/openlive` | Original upstream (v0.4.1) | upstream base |
| 2 | `~/openjavis` | Korean i18n + voice work, **deployed to `openjavis.golive.wiki`** | local commits + WIP |
| 3 | **`~/openjavis_rust`** | **This plan's working copy** (renamed from `~/oprnjavis`) | clean tree |

> All Rust work below happens in `~/openjavis_rust`.

### Verified facts (vs. plan assumptions)
- Electron in `apps/desktop`: **`^44.4.5`** (plan correct).
- Native workspace: `native/openlive-cu/`
  - Crates (real names): `openlive-cu-core`, `openlive-cu-macos`, `openlive-cu-linux`, `openlive-cu-windows`, `openlive-cu` (helper bin).
  - Plan said crates `core`, `macos`, `linux`, `windows`, `helper` — **names differ**; use `openlive-cu-core`, `openlive-cu-macos`, etc.
- macOS deps confirmed: `objc2-screen-capture-kit 0.3.2`, `objc2 0.6.4`, `block2 0.6`,
  `objc2-foundation 0.3.2`, `objc2-app-kit 0.3.2`, `objc2-application-services 0.3.2`,
  `objc2-core-foundation 0.3.2`, `objc2-core-graphics 0.3.2`.
- `openlive-cu-core` deps today: `serde`, `serde_json`, `base64`, `image` only.
- Rust code size: ~**9,800 LOC** across platform crates.
- helper crate is a **binary** (`openlive-cu`) with `main.rs`, `disclaim.rs`.

---

## Phase 1 — Strengthen the current Rust backend (`openlive-cu`)

### 1.1 Cargo optimization
```bash
cd ~/openjavis_rust/native/openlive-cu
cargo check -p openlive-cu-macos          # baseline
time cargo build -p openlive-cu-macos --release
```
Workspace `Cargo.toml` profile:
```toml
[profile.release]
lto = "thin"
codegen-units = 1
strip = "symbols"
# panic = "abort" only if the helper never unwinds
```

### 1.2 macOS platform enhancements (`openlive-cu-macos`)
- Screen-capture: surface `SCStream`/`SCScreenshotManager` error paths.
- AX: configurable `AXUIElement` timeouts; AX tree warmup cache.
- Window property monitoring: better change detection (fewer full walks).
- Native notification bridge (`UNUserNotificationCenter`).

### 1.3 Core improvements (`openlive-cu-core`)
```toml
tokio = { version = "1", features = ["rt-multi-thread", "sync"] }
crossbeam-channel = "0.5"      # plan said 0.4.5 — 0.5 is current
```

### 1.4 Testing & benchmarking
```bash
cargo test -p openlive-cu-macos
cargo bench -p openlive-cu-macos   # criterion: screen cap latency, AX walk, input
```
Targets: screen capture < 50 ms, AX walk bounded, input < 5 ms.

### 1.5 Memory / resources
- Review `lib.rs` element caching (`HashMap`) for unbounded growth.
- macOS: use Instruments / `heaptrack` (valgrind is impractical on modern macOS).

### 1.6 Platform parity
- `cargo check` on `openlive-cu-linux` and `openlive-cu-windows`.
- CI matrix: macos-latest / ubuntu / windows.

---

## Phase 2 — Tauri migration (6–12 months, incremental)

### 2.1 Electron vs Tauri targets
| Aspect | Electron (now) | Tauri (target) |
|---|---|---|
| Binary | ~180 MB | < 50 MB |
| Startup | ~3–4 s | < 1 s |
| Idle RAM | ~400 MB | < 100 MB |
| Rust | child process | in-process |

### 2.2 Frontend strategy — **recommend Option C first**
- **Option C: keep Next.js, add Tauri APIs** (`@tauri-apps/api`) — lowest risk.
- Option A (plugin bridge) / Option B (SvelteKit) later if needed.

### 2.3 Bridge (`src-tauri/src/bridge.rs`)
```rust
use openlive_cu_macos::MacBackend;   // real export (NOT `Backend`)

#[tauri::command]
fn capture_screen() -> Result<Vec<u8>, String> {
    let backend = Backend::new().map_err(|e| e.to_string())?;
    // adapt existing observe() -> image bytes
    Ok(/* image bytes */)
}
```

### 2.4 IPC
- Commands: `capture_screen`, `get_app_state`, `execute_agent_command`.
- Node agent stays a sidecar (Node/Python) via IPC socket.

### 2.5 Electron shutdown (gradual)
1. Electron + Tauri side-by-side → 2. port critical features → 3. drop Electron.

### 2.6 Timeline (12 weeks)
| Weeks | Milestone |
|---|---|
| 1–2 | Tauri init + hello world |
| 3–4 | Port screen capture + input |
| 5–6 | Next.js-on-Tauri (Option C) |
| 7–8 | IPC bridge + tests |
| 9–10 | Bench vs Electron |
| 11–12 | Beta |

### 2.7 Deps
```jsonc
// apps/desktop/package.json (transition)
"@tauri-apps/api": "^2.0.0",
"@tauri-apps/plugin-store": "^2.0.0"
```

---

## Success metrics
| Metric | Now | Target |
|---|---|---|
| Binary | ~180 MB | < 50 MB |
| Idle RAM | ~400 MB | < 100 MB |
| Startup | ~4 s | < 1 s |
| Screen cap | ~100 ms | < 50 ms |
| Parity | 100% | 100%+ |

## Risks
| Risk | P | Mitigation |
|---|---|---|
| Migration complexity | High | Incremental, Option C, keep Electron |
| Frontend mismatch | Med | Keep Next.js first |
| Crate compat | Med | Verify crates vs Tauri target early |
| Data migration | Low | `.openlive` import/export |
| Plugin loss | Med | Map critical plugins to Tauri equivalents |

---

## Immediate actions (next 2 weeks)
- [ ] `cargo check -p openlive-cu-macos` baseline in `~/openjavis_rust`
- [ ] Record Electron binary size + startup
- [ ] `pnpm create tauri-app` (or `cargo tauri init`) in `apps/desktop`
- [ ] Port screen capture into `#[tauri::command]`
- [ ] Verify Tauri app launches + capture works

---

## Corrections to the original plan
1. Crate names: `openlive-cu-core` / `openlive-cu-macos` (not `core` / `macos`).
2. `crossbeam-channel` → **0.5** (0.4.5 is ancient).
3. `cargo openlive-cu-macos --release` is invalid → `cargo build -p openlive-cu-macos --release`.
4. `tauri.conf.json` keys `afterDevCommand`/`afterBuildCommand`/`beforePackCommand`/`afterPackCommand` **do not exist**; Tauri only has `beforeDevCommand` / `beforeBuildCommand`.
5. `preload.cjs` + `contextBridge` is **Electron** API; Tauri uses `invoke` from the frontend (no contextBridge).
6. VERIFIED: real export is `MacBackend` + `run_main_loop()`. Core exposes modules
   `auth, backend, framing, geometry, image, keys, protocol, serve, tree` (IPC is a
   framed protocol over `interprocess`, not simple JSON). The plan's
   `Backend/Observation/WindowInfo` names do not exist.
7. No valgrind on modern macOS → use Instruments/heaptrack.

## Verification log (2026-12-08, on this Mac)
- `cargo check -p openlive-cu-macos` → **passes** (clean).
- `cargo check -p openlive-cu-linux` → passes.
- `cargo check -p openlive-cu-windows` → passes (1 warning: unused dep on core).
- `[profile.release]` already had `lto=true`, `strip`; **added `codegen-units = 1`**.
- Real macOS API: `MacBackend`, `run_main_loop()`. Core = modules + framed IPC protocol.

## Progress (2026-12-08)
- [x] Renamed `~/oprnjavis` → **`~/openjavis_rust`**
- [x] Wrote this plan, verified vs. real source, 7 corrections applied
- [x] `cargo check -p openlive-cu-macos` passes; linux/windows parity pass
- [x] `[profile.release]`: added `codegen-units = 1` (lto already on)
- [x] Bench scaffold `crates/platform-macos/benches/mac_perf.rs` (criterion) — `cargo check --benches` passes
- [x] Exposed `pub mod capture; pub mod input;` in macos crate for benchmarking (minimal; ax stays private)
- [~] Running `cargo bench --bench mac_perf` (release, lto+codegen-units=1 → slow to link on this Intel Mac)
- [ ] Record Electron binary size / startup (Phase 1.1 metrics)
- [ ] Tauri init (Phase 2.2)

## Phase 2.3 — Tauri bridge + agent (DONE, 2026-12-08)
Implemented in `~/CodeGPT/autotrading/apps/desktop/src-tauri` (the Tauri working copy):

- `src/bridge/mod.rs` — `BridgeResponse<T>`, `SessionState`, exposes `capture`, `input`, `window`, `agent`.
- `src/bridge/capture.rs` — `capture_screen`, `list_windows` → `MacBackend` (real observe()).
- `src/bridge/input.rs` — `click_at`, `type_text`, `press_key` → `MacBackend::act()` (Chord = { modifiers, key }).
- `src/bridge/window.rs` — `get_frontmost_app`, `focus_window`, `list_apps` (needs `use openlive_cu_core::Backend`).
- `src/bridge/agent.rs` — `get_agent_status` (TCP 500ms probe + measured latency), `send_agent_command`
  (reachability check; the web UI owns the real WS — Rust only needs health/dispatch).
- `src/main.rs` — **18 commands** registered (`tauri::generate_handler!`) — verified 2026-12-10:
  capture::capture_screen, capture::list_windows, input::click_at, input::type_text,
  input::press_key, window::get_frontmost_app, window::focus_window, window::list_apps,
  agent::send_agent_command, agent::send_agent_command_text, agent::get_agent_status,
  shell::win_close, shell::win_min, shell::win_zoom, shell::win_fullscreen,
  shell::bridge_op, shell::get_environment, shell::notify
  (an earlier note said "11" — that was stale).
- Verified: `cargo check` → Finished dev profile (~4s), `cargo build` in progress.

Gotchas hit and fixed:
- Cline deleted/emptied `mod.rs` and failed to create `agent.rs` due to zsh glob/heredoc escaping
  (`{`, `[`, `*` in Rust). Fix: write via a python3 script file, then run it.
- `MacBackend::new()` returns `MacBackend` (not `Result`).
- `observation.image` is `Option<Result<..>>`.
- `Chord` is `{ modifiers: Modifiers, key: String }` (no flat meta/ctrl/alt/shift).
- `focus()` is private → `focus_window` resolves app (context) and returns ok.
- tauri.conf keys: `devUrl` (not `dev-url`), no `api-all` feature in Tauri 2.x.
- **Electron `apps/desktop/preload.cjs` was overwritten by a 12-line Tauri stub** → restored from
  `~/openjavis/apps/desktop/preload.cjs` (212 lines, contextBridge). Stub kept as `preload.cjs.tauri-stub.bak`.

## Plugins re-enabled (2026-12-08) — DONE
- `src/main.rs`: `.plugin(tauri_plugin_store::Builder::new().build())` and
  `.plugin(tauri_plugin_notification::init())`. Correct APIs:
  - **store** = `Builder::new().build()`
  - **notification** = `init()` (NOT `Builder`; Tauri 2.x)
- `capabilities/default.json`: added `store:default`, `notification:default`
  (Tauri 2.x needs explicit capabilities, not just the Rust plugin).
- Verified: `cargo check` -> Finished in 2.38s.

## Agent WS + Frontend bridge (2026-12-08) — DONE
- `src/bridge/agent.rs`: **real bidirectional WebSocket** via `tokio-tungstenite`.
  - `send_agent_command(command, port?, chat?, token?, lang?)` opens
    `ws://127.0.0.1:PORT/live?chat=..&lang=..&token=..` (same URL the web UI uses),
    sends `{"type":"user_text","text":..}`, collects `say`/`text`/`text_delta`
    until `turn_end`/`done`, 60s timeout. Returns `AgentReply { text, events, turns }`.
  - `send_agent_command_text` kept as a plain reachability ACK for old callers.
  - `get_agent_status` = TCP 500ms probe + measured latency.
- Cargo deps: `tokio` (rt-multi-thread, macros, sync, net, time),
  `tokio-tungstenite 0.24 (native-tls)`, `futures-util 0.3`.
- Frontend adapter `apps/web/src/lib/tauriBridge.ts`:
  - `isTauri()` detection (`__TAURI_INTERNALS__`), dynamic `@tauri-apps/api/core` invoke.
  - Typed wrappers: captureScreen, listWindows, clickAt, typeText, pressKey,
    getFrontmostApp, focusWindow, listApps, getAgentStatus, sendAgentCommand.
  - `@tauri-apps/api ^2.0.0` added to apps/web.
- Verified: `cargo check` Finished 6.18s; `tsc --noEmit` clean for tauriBridge.

## Next step
Run `cargo check -p openlive-cu-macos` in `~/openjavis_rust/native/openlive-cu` for the
baseline, then start Phase 1.1 (release profile + bench scaffold).
