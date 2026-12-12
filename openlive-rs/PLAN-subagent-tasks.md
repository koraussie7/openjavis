# openjavis Rust 전면 포팅 — 서브에이전트 작업분배

> 작성 2026-12-12 · 상위 계획: `PLAN-rust-full-port.md` (이 문서는 그것을 **실행 단위로 분해**한 것)
> 진본: `/Users/brianyeon/openjavis_rust/openlive-rs` (branch `rust`) · 서빙 도메인: openjavis.privseai.com
> 각 작업 패키지(Work Package, WP)는 **독립 서브에이전트가 끝까지 수행**할 수 있게 자기완결로 기술한다.

---

## 0-1. 작업 폴더 (WORK ROOT) — 반드시 명시

모든 서브에이전트는 아래 **작업 폴더에서만** 편집한다. 이 경로를 벗어난 파일은 수정 금지.

| 구분 | 절대 경로 | 권한 |
|---|---|---|
| **작업 폴더 (WORK ROOT)** | `/Users/brianyeon/openjavis_rust/openlive-rs` | **읽기/쓰기/커밋** |
| 저장소 루트(그 상위) | `/Users/brianyeon/openjavis_rust` | git 조작만(Cargo 없음) |
| 빌드 산출물 | `<WORK ROOT>/target` | 생성/삭제 자유 |
| 별도 workspace | `<WORK ROOT>/native/openlive-cu` | 해당 WP 만 |
| 별도 workspace | `<WORK ROOT>/tools/agentring` | 해당 WP 만 |

**모든 명령의 시작 cwd 는 `WORK ROOT`** 로 고정한다:
```bash
cd /Users/brianyeon/openjavis_rust/openlive-rs
# 모든 cargo/git 명령은 이 디렉터리에서 실행
```
- 서브에이전트가 sandbox/다른 cwd 에서 시작하면 **먼저 위 경로로 `cd`** 하고, `pwd` 로 확인한 뒤 작업한다.
- 상대경로 대신 **절대경로**를 쓴다(`~/openjavis_rust/...` 금지, `/Users/brianyeon/...` 사용).

---

## 0-2. 오리진(원본) 폴더 — 수정 금지 (HARD RULE)

아래는 **오리진/참조 전용**이다. **읽기만 허용, 어떤 파일도 생성·수정·삭제·포맷·`git` 변경 금지.**

| 오리진(수정 금지) | 정체 | 용도 |
|---|---|---|
| `/Users/brianyeon/openjavis` | Node/TS 원본(실서비스 :3005, agent :8790) | **계약·동작 참조 읽기 전용** |
| `/Users/brianyeon/CodeGPT/openlive` | katipally 업스트림 베이스 | 참조 읽기 전용 |
| `/Users/brianyeon/openjavis_rust/native` | 동결 사본(symlink 외 잔재) | 참조 금지, 수정 금지 |
| `/Applications/OpenLive.app` | 배포된 앱 번들 | 건드리지 말 것 |

금지 행위(오리진 대상):
- `git add/commit/checkout/reset/stash`, 파일 write/append/`sed -i`, 포맷터 실행
- `cargo build`(오리진에 `target/` 생성), 의존성 설치
- 실서비스 프로세스 재시작·중단 (WP-H 오케스트레이터만, 그리고 **작업 폴더 바이너리로만**)

위반 시 되돌리고, 오케스트레이터에 **즉시 보고**한다.

---

## 0. 공통 규칙 (모든 서브에이전트 필수)

1. **진본만 수정**: WORK ROOT `/Users/brianyeon/openjavis_rust/openlive-rs/**` 만 편집. §0-1/§0-2 의 오리진 폴더(Node `~/openjavis` 등)는 **절대 수정 금지**(읽기 전용).
2. **계약 우선**: Node 원본의 응답을 `golden/*.json` 으로 고정하고 Rust serde 와 1:1. UI 코드는 고치지 않는다.
3. **검증(항상 초록)**:
   ```bash
   cd ~/openjavis_rust/openlive-rs && cargo check --workspace
   cargo test -p <크레이트>
   ```
   `native/openlive-cu`, `tools/agentring` 은 별도 workspace — 건드렸으면 그 폴더에서 `cargo check`.
