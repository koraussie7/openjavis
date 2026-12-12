# openlive-rs — OpenLive의 Rust 백엔드 (통합 진본)

> ⛔ **OpenLive Rust 코드는 이 저장소에만 있다.** 다른 폴더의 Rust 코드는 동결된 복사본이다.
> 작업을 시작하기 전에 **[`AGENTS.md`](./AGENTS.md)** 를 반드시 읽어라. 에이전트(Claude/Cursor/Codex)도 동일.

## 무엇이 들어 있나

| 경로 | 무엇 | 라이선스 | 빌드 |
|---|---|---|---|
| `crates/ol-core` | OpenLive 응답 스키마 (`golden/*.json` 에서 추출) | MIT | 루트 workspace |
| `crates/ol-live` | `/live` WebSocket 프로토콜 (Node `live/session.ts` 계약 이식) | MIT | 루트 workspace |
| `crates/ol-acp` | ACP(JSON-RPC 2.0) 클라이언트 — moltis/codex/claude | MIT | 루트 workspace |
| `crates/ol-remote` | Slipstream 원격지원 (프로세스 관리만, 링크 안 함) | MIT | 루트 workspace |
| `crates/ol-memory` | 생체모방 세션 기억 (subconscious-skill 이식, `ol-acp`에 선택 배선) — [설계 메모](./issues/ol-memory-subconscious-port.md) | MIT | 루트 workspace |
| `crates/ol-voice` | TTS/STT fallback 사다리 (OpenCrabs 이식, `/rust/api/voice/chain`) — [플랜](./issues/opencrabs-moltis-integration.md) | MIT | 루트 workspace |
| `crates/ol-server` | axum 서버 (`:8899`, `/live` WS) | MIT | 루트 workspace |
| `native/ol-input` | 키보드/OCR/클립보드/캡처 (napi cdylib) | Apache-2.0 | `cd native/ol-input && npm run build` |
| `native/openlive-cu` | 컴퓨터 제어 헬퍼 (화면/클릭/입력) | Apache-2.0 | `cd native/openlive-cu && cargo build --workspace` |
| `tools/agentring` | LiveKit/FCM 페어링 relay+daemon **골격** (핸들러 전부 `"ok"`) | — | `cd tools/agentring && cargo check` |
| `deploy/` | `openjavis.privseai.com` 배포 (Caddy/Tunnel/launchd/verify) | — | — |
| `issues/` | 서비스 상태·라우터 후보 메모 | — | — |
| `golden/` | Node 실응답 골든 데이터 | — | — |

## 빠른 확인

```bash
cargo check --workspace                              # ol-* + ol-input
(cd native/openlive-cu && cargo check --workspace)   # 컴퓨터 제어 헬퍼
(cd tools/agentring && cargo check)                  # relay/daemon 스텁
```

## workspace 경계 (의도된 분리)

- 루트 workspace: `crates/ol-*` + `native/ol-input`
- `native/openlive-cu`: **자체 workspace**. `scripts/build.cjs` 가 `target/` 을 직접 읽으므로 루트에 흡수하면 네이티브 빌드가 깨진다.
- `tools/agentring`: **자체 workspace**. axum 0.8 vs 루트 axum 0.7 — 한 lockfile 에 공존 불가.

## 관계

- 이 저장소 이전에는 Rust 가 3개 레포에 흩어져 있었다: `koraussie7/openjavis`(`~/CodeGPT/openjavis-rust`), `katipally/openlive`(`~/CodeGPT/openlive`), `~/openjavis`.
- 실서비스 웹(`openjavis.privseai.com`)은 TS 앱(`apps/web`)이 서빙하며, 이 저장소의 Rust 는 그 백엔드/네이티브를 제공한다.
- 원격(remote)은 2026-12-11 에 `katipally/openlive` 연결이 **제거**되었다. 필요하면 새 `origin` 을 추가해라.
