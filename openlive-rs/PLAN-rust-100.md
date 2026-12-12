# openjavis — Rust 100% 전환 계획

> 작성 2026-12-12 · 근거: `~/openjavis_rust/openlive-rs` 실제 트리, `~/openjavis/services/agent` 실측 LOC
> 이 문서는 **"Node 0줄"** 을 목표로 한다. 최종 산출물은 단일 Rust 바이너리(+데스크톱 앱)이며,
> `openjavis.privseai.com` 은 이 Rust 서버가 서빙한다.

---

## 0. 한 줄 결론

현재 Rust 는 **셸·컴퓨터 제어·프로토콜·서버 골격**까지 와 있다(`ol-*` 4,873 LOC, `native/*` 18,095 LOC).
남은 것은 **AI 두뇌(TypeScript `services/agent` 15,568 LOC, 그중 음성 5,014)** 이며,
이를 `ol-live / ol-acp / ol-voice` 로 옮기면 100% Rust 가 된다.

---

## 1. 현재 상태 (실측)

| 계층 | 구현 | LOC | 경로 | 상태 |
|---|---|---|---|---|
| 서버 HTTP/WS | Rust `axum` | — | `crates/ol-server` | ✅ `:8899` LISTEN, `/rust/health` 200 |
| `/live` 프로토콜 | Rust `ol-live` | — | `crates/ol-live` | ✅ Node 계약 1:1, 왕복 검증 |
| ACP 에이전트 클라이언트 | Rust `ol-acp` | — | `crates/ol-acp` | ✅ moltis/codex/claude 공통 경로 |
| 기억 | Rust `ol-memory` | — | `crates/ol-memory` | 🟡 Phase1(31 테스트), 미커밋 |
| 음성 fallback 사다리 | Rust `ol-voice` | — | `crates/ol-voice` | 🟡 chain/catalog(20 테스트), 미커밋 |
| 원격 제어 | Rust `ol-remote` | — | `crates/ol-remote` | ✅ 프로세스 관리 |
| 컴퓨터 제어 헬퍼 | Rust `openlive-cu` | ~9,800 | `native/openlive-cu` | ✅ macOS 실행 중 |
| 입력/OCR/캡처 | Rust `ol-input` (napi) | — | `native/ol-input` | ✅ 빌드 |
| **AI 두뇌(채팅·턴·플로우·스킬)** | **TypeScript** | **~15,568** | `~/openjavis/services/agent/src` | ❌ 이식 대상 |
| **음성(VAD/STT/TTS)** | **TypeScript** | **~5,014** | `…/src/voice` | ❌ 이식 대상 |
| 웹 UI | Next.js | — | `~/openjavis/apps/web` | 유지(비목표) |

> `ol-*` 합계 4,873 LOC, `native/*` 18,095 LOC. Node 두뇌는 `services/agent/src` 15,568 LOC(테스트 제외), 음성 5,014 LOC.

---

## 2. 목표 아키텍처 (Rust 100%)

```
openjavis.privseai.com
  └─(Cloudflare Tunnel)→ ol-server (axum :8899, 단일 바이너리)
        ├─ /            → apps/web 빌드 산출물(정적) — 서버가 직접 서빙
        ├─ /live (WS)   → ol-live  (세션 상태머신 + TurnRunner)
        ├─ /api/*       → ol-core 계약 + 실데이터
        └─ /rust/*      → (호환 유지, 위와 동일)

TurnRunner 구현:
  ol-acp   → codex/claude/moltis (JSON-RPC over stdio, 프로세스 관리)
  ol-voice → VAD/STT/TTS (sherpa-rs/ort) + Edge-TTS HTTP
  ol-memory→ 턴 간 기억 주입/기록 (ACP 에 선택 배선)
  ol-flow  → 자동화 엔진 (구 flow-ws)
  ol-cap   → skills/connectors/capabilities

데스크톱(선택): Tauri 셸 → ol-server in-process, Node sidecar 제거
```

**핵심 원칙**: `ol-core` 의 serde 타입이 기존 TS 타입과 1:1 — **UI 는 고치지 않는다**(골든 diff 0).

---

## 3. 이식 영역과 순서 (실측 기준)

| # | 영역 | 대표 TS | LOC | 난이도 | 크레이트 | Phase |
|---|---|---|---|---|---|---|
| 1 | HTTP·라우팅 | `server.ts`, `routes.ts` | ~400 | 낮음 | `ol-server` | **P1(완료)** |
| 2 | 세션 저장·설정 | `serve/*`, `settings*` | ~800 | 낮음 | `ol-core`+`ol-server` | P1 |
| 3 | 라이브 세션 | `live/session.ts` | ~1,400 | 중 | `ol-live` | **P2(프로토콜 완료)** |
| 4 | 턴 러너 | `live/turn-runner.ts` | ~500 | 중 | `ol-live` | P2 |
| 5 | ACP 에이전트 | `agents/acp-agent.ts` | ~1,500 | 높음 | `ol-acp` | **P3(클라이언트 완료)** |
| 6 | 에이전트 슈퍼바이저 | `agents/supervisor.ts` | ~400 | 높음 | `ol-acp` | P3 |
| 7 | 음성 파이프라인 | `voice/*` | ~5,014 | **매우 높음** | `ol-voice` | P4 |
| 8 | 플로우 엔진 | `live/flow-ws.ts`, `flow/*` | ~1,600 | 높음 | `ol-flow` | P5 |
| 9 | 기능/스킬/커넥터 | `capabilities/*` | ~2,600 | 중 | `ol-cap` | P5 |
| 10 | 받아쓰기·알림·텔레메트리 | `dictate/*`, `reminders/*` | ~900 | 낮음 | `ol-core` | P6 |
| 11 | 정적 웹 서빙 | — | — | 낮음 | `ol-server` | P6 |
| **합계** | | | **~15,568** | | | |

