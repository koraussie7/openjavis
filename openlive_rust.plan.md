# OpenLive 완전 Rust 이식 계획 (openlive_rust.plan.md)

> 작성 2026-12-10 · 근거: `~/openjavis/services/agent` 실측 92파일 / **15,369줄**, `~/CodeGPT/autotrading/apps/desktop/src-tauri` 실제 Rust 셸(Tauri 2, 18 커맨드)

## 0. 현재 상태 (실측)

| 계층 | 구현 | 검증 |
|---|---|---|
| 데스크톱 셸 + 컴퓨터 제어 | **Rust (Tauri)** `openlive-desktop` v0.3.0 | `cargo build` ✅ · GUI 실행 ✅ · `cargo test --lib` ✅ 7 |
| AI 두뇌 (채팅·음성·에이전트) | **TypeScript/Node** `services/agent` | UI 연결 ✅ (`/api/models` 200 등) |
| 연결 | `ws://127.0.0.1:8787/live` (Rust → Node) | 계약 5항목 일치 확인 |

**목표**: Node 15,369줄을 Rust 로 옮겨 **Node 런타임 의존 0** 로 만든다.
**비목표**: UI(React/Next)는 그대로 둔다 — Rust 이식 대상은 백엔드.

## 1. 이식 영역 (실측 줄 수)

| # | 영역 | 대표 파일 | 줄 수 | 난이도 | Phase |
|---|---|---|---|---|---|
| 1 | HTTP 서버·라우팅 | `routes.ts`(hono) | ~400 | 낮음 | P1 |
| 2 | 세션 저장·설정 | `serve/*`, `settings*` | ~800 | 낮음 | P1 |
| 3 | **라이브 세션**(WS `/live`) | `live/session.ts` 764 | 1,400 | 중 | P2 |
| 4 | **턴 러너** | `live/turn-runner.ts` 284 | 500 | 중 | P2 |
| 5 | LLM 프로바이더 | `packages/harness/src/registry.ts` | ~300 | 중 | P2 |
| 6 | **ACP 에이전트**(codex/claude) | `agents/acp-agent.ts` **1,039** | 1,500 | **높음** | P3 |
| 7 | 에이전트 슈퍼바이저 | `agents/supervisor.ts` 174 | 400 | 높음 | P3 |
| 8 | **음성 파이프라인**(VAD/STT/TTS) | `voice/*` 합 **2,700** | 3,500 | **매우 높음** | P4 |
| 9 | 플로우 엔진 | `live/flow-ws.ts` 893 + `flow/*` | 1,600 | 높음 | P5 |
| 10 | 기능/스킬/커넥터 | `capabilities/*` 2,700 | 2,600 | 중 | P5 |
| 11 | 받아쓰기·알림·텔레메트리 | `dictate/*`, `reminders/*` | 900 | 낮음 | P6 |
| **합계** | | **92 파일** | **~15,400** | | |

## 2. 대체 크레이트 (실사용 확인 필요)

| Node 의존 | Rust 대체 | 비고 |
|---|---|---|
| `hono` + `@hono/node-server` | `axum` + `tokio` | WS 포함 |
| `ws` | `axum::extract::ws` 또는 `tokio-tungstenite` | `/live` |
| `zod` | `serde` + `validator` | 요청 검증 |
| `smol-toml`, `yaml` | `toml`, `serde_yaml` | 설정 |
| `onnxruntime-node` | **`ort`** | VAD/음성 모델 |
| `sherpa-onnx-node` | **`sherpa-rs`**(있으면) / `ort` 재구현 | STT/TTS 핵심 리스크 |
| `@agentclientprotocol/sdk` | **자체 구현**(`serde_json` + `tokio::process`) | ACP = JSON-RPC over stdio |
| `@huggingface/tokenizers` | `tokenizers` | |
| `undici`, `tar`, `unbzip2-stream` | `reqwest`, `tar`, `async-compression` | |
| `@modelcontextprotocol/*` | `rmcp` | |
| `@openlive/{db,flow-store,harness,shared}` | **`openlive-*` 크레이트** (이식 대상) | |