4. **경계**: `crates/`=서버·계약, `native/`=OS 네이티브. 서로 import 금지(네이티브는 서브프로세스/유닉스소켓).
5. **금지**: 실서비스 Node 프로세스(Next:3005, agent:8790) 중단·삭제는 **오케스트레이터(Ingress/Release 에이전트)만** 한다.
6. **산출물**: 각 WP 끝에 (a) 커밋 (b) `cargo test` 결과 (c) 골든 diff 0 증거 를 남긴다.
7. **axum 0.7 고정**: 루트는 axum 0.7. 크레이트 추가 시 기존 `Cargo.toml` workspace 의존성을 따른다.

---

## 1. 에이전트 역할 지도

| 에이전트 | 소유 크레이트/영역 | 1차 WP | 의존 |
|---|---|---|---|
| **A. Contract** | `ol-core`, `golden/` | WP-A0~A3 | 없음(최우선) |
| **B. Server/Static** | `ol-server` | WP-B0~B3 | A |
| **C. Live** | `ol-live` | WP-C0~C2 | A, D |
| **D. ACP** | `ol-acp` | WP-D0~D2 | A |
| **E. Voice** | `ol-voice` | WP-E0~E3 | A |
| **F. Flow/Cap** | `ol-flow`(신규), `ol-cap`(신규) | WP-F0~F3 | A, D |
| **G. Integrations** | `/cu` 흡수, reminders, telemetry, dictate, memory 노출 | WP-G0~G2 | B, E |
| **H. Ingress/Release** | `deploy/`, launchd, 단일 바이너리 | WP-H0~H2 | B, C, E, F, G |

> **의존 순서**: A → (B, D 병렬) → C(라이브) → E(음성) / F(플로우·기능) 병렬 → G → H.  
> A 는 모든 후속의 전제이므로 **가장 먼저 착수**. C 는 D 의 `TurnRunner` 구현이 있어야 완결.

---

## 2. Work Packages

### WP-A — Contract (에이전트 A) · 0.5~1주

**목표**: 모든 UI fetch/WS 의 요청·응답을 Rust serde 타입과 1:1로 고정. 변경 시 diff 0 기준선 확립.

- **A0. route 캡처**: `apps/web/src/app/api/**/route.ts` 34개에서 실제 응답 캡처 → `golden/api/<path>.json`.  
  입력 fixture: 각 route 가 요구하는 최소 파라미터. 캡처 스크립트를 `scripts/capture-golden.mjs`(Node, 일회성)로.
- **A1. 타입 정의**: `crates/ol-core` 에 route 별 요청/응답 struct (serde camelCase). 누락 필드는 `#[serde(default)]`.
- **A2. diff 하네스**: `crates/ol-server/tests/golden_diff.rs` — Rust 핸들러 출력 vs `golden/api/*.json` 정규화 비교. **모든 WP 의 종료 게이트**.
- **A3. 라이브 시퀀스 캡처**: `/live` ClientMsg→ServerMsg 시퀀스(채팅 1턴) Node 녹화 → `golden/live/*.jsonl`. `ol-live` 재생 테스트 입력.

**완료 기준**: `golden/api` 34종 + `golden/live` 1종, `ol-core` 타입 컴파일, `golden_diff` 테스트가 현재 `/rust/api/*` 에서 초록.

**소유 파일**: `crates/ol-core/**`, `golden/**`, `crates/ol-server/tests/golden_diff.rs`, `scripts/capture-golden.mjs`

---

### WP-B — Server & 정적 UI (에이전트 B) · 1~1.5주

**목표**: `ol-server` 가 정적 UI 와 단순 API 를 직접 서빙(Next 런타임 제거 1단계).

- **B0. 정적 서빙**: `tower-http ServeDir` 로 `apps/web` 빌드 산출물 서빙. SPA fallback(`index.html`). 경로: `/`, `/assets/*`, `/_next/static/*`.
- **B1. 단순 API 이양**: `providers, settings, agents, models, voice/engines, health, ui-state, history, history/session` 를 `/api/*`(프리픽스 없이)로도 제공. 현재 golden 기반.
- **B2. 프록시 잔여**: 아직 Rust 미구현 API 는 임시로 `127.0.0.1:8790`(agent)로 리버스 프록시(전환기 한정). **TODO 표식**.
- **B3. 라우트 표**: `ol-server` 의 `/api/*` ↔ route.ts 대응표를 코드 주석/문서로 유지.