> LOC 는 `services/agent/src` 실측(테스트 제외) 근거. 일부 영역 중복 집계 가능.

---

## 4. 단계별 완료 기준 (각 단계는 "돌아가는 상태"로 끝난다)

### P1 — 계약 + 서버 골격 ✅ (완료)
- [x] `golden/*.json` 캡처, `ol-core` serde 1:1
- [x] `ol-server` 6 라우트 + 501(not_ported_yet)
- [x] 골든 diff 0, 테스트 11

### P2 — 라이브 채팅 (프로토콜 완료, 턴 실행 미완)
- [x] `ol-live` ClientMsg/ServerMsg/SseEvent 1:1, 게이트(토큰/loopback)
- [x] `LiveSession` + 주입 가능 `TurnRunner`(EchoRunner)
- [ ] `turn-runner.ts` 의 실제 턴 오케스트레이션(툴콜·스트리밍·취소) 이식
- **완료 기준**: Rust `:8899` 만으로 채팅 1턴 왕복(에이전트 백엔드 없이 Echo)

### P3 — ACP 에이전트
- [x] `ol-acp` 순수 파서 + `AcpClient(tokio)` + `AcpRunner`, 실제 `moltis acp` 왕복
- [ ] codex/claude 실제 대화(툴콜 포함) Rust 처리
- [ ] 프로세스 수명·재시작·타임아웃 상태머신
- **완료 기준**: Node 없이 codex/claude 와 멀티턴 대화

### P4 — 음성 (최대 리스크)
- [ ] `ort` 로 VAD 추론
- [ ] STT: `sherpa-rs`(있으면) / `ort`+모델 재구현 — **사전 스파이크로 확정**
- [ ] TTS: Edge-TTS HTTP(이미 `edge-tts` 커밋) → 이후 네이티브
- [ ] 오디오 장치·파이프라인(`cpal`)
- **완료 기준**: 마이크 → 텍스트 → 답변 → 음성 재생, Node 0

### P5 — 플로우·기능
- [ ] `ol-flow` 엔진(`flow-ws.ts`), `ol-cap`(skills/connectors)
- [ ] 컴퓨터 제어 도구를 `openlive-cu` 로 연결
- **완료 기준**: 기존 플로우 예제 동작

### P6 — 정리·단일 바이너리
- [ ] 받아쓰기·알림·텔레메트리
- [ ] `ol-server` 가 `apps/web` 정적 산출물 서빙(Next standalone)
- [ ] Node sidecar 완전 제거, dmg/단일 바이너리 패키징
- [ ] Node vs Rust: 시작시간/RSS/턴 지연(p50·p95) 비교
- **완료 기준**: 프로세스 목록에 Node 0, `openjavis.privseai.com` 이 Rust 단일 서버

---

## 5. 검증 전략 (공통)

1. **골든 diff 0**: Node 와 Rust 에 같은 요청 → JSON 정규화 후 비교 (P1 종료 조건, 계속 유지)
2. **프로토콜 캡처**: `/live` 메시지 시퀀스 녹화 → Rust 재생 테스트
3. **UI 회귀**: 브라우저 자동화로 탭·채팅 1회 스크린샷 비교
4. **성능**: 시작 시간, RSS, 턴 지연(p50/p95)
5. **3대 검증 명령**(초록 유지):
   ```bash
   cargo check --workspace
   (cd native/openlive-cu && cargo check --workspace)
   (cd tools/agentring && cargo check)
   ```

---

## 6. 리스크와 대응

| 리스크 | 영향 | 대응 |
|---|---|---|
| **sherpa-onnx Rust 바인딩 부재** | P4 지연 | P4 착수 전 스파이크: `sherpa-rs` vs `ort` 확정. 불가 시 음성만 임시 Node |
| ACP 프로세스 관리 재현 | P3 | 프로세스별 상태머신 + 통합 테스트 |
| 타입 드리프트(UI 불일치) | 전 단계 | 골든 diff 0 을 매 단계 종료 조건으로 |
| 15,568 LOC 규모 | 일정 | Phase 마다 "돌아가는 중간 상태" 유지 |
| 플로우 스키마 호환 | P5 | sqlite 스키마 그대로 읽기 |
| axum 0.7 vs 0.8 | agentring 병합 | 루트 axum 0.8 업그레이드를 별도 PR 로 먼저 |

---

## 7. 일정

| 전략 | 기간 | 특징 |
|---|---|---|
| **점진 이식(권장)** | 6~8주 | P1·P2 끝나면 이미 Node 없이 채팅. P3·P4 만 Node 병행 |
| 일괄 이식 | 3~4주 | 한 번에 실패하면 전부 무력 — 비권장 |

---

## 8. 저장소·디렉터리 정리 원칙 (발산 방지)

- **진본은 `~/openjavis_rust/openlive-rs` 하나뿐**이다. `crates/`, `native/`, `tools/`, `deploy/` 모두 여기서만 수정.
- 아래는 **동결 복사본** — 편집 금지, 정리 대상:
  - `~/openjavis_rust/native/` (진본 `openlive-rs/native` 의 상위 중복)
  - `~/CodeGPT/openjavis-rust/native/`
  - `~/CodeGPT/openlive/native/`
  - `~/openjavis/native/`
  - `~/CodeGPT/jev-interaction-clone-2/agentring-rust`
- 배포 스크립트의 `APP_DIR` 기본값은 `$HOME/openjavis_rust/openlive-rs` 여야 한다(현재 `~/CodeGPT/openjavis-rust` 를 가리켜 동결 트리에서 실행됨).
