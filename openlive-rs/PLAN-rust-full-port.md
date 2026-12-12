# openjavis.privseai.com — Rust 전면 포팅 계획

> 작성 2026-12-12 · 근거: 이 호스트의 실제 서빙 스택 실측 (`lsof`, `ps`, launchd, `services/agent/src` LOC)
> 목표: `openjavis.privseai.com`의 요청 처리 경로에서 **Node/TypeScript 런타임을 0으로** 만든다.
> 진본 코드: `~/openjavis_rust/openlive-rs` (crates/ol-*, native/*). 이 문서도 그 안에 산다.

---

## 0. 한 장 요약

지금 도메인이 실제로 쓰는 스택은 **Rust가 아니라 Node**다. Rust(`ol-server`)는 `/rust/*` 접두사에만 붙어 있다.

| 경로 | 현재 서빙 | 언어 | Rust 여부 |
|---|---|---|---|
| `/` (UI) | Next.js standalone `:3005` | TS/Next | ❌ |
| `/api/*` (34 route.ts) | Next.js API routes → agent `:8790` | TS/Node | ❌ |
| `/rust/*` | `ol-server :8899` | **Rust** | ✅ |
| `/cu/*` | bridge `:8789` → `openlive-cu` | Node 브리지 + **Rust 헬퍼** | 🟡 |

→ **Rust 전면 포팅 = `:3005`(Next) + `:8790`(agent) 두 Node 프로세스를 Rust 바이너리로 대체.**

---

## 1. 실측 현황 (2026-12-12 이 호스트)

### 서빙 프로세스
| PID | 명령 | 포트 | cwd |
|---|---|---|---|
| 733 | next-server (v16.3.6) | :3005 | `openjavis/apps/web/.next/standalone/apps/web` |
| 721 | node …`src/server.ts` (tsx) | :8790 | `openjavis/services/agent` |
| 734 | ol-server | :8899 | `openlive-rs/target/debug` |
| 36593 | node `openlive-bridge.mjs` | :8789 | canonical |
| 36587 | openlive-cu (Rust) | unix sock | canonical |
| 708 | node `melo_web/piper_ko_server.mjs` | (TTs) | `openjavis/melo_web` |

### 이식 규모 (실측 LOC, 테스트 제외)
| 영역 | LOC | 파일 | 난이도 | 대응 크레이트 |
|---|---|---|---|---|
| `services/agent/src/live` | 2,260 | 7 | 중 | `ol-live`(확장) |
| `services/agent/src/agents` (ACP) | 1,819 | 9 | 높음 | `ol-acp`(확장) |
| `services/agent/src/voice` | 3,237 | 14 | **매우 높음** | `ol-voice`(확장) |
| `services/agent/src/flow` | 800 | 6 | 높음 | `ol-flow`(신규) |
| `services/agent/src/capabilities` | 3,131 | 20 | 중 | `ol-cap`(신규) |
| `services/agent/src/connectors` | 1,194 | 7 | 중 | `ol-cap` |
| `services/agent/src/computer` | 671 | 3 | 낮음 | `ol-cu` 연동 |
| `services/agent/src/skills` | 648 | 6 | 중 | `ol-cap` |
| `services/agent/src/reminders` | 511 | 5 | 낮음 | `ol-core`+`ol-server` |
| `services/agent/src/dictate` | 241 | 2 | 중 | `ol-voice` |
| `services/agent/src/memory` | 137 | 2 | 낮음 | `ol-memory`(이미 이식) |
| `services/agent/src/telemetry` | 231 | 4 | 낮음 | `ol-core` |
| 최상위(`server/turn/prompt/providers`) | ~395 | 4 | 중 | `ol-acp`/`ol-server` |
| **agent 합계** | **~15,400** | 92 | | |
| `apps/web/src` (UI, **비목표**) | 33,542 | — | — | (유지) |
| `apps/web/src/app/api/**` (34 route) | — | 34 | 중 | `ol-server`(라우트 이양) |

> UI(33k LOC)는 **이식 비목표**. Rust 는 이 UI 가 호출하는 **API 계약**만 대체하고, 정적 산출물은 서버가 직접 서빙.

### 이미 완료된 Rust 자산
| 자산 | 상태 |
|---|---|
| `ol-server`(axum :8899, `/rust/*`) | ✅ 6 API + golden diff 0 |
| `ol-live`(`/live` ClientMsg/ServerMsg/SseEvent 1:1) | ✅ 프로토콜 이식, 게이트(토큰/loopback) |
| `ol-acp`(JSON-RPC over stdio) | ✅ moltis/codex/claude 클라이언트, 실왕복 |
| `ol-memory`(subconscious 이식) | ✅ 31 테스트, ACP 선택 배선 |
| `ol-voice`(TTS/STT fallback chain) | ✅ catalog/chain 20 테스트 |
| `openlive-cu` + `ol-input`(네이티브) | ✅ 실행 중 |

---

## 2. 목표 아키텍처 (Node 0)

```
openjavis.privseai.com
  └─ Cloudflare Tunnel ─→ ol-server (axum, 단일 Rust 바이너리) :80xx
        ├─ /  , /assets/*   → apps/web 정적 산출물 (Next `next build` 결과를 서빙만; 런타임 Node 없음)
        ├─ /api/*           → Rust 핸들러 (기존 34 route.ts 계약 1:1)
        ├─ /live (WS)       → ol-live 세션 + TurnRunner
        └─ /cu/*            → bridge 기능을 ol-server 로 흡수 (openlive-cu 는 Rust 유지)
  TurnRunner 구현: ol-acp(codex/claude/moltis) + ol-voice(VAD/STT/TTS) + ol-memory + ol-flow + ol-cap
  TTS 모델: Rust 네이티브(ort) 또는 초기엔 로컬 HTTP(piper) 유지 후 대체
```

**원칙**
1. 계약 우선: `golden/*.json` + 기존 route.ts 응답을 Rust serde 타입과 1:1, **UI 무수정**.
2. 각 Phase 끝에 "돌아가는 상태" 유지(항상 서비스 가능).
3. 전환은 Cloudflare ingress 경로 단위로: `/rust/*` → 새 경로로 옮겨가며 Node 비중 축소.

---

## 3. 단계별 계획

### P0 — 계약 고정 (0.5주) ✅ 대부분 완료
- [x] golden 캡처, `ol-core` serde
- [ ] **route.ts 34개의 요청/응답을 캡처**해 `golden/api/*.json` 추가 (지금은 6개만)
- [ ] SseEvent/턴 이벤트 시퀀스 Node 캡처 → `ol-live` 재생 테스트
- **완료**: 모든 UI fetch의 계약이 golden 으로 고정됨

### P1 — 정적 UI 서빙 + API 이양 (1주)
- [ ] `ol-server` 에 정적 파일 서빙(tower-http `ServeDir`) — `apps/web` `next build` 산출물(`.next/standalone` or `out`)을 Rust가 서빙
- [ ] 단순 API 를 Rust 로: `providers, settings, agents, models, voice/engines, health, ui-state, history*`
- [ ] Cloudflare ingress: `/`·`/api/*` → ol-server 로 전환(Next :3005 제거 목표)
- **완료**: 브라우저로 도메인 접속 시 Next 프로세스 없이 UI 로드 + 단순 API 200

### P2 — 라이브 채팅 (2주)
- [ ] `ol-live` 에 `turn-runner`(툴콜·스트리밍·취소) 이식 — `live/` 2,260 LOC
- [ ] `ol-server` 에 `/live` + SSE 이벤트를 8790 대신 제공
- [ ] `apps/web` 의 `NEXT_PUBLIC_LIVE_WS_URL` 를 Rust 서버로
- **완료**: Rust 만으로 채팅 1턴 왕복(에이전트는 ACP 백엔드)

### P3 — ACP 에이전트 (2~3주, 최대 리스크)
- [ ] `ol-acp` 에 session/supervisor/툴콜 수명, 재시작·타임아웃 상태머신 — `agents/` 1,819 LOC
- [ ] codex/claude 실제 멀티턴(툴콜 포함) Rust 처리
- **완료**: Node 없이 codex/claude 와 툴콜 대화

### P4 — 음성 파이프라인 (3주, 최대 리스크)
- [ ] `ol-voice` 확장: VAD(`ort`), STT(`sherpa-rs`/`ort` 스파이크로 확정), TTS(Edge-TTS HTTP → `ort`)
- [ ] 오디오 장치·스트리밍(`cpal`), 받아쓰기(`dictate/`)
- [ ] 기존 `piper_ko_server.mjs`(Node) 대체 또는 유지 결정
- **완료**: 마이크 → STT → 답변 → TTS 재생 전 구간 Rust

### P5 — 플로우·기능·커넥터 (2~3주)
- [ ] `ol-flow` 신규(`flow/` 800 LOC, `flow-ws`), `ol-cap`(`capabilities/`+`connectors/`+`skills/` ~5k LOC)
- [ ] `computer/`(671) → `openlive-cu` 연동, `/cu` 브리지를 ol-server 로 흡수
- **완료**: 기존 플로우 예제·스킬·컴퓨터 제어 동작

### P6 — 정리·단일 바이너리 (1주)
- [ ] `reminders/`(511)·`telemetry/`(231) 이식
- [ ] Next(:3005), agent(:8790), bridge(:8789) 프로세스 제거; ingress 단일화
- [ ] `cargo build --release` 단일 바이너리 + launchd 1개
- **완료**: `launchctl list | grep -E 'next|agent|bridge'` = 0, 도메인 전 경로 Rust

---

## 4. 검증 전략 (공통)

1. **골든 diff 0**: Node(:3005/:8790)와 Rust(:8899)에 같은 요청 → JSON 정규화 후 diff 0. P1 종료 조건.
2. **프로토콜 캡처**: `/live` 메시지 시퀀스 Node 녹화 → Rust 재생.
3. **UI 회귀**: 브라우저 자동화로 탭별 스크린샷 비교(채팅·플로우·받아쓰기·보이스).
4. **전환 게이트**: Cloudflare ingress 경로 단위 A/B — `/rust/*` 먼저, 이후 `/api/*`, 마지막 `/`.
5. **성능**: 시작시간·RSS·턴 지연(p50/p95) Node 대비.
6. **3대 검증 명령**(초록 유지):
   ```bash
   cd ~/openjavis_rust/openlive-rs && cargo check --workspace
   (cd native/openlive-cu && cargo check --workspace)
   (cd tools/agentring && cargo check)
   ```

---

## 5. 리스크

| 리스크 | 영향 | 대응 |
|---|---|---|
| **sherpa-onnx Rust 바인딩 부재** | P4 지연 | P4 착수 전 스파이크: `sherpa-rs` vs `ort` 확정. 불가 시 음성만 임시 Node |
| Next 정적 서빙(standalone) 재현 | P1 | `ServeDir` + SPA fallback; API 는 Rust, 페이지는 정적 |
| route.ts 34개 계약 드리프트 | P1~ | route별 golden 캡처 후 diff 0 |
| 툴콜/스트리밍 순서 | P2/P3 | 프로토콜 캡처 재생 테스트 |
| 15,400 LOC 규모 | 일정 | Phase 단위 "돌아가는 중간 상태" 유지 |
| 실서비스 중단 | 전체 | ingress 경로 단위 전환, 롤백 = 이전 ingress 복원 |

---

## 6. 일정

| 전략 | 기간 | 특징 |
|---|---|---|
| **점진 이식(권장)** | 8~10주 | P1·P2 끝나면 Node 없이 UI+채팅. P3·P4 만 Node 병행 |
| 일괄 이식 | 4~6주 | 한 번에 실패하면 전부 무력 — 비권장 |

---

## 7. 지금 바로 다음 3작업
1. `services/agent/src/app/api` 34 route 의 실제 응답을 Node 에서 캡처 → `golden/api/*.json` (P0).
2. `ol-server` 에 `ServeDir` 로 `apps/web` 정적 산출물 서빙 + ingress `/` 전환 (P1).
3. `ol-live` `turn-runner` 이식 착수 (P2).

> 배포·포트·ingress 는 `deploy/`(Caddyfile, cloudflared.config.yml, launchd) 참조. `/rust/*`→8899, `/cu/*`→8789, 그 외→3005 가 현재 실측 상태.