**완료 기준**: `:8899` 에서 `/`(UI) + `/api/providers|settings|agents` golden diff 0. Next 없이 브라우저 로드 성공(코드 레벨).

**소유 파일**: `crates/ol-server/src/**`, `crates/ol-server/tests/**`

---

### WP-C — Live 채팅 (에이전트 C) · 1.5~2주

**목표**: `live/` 2,260 LOC 를 `ol-live` 로 이식, Rust 만으로 채팅 턴 완결.

- **C0. TurnRunner 실구현**: `live/turn-runner.ts` → `ol-live` 의 `TurnRunner`. 툴콜·스트리밍·취소·에러 매핑. `ol-acp::AcpRunner` 를 백엔드로 주입(D 완료 필요).
- **C1. 세션 상태머신**: `session.ts`(언어/컷/MCP/텔레메트리 바인딩) → `LiveSession` 확장. Golden live 시퀀스 재생 통과.
- **C2. WS/SSE 엔드포인트**: `ol-server` `/live`(+`/rust/live`) 가 `ol-live` 로 위임. `ws.ts`/`worker.ts` 의 동시성·백프레셔.
- **(부속)** `narrator.ts`, `flow-ws.ts` 는 F 와 경계 — narrator 는 C, flow-ws 는 F.

**완료 기준**: `golden/live` 재생으로 Node 와 동일 ServerMsg 시퀀스. ACP 에코 백엔드로 1턴 왕복.

**소유 파일**: `crates/ol-live/src/**`, `crates/ol-live/tests/**`

---

### WP-D — ACP 에이전트 (에이전트 D) · 2~3주 (최대 리스크)

**목표**: `agents/` 1,819 LOC 를 `ol-acp` 로 — session/supervisor/terminal/툴콜 수명.

- **D0. Supervisor**: `supervisor.ts` 프로세스 수명·재시작·타임아웃 상태머신.
- **D1. 세션/툴콜**: `acp-agent.ts`(핸드셰이크·turn·tool call)·`proc.ts`(stdio 런치)·`terminal-manager.ts`.
- **D2. 모델/브리지**: `models-route.ts`(모델 목록)·`mcp-config.ts`·`pi-bridge.ts`.
- **검증**: codex/claude/moltis 실제 멀티턴(툴콜 포함) Rust; Node 원본과 이벤트 시퀀스 비교.

**완료 기준**: Node 없이 codex/claude 툴콜 대화. supervisor 재시작/타임아웃 테스트 초록.

**소유 파일**: `crates/ol-acp/src/**`, `crates/ol-acp/tests/**`

---

### WP-E — Voice (에이전트 E) · 2~3주 (최대 리스크, 스파이크 선행)

**목표**: `voice/` 3,237 LOC 를 `ol-voice` 로 — VAD/STT/TTS/디바이스/체인.

- **E0. 스파이크(1주, 선결)**: `sherpa-rs`(STT) vs `ort` 직접추론 비교 → **결정 기록**. 불가 시 음성만 임시 Node 유지 결정.
- **E1. 체인/카탈로그**: 이미 이식된 `chain.ts`/카탈로그 확장 — 실패 폴백 사다리.
- **E2. STT/TTS**: `native-models.ts`/`native.ts`/`cohere.ts`/`edge` → Rust. TTS 는 초기 Edge-TTS HTTP → 이후 `ort`.
- **E3. 디바이스/VAD/파이프라인**: `device.ts`, `accel.ts`, `pcm.ts`, `addressee.ts`, 받아쓰기(`dictate/rewrite.ts`).

**완료 기준**: 마이크→STT→답변→TTS 재생 전 구간 Rust. `piper_ko_server.mjs`(Node) 대체/유지 결정 문서화.

**소유 파일**: `crates/ol-voice/src/**`, `crates/ol-voice/tests/**`

---

### WP-F — Flow & Capabilities (에이전트 F) · 2~3주

**목표**: `flow/`(800) + `capabilities/`(3,131) + `connectors/`(1,194) + `skills/`(648) 이식.

- **F0. `ol-flow` 신규 크레이트**: `flow/brain.ts`/`loop.ts`/`partial-json.ts`/`prompt.ts`/`retention.ts`, `live/flow-ws.ts` 흡수.
- **F1. `ol-cap` 신규 크레이트**: `capabilities/*`(approval/dispatch/files/find/groups/device-tools/checkpoints/edit-routes).
- **F2. connectors**: `oauth.ts`(PKCE), `manager/spawn/setup/tools` — MCP 커넥터.
- **F3. skills**: `parse/catalog/content/import/tools` — 스킬 로딩.