## 3. 크레이트 설계

```
openlive-rs/
├─ crates/
│  ├─ ol-core/        공통 타입(프로토콜/모델/설정) — serde. **모든 크레이트의 계약**
│  ├─ ol-db/          세션·설정·메시지 저장 (sqlite)
│  ├─ ol-harness/     프로바이더 registry, 다이얼렉트(anthropic/openai/openai-chat), 카탈로그
│  ├─ ol-agent/       턴 러너, 라이브 세션, 이벤트 스트림
│  ├─ ol-acp/         ACP 클라이언트 + 프로세스 관리(codex/claude)
│  ├─ ol-voice/       VAD/STT/TTS (ort/sherpa), 장치, 엔진
│  ├─ ol-flow/        플로우 엔진
│  ├─ ol-cap/         capabilities/skills/connectors
│  └─ ol-server/      axum HTTP+WS, Node 가 제공하던 라우트 대체
└─ apps/desktop (Tauri)  ← ol-server 를 in-process 로 사용(사이드카 제거)
```

**핵심 원칙**: `ol-core` 의 타입이 **기존 TS 타입과 1:1**(serde rename) — UI 를 고치지 않는다.

## 4. 단계별 진행 (각 단계는 "검증 가능한 산출물"로 끝난다)

### P1 — 계약 고정 + 서버 골격 ✅ (2026-12-10 완료)
- [x] **골든 캡처**: Node 실응답을 `openlive-rs/golden/*.json` 으로 저장
      (providers, settings, agents, flow/config, voice/engines, health)
- [x] `ol-core`: 캡처에서 **serde 타입 1:1** 생성 (`Health, Provider, Settings, AgentInfo, FlowConfig`)
- [x] `ol-server`: axum 으로 6 라우트 제공 (`/health`, `/api/{providers,settings,agents,flow/config,voice/engines}`)
- [x] 미이식 경로는 **명시적 501** `not_ported_yet` (조용한 404 금지)
- [x] **테스트 11개 통과** (ol-core 6 + ol-server 5)
- [x] **필드 정합성 diff 0** (Node :3000 ↔ Rust :8899: providers/settings/agents/health)
- **완료 기준 충족**: UI 가 요구하는 응답 형태와 동일
- 이 과정에서 **실제 드리프트 2건 발견/수정**: `AgentInfo` 필드 7개 누락, `cohereKey` 직렬화 누락

### P2 — 라이브 채팅 ✅ (프로토콜 계층 완료, 2026-12-10)
- [x] `ol-live` 크레이트: **ClientMsg / ServerMsg / SseEvent** 를 Node `live/session.ts` 와 1:1 serde 타입으로 이식
      (`user_text, cancel, control, bind, permission_response, set_model, set_mode, set_option` + 미지 태그는 무시)
- [x] `LiveSession` 상태 머신 + 주입 가능한 `TurnRunner` (`EchoRunner` 로 계약 검증)
- [x] **연결 게이트 이식** (`upgrade_allowed`): secret 있으면 `x-openlive-secret`/`?token=`, 없으면 loopback 오리진만
- [x] axum `/live` WS 라우트 — 실제 **Node 클라이언트로 왕복 검증**
      `status → text_delta×2 → done` (Node 순서와 동일)
- [x] 게이트 실측: 악성 오리진 **403**, 토큰 없음 **403**, 올바른 토큰 **101**
- [x] **테스트 20개 통과** (ol-core 6 · ol-live 9 · ol-server 5)
- [x] **P2-b: `ol-harness` 를 만들지 않고 `ol-acp` 로 재사용** — 실측 근거:
      moltis 는 OpenAI 호환 `/v1/*` 를 **노출하지 않는다**(303 → 웹 UI).
      대신 `moltis acp`(ACP = JSON-RPC over stdio) 가 실제로 동작:
      `initialize → session/new → session/prompt → session/update → end_turn`.
      같은 프로토콜을 codex/claude 도 말하므로 **클라이언트 하나로 셋 다** 처리 → SSE/다이얼렉트 포팅 불필요.