**완료 기준**: 기존 플로우 예제 1종 + 스킬 1종 + 커넥터 1종 Rust 동작, 골든 diff 0.

**소유 파일**: `crates/ol-flow/**`(신규), `crates/ol-cap/**`(신규) + `Cargo.toml` members 추가

---

### WP-G — Integrations (에이전트 G) · 1~1.5주

**목표**: `/cu` 흡수 + 부속 기능(reminders/telemetry/dictate/memory 노출).

- **G0. `/cu` 를 ol-server 로 흡수**: 현재 bridge(:8789 Node)→openlive-cu(Rust). Rust 서버가 직접 openlive-cu 유닉스소켓과 통신, Bearer 게이트 유지. bridge Node 제거.
- **G1. 부속**: `reminders/`(scheduler/fire/time), `telemetry/`(emit/facts/limits) 이식.
- **G2. memory 노출**: `ol-memory` 를 `/api/memory` 로 노출(`memory/notes.ts` 대체).

**완료 기준**: `/cu` 401/200 라이브 유지(브리지 없이), reminders/telemetry 골든 diff 0.

**소유 파일**: `crates/ol-server/src/**`(cu/reminders/telemetry 핸들러), `crates/ol-memory/**`

---

### WP-H — Ingress & Release (에이전트 H) · 1주 (마지막)

**목표**: Node 프로세스 제거, 단일 Rust 바이너리·ingress 단일화.

- **H0. Ingress 전환**: `~/.cloudflared/config.yml` 및 `deploy/cloudflared.config.yml` 에서 `/api/*`, `/`, `/live` 를 `ol-server` 로. `/cu` 포함. 경로 단위 A/B 후 Next:3005, agent:8790 라우트 제거.
- **H1. launchd 단일화**: `ol-server` release 바이너리 1개(`target/release/ol-server`), debug 제거. `com.openlive.bridge`/`com.openlive.web` 비활성.
- **H2. 릴리스**: `cargo build --release`, 시작시간/RSS/턴 지연 p50·p95 측정(Node 대비) → `docs/rust-migration-results.md`.

**완료 기준**: `launchctl list | grep -E 'next|agent|bridge'` = 0. 도메인 전 경로 Rust. 롤백 = 이전 ingress 복원.

**소유 파일**: `deploy/**`, `~/Library/LaunchAgents/*`(H만), `docs/**`

---

## 3. 병렬 실행 순서(간트 개요)

```
주차  1   2   3   4   5   6   7   8   9  10
A  [====]
B      [=======]
D      [============]
C            [=========]           (D 필요)
E                [spike][==========]
F                [===============]
G                          [=====]
H                                [==]
```

- **착수 즉시**: A 시작. B·D 는 A 의 `ol-core` 타입 후 병렬.
- **C** 는 D 의 `AcpRunner` 안정 후. **E** 는 자체 스파이크로 선결.
- **H** 는 B·C·E·F·G 완료 후에만(Node 제거는 마지막).

---

## 4. 공통 완료 정의(Definition of Done)

- [ ] `cargo check --workspace` 초록, 해당 크레이트 `cargo test` 초록
- [ ] 골든 diff 0 (해당 경로)
- [ ] UI 무수정(계약만 대체)
- [ ] 커밋 메시지에 이식 출처(TS 파일 경로) 명시
- [ ] 실서비스 영향 없음(Node 병행 구간) — H 이외에는 프로세스 중단 금지

---

## 5. 인계 형식(서브에이전트 → 오케스트레이터)

각 WP 종료 시 다음을 보고:
0. `pwd` 결과(WORK ROOT 확인) + 오리진 폴더(`~/openjavis` 등) 무수정 확인
1. 변경 파일 목록 + 커밋 해시
2. `cargo test -p <크레이트>` 요약
3. 골든 diff 결과(경로별 pass/fail)
4. 남은 TODO/블로커(특히 E 의 STT 결정, D 의 프로세스 관리)

> 위 형식을 지키면 오케스트레이터가 WP 를 이어붙여 `PLAN-rust-full-port.md` 의 P0~P6 를 순차 완수한다.