- [x] `ol-acp` 크레이트: 순수 파서(실제 moltis 출력 캡처로 테스트) + `AcpClient`(tokio) + `AcpRunner`
- [x] **실제 왕복 검증**: `OJ_ACP=1 OJ_ACP_CMD="moltis acp --echo"` →
      `status(ready) → status(thought) → text_delta×2 → done`
- [x] **테스트 30개 통과** (ol-core 6 · ol-live 9 · ol-acp 10 · ol-server 5)
- [x] 함정 해결: async 런타임 안에서 `block_on` → tokio 패닉 → **전용 스레드**에서 런타임 구동 + 채널로 이벤트 순서 보존
- **완료 기준(프로토콜)**: 충족 / **(실 LLM)**: 미완

### P3 — ACP 에이전트 (1~2주, 최대 리스크)
- [ ] `ol-acp`: JSON-RPC(stdio) 클라이언트 — `initialize/session/prompt/cancel`
- [ ] 프로세스 수명·출력 파싱·타임아웃·재시작
- **완료 기준**: codex/claude 실제 대화(툴콜 포함) Rust 로 처리

### P4 — 음성 (1~2주, 최대 리스크)
- [ ] `ort`: VAD 모델 로드·추론
- [ ] STT: sherpa-onnx 대체 경로 확정(없으면 `ort` + 모델 재구현)
- [ ] TTS: 기존 엔진(Qwen/VoxCPM) HTTP 연동부터, 이후 Rust 네이티브
- **완료 기준**: 마이크 → 텍스트 → 답변 → 음성 재생

### P5 — 플로우·기능 (2주)
- [ ] 플로우 엔진·스킬·커넥터·컴퓨터 제어 도구 연결(`openlive-cu`)
- **완료 기준**: 기존 플로우 예제 동작

### P6 — 정리 (1주)
- [ ] 받아쓰기·알림·텔레메트리
- [ ] sidecar 제거, 단일 바이너리 패키징(dmg)
- [ ] 부하/메모리 비교(Node vs Rust)

## 5. 검증 전략 (모든 단계 공통)

1. **골든 테스트**: Node 와 Rust 에 **같은 요청**을 보내 응답 JSON 을 **정규화 후 diff 0**
2. **프로토콜 캡처**: `/live` 메시지 시퀀스를 Node 에서 녹화 → Rust 재생 테스트
3. **UI 회귀**: 브라우저 자동화로 탭 전환·채팅 1회 스크린샷 비교
4. **성능**: 시작 시간, RSS, 턴 지연(p50/p95) — Node 대비

## 6. 리스크와 대응

| 리스크 | 영향 | 대응 |
|---|---|---|
| **sherpa-onnx Rust 바인딩 부재** | P4 지연 | `ort` 기반 재구현 또는 ONNX 모델 전환 / (임시) 음성만 Node 유지 |
| ACP 프로세스 관리 재현 | P3 | 프로세스별 상태 머신 + 통합 테스트 |
| 타입 드리프트(UI 불일치) | P1 실패 | 골든 테스트 diff 0 을 **P1 종료 조건**으로 |
| 15,400줄 규모 | 일정 | Phase 단위로 **동작하는 중간 상태** 유지(항상 돌아가는 앱) |
| 플로우 스키마(`flow-store`) | P5 | sqlite 스키마 그대로 읽기 |

## 7. 일정·전략

| 전략 | 기간 | 특징 |
|---|---|---|
| **점진 이식 (권장)** | 6~8주 | P1→P2 는 서비스 유지된 채 교체. P3·P4 구간만 Node 병행 |
| 일괄 이식 | 3~4주 대규모 | 위험: 한 번에 안 되면 전부 무력 |

**권장 경로**: P1·P2 완료 시점에 **이미 Node 없이 채팅이 도는 상태**가 된다(서비스 가치 즉시 확보).

## 8. 시작점 (P1 첫 작업)

1. Node 에서 실제 응답을 캡처해 `ol-core` 타입 생성:
   `GET /api/health|settings|models|providers|agents|voice/engines` → JSON → serde
2. `ol-server` axum 골격 + 같은 6개 라우트
3. 골든 diff 테스트로 P1 종료

