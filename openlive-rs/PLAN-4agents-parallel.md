# openjavis Rust 전면 포팅 — 4 에이전트 동시 병렬 계획

> 작성 2026-12-12 · 상위: `PLAN-rust-full-port.md`, `PLAN-subagent-tasks.md`
> 진본 WORK ROOT: `/Users/brianyeon/openjavis_rust/openlive-rs` (branch `rust`)
> **4개 에이전트가 동시에 편집**한다. 충돌을 막기 위해 **파일 소유권을 크레이트/디렉터리 단위로 배타 분할**했다.
> 오리진(Node `~/openjavis` 등)은 **읽기 전용**. §WORK ROOT/오리진 규칙은 `PLAN-subagent-tasks.md` §0-1/§0-2 를 그대로 따른다.

---

## 1. 4 에이전트 (배타 소유)

| 에이전트 | 이름 | 소유(편집 허용) | 절대 건드리지 말 것 |
|---|---|---|---|
| **E1** | **Core & Contract** | `crates/ol-core/**`, `golden/**`, `scripts/capture-golden.mjs`, `crates/ol-server/tests/golden_diff.rs` | 다른 크레이트 src |
| **E2** | **Server & Integrations** | `crates/ol-server/**`(tests 제외), `crates/ol-remote/**`, `deploy/**` | `ol-core`, 다른 크레이트 src |
| **E3** | **Agents & Live** | `crates/ol-acp/**`, `crates/ol-live/**`, `crates/ol-memory/**` | `ol-server`, `ol-voice`, `ol-core`(타입은 E1 만) |
| **E4** | **Voice & Capabilities** | `crates/ol-voice/**`, `crates/ol-flow/**`(신규), `crates/ol-cap/**`(신규) | `ol-acp`, `ol-live`, `ol-server`, `ol-core` |

> **새 크레이트 등록은 각자 자기 것만**: E4 는 `ol-flow`,`ol-cap` 만 `Cargo.toml` members 에 추가. `Cargo.toml`(루트)·`Cargo.lock` 은 **공용** → 아래 §4 규칙으로 조율.

---

## 2. 동시성 설계 — 충돌을 없애는 3원칙

1. **크레이트 = 파일 경계**. 4명의 src 디렉터리가 서로 겹치지 않는다. 같은 파일을 두 에이전트가 열 일이 구조적으로 없다.
2. **공유 계약은 E1 단독 소유**. 모든 데이터 타입(`ol-core`)·`golden` 은 E1 만 바꾼다. 다른 에이전트는 **읽기만**. → 타입 드리프트 차단.
3. **공유 파일은 "선착 커밋 + 짧은 락"**: `Cargo.toml`(루트), `Cargo.lock`, `deploy/cloudflared.config.yml` 는 동시 편집 시 rebase 후 즉시 푸시(아래 §4).

### 크레이트 의존 방향(단방향, 순환 금지)
```
ol-core  (E1)
   ↑
ol-acp, ol-live, ol-memory (E3)      ol-voice, ol-flow, ol-cap (E4)
   ↑                                        ↑
        ol-server (E2)  ── 이들 모두를 조립
```
- E3/E4 는 `ol-core` 에만 의존. E2(`ol-server`)가 E3/E4 를 조립. **E2 → E3/E4 단방향**, 역방향 import 금지.

---

## 3. Phase 0 — 부트스트랩 (동시 시작 전, E1 단독, 반나절)

병렬 착수를 위해 **인터페이스 골격만 먼저** 고정한다. 구현은 각자.

- [ ] `ol-core`: 모든 route/WS 요청·응답 struct 스텁 + `golden/api/*.json` 34종 캡처. (계약 동결)
- [ ] `ol-live`: `TurnRunner` 트레이트 확정(이미 존재) + `SseEvent`/`ServerMsg` 재확인.
- [ ] `ol-acp`: `pub trait EngineProvider` 골격(아래) + `AcpRunner: TurnRunner` 시그니처.
- [ ] `ol-voice`: `pub trait VoiceEngine` 골격(VAD/STT/TTS 분리).
- [ ] `ol-flow`,`ol-cap`: 빈 크레이트 + `Cargo.toml` members 등록(E4).
- [ ] `ol-server`: 라우터에 `/api/*`·`/live`·`/cu` **빈 핸들러(501)** 등록.

**Phase 0 종료 게이트**: `cargo check --workspace` 초록 + `golden_diff` 하네스 컴파일. 이 시점 이후 4 에이전트 동시 착수.

> 공유 트레이트(계약, E1 이 정의·고정):
> ```rust
> // ol-live
> pub trait TurnRunner: Send + Sync { fn run(&self, text:&str, turn:u64, emit:&mut dyn FnMut(SseEvent)) -> Option<String>; }
> // ol-acp (E3 구현)
> pub trait EngineProvider: Send + Sync { fn engines(&self) -> Vec<AgentInfo>; fn runner(&self, engine:&str, cwd:&str) -> Box<dyn TurnRunner>; }
> // ol-voice (E4 구현)
> pub trait VoiceEngine: Send + Sync { fn transcribe(&self, pcm:&[i16]) -> Result<String>; fn synthesize(&self, text:&str) -> Result<Vec<i16>>; }
> ```

---

## 4. 공유 파일 조율 규칙 (Cargo.toml / Cargo.lock / deploy)

- **루트 `Cargo.toml`**: members 추가는 E4 만(`ol-flow`,`ol-cap`). 다른 에이전트는 의존성 추가 시 **`crates/<자기>/Cargo.toml` 의 `workspace = true` 참조**를 우선 사용, 루트 공용 의존성 추가가 필요하면 E1 에 요청.
- **`Cargo.lock`**: 동시 변경 시 `git pull --rebase` 후 `cargo check` 가 재생성. 충돌나면 **lock 은 버리고 재생성**(`git checkout --theirs Cargo.lock && cargo check`).
- **`deploy/**`**: **E2 단독 소유**(E4 의 `ol-flow` 배포도 E2 에 요청). 동시 수정 금지.
- **커밋 단위**: 각자 자기 크레이트만 스테이징(`git add crates/ol-X`) → 충돌면 즉시 rebase. `git add -A` 금지.

---

## 5. 4-에이전트 작업 패키지 (동시 실행)

### E1 — Core & Contract (병렬 내내 상시)
- WP1.1 golden 34종 캡처(`scripts/capture-golden.mjs`) + `golden_diff.rs` 하네스
- WP1.2 `ol-core` 전 타입 확정(route/WS/settings/providers/agents/voice/flow)
- WP1.3 공유 트레이트(`TurnRunner`/`EngineProvider`/`VoiceEngine`) 시그니처 동결·문서화
- WP1.4 (지원) 다른 에이전트의 골든 diff 실패 triage
- **DoD**: `golden_diff` 초록, 타입 변경 시 전원 재컴파일 통과

### E2 — Server & Integrations
- WP2.1 정적 서빙(`ServeDir` + SPA fallback) — `apps/web` 산출물
- WP2.2 `/api/*` 단순 라우트 이양(providers/settings/agents/models/voice/engines/health/ui-state/history)
- WP2.3 `/cu` 흡수(브리지 대신 openlive-cu 유닉스소켓 직접) + reminders/telemetry 핸들러
- WP2.4 ingress 전환·launchd 단일화(`deploy/**`) — **마지막 단계**, 다른 3명 완료 후
- **DoD**: `/`·`/api/*`·`/cu` 골든 diff 0, Node 병행 구간엔 프록시 유지

### E3 — Agents & Live
- WP3.1 `ol-acp`: supervisor/proc/terminal-manager/session(툴콜) 이식
- WP3.2 `ol-live`: `turn-runner` 실구현(`AcpRunner` 주입)·세션 상태머신·narrator
- WP3.3 `ol-memory`: 턴 간 기억 주입/기록 배선(ACP 선택)
- **DoD**: `golden/live` 재생으로 Node 동일 ServerMsg 시퀀스, codex/claude 툴콜 대화

### E4 — Voice & Capabilities
- WP4.0 **스파이크(선결)**: `sherpa-rs` vs `ort`(STT) 결정 기록
- WP4.1 `ol-voice`: VAD/STT/TTS 체인·디바이스·받아쓰기(`dictate`)
- WP4.2 `ol-flow`(신규): `flow/*` + `live/flow-ws.ts` 엔진
- WP4.3 `ol-cap`(신규): `capabilities/*`+`connectors/*`+`skills/*`
- **DoD**: 마이크→STT→TTS Rust, 플로우/스킬/커넥터 1종씩 동작, 골든 diff 0

#### WP4.4 — 실 엔진 최종 연동 (E4 후속, "마지막 조각")

**목표**: `sherpa` feature 로 `POST /voice/tts`·`POST /voice/stt` 가 **501 → 실제 200(오디오/텍스트)**.

현재 상태(실측, `crates/ol-voice/src/engine.rs`, `crates/ol-server/src/routes_voice.rs`):
- 백엔드 골격 존재: `SherpaTts::from_env()`(VITS), `SherpaStt::from_env()`(Whisper), WAV `encode/decode` roundtrip 통과(feature `sherpa`, 38 tests).
- `VoiceEngine::synthesize/transcribe` 가 `sherpa_tts/sherpa_stt` 로 위임하는 경로 있음(모델 있으면 실 오디오).
- 그런데 **ol-server 는 sherpa feature 없이 빌드**되고(기본 `default=[]`), `routes_voice.rs` 의 `/voice/tts`·`/stt` 는 여전히 `engine_unimplemented` 501.

작업:
1. **모델 준비**: Whisper(encoder/decoder/tokens)·VITS(model/tokens/lexicon/dict/data)·Silero VAD 모델을 런타임 경로로 배치. 환경변수 계약 문서화(`SHERPA_TTS_*`, `SHERPA_STT_*`) — 이미 `from_env` 가 소비.
2. **ol-server 배선**: `routes_voice.rs` 의 `/voice/tts`(JSON→WAV bytes) · `/voice/stt`(PCM→text) 가 `VoiceEngineProvider::synthesize/transcribe` 를 호출해 **200 + `Content-Type: audio/wav`**(tts) / `{text}`(stt) 반환. `engine_unimplemented` 분기는 모델 부재 시에만 남김.
3. **빌드 프로파일**: 서버 릴리스에서 `--features sherpa` 활성 경로 정리(워크스페이스 기본은 off 유지 → opt-in). `deploy/` 에 활성 방법 기록.
4. **검증**: 실서버에서 tts 유효요청 200 + WAV 매직(`RIFF`) 확인, stt WAV 업로드 200 + 텍스트. 모델 없을 때 501(자기설명) 회귀 유지.
5. **골든**: tts/stt 는 비결정적(오디오 바이트/전사)이므로 **형식만** 골든화(`RIFF` 헤더, `text` 필드 존재) — E1 과 협의.

**DoD**: sherpa 모델이 있는 환경에서 `/voice/tts` 200(`audio/wav`), `/voice/stt` 200(`{text}`), 모델 없으면 501. `cargo test -p ol-voice --features sherpa` 38, `cargo test -p ol-server` 초록.

**소유**: E4(`ol-voice` 실엔진) + E2(`ol-server` 라우트/빌드, 위임 호출). 경계: `engine.rs` 는 E4, `routes_voice.rs` 는 E2. **게이트 무관**(모델 없으면 501 유지 → Node 노출 위험 없음).

---

## 6. 병렬 실행 타임라인

```
주차     1     2     3     4     5     6     7     8
Phase0  [E1]
E1 Core [================= 상시(골든/타입/triage) =================]
E2 Srv        [정적+API+cu]..................[ingress/launchd=마지막]
E3 Agnt/Live       [acp/live/memory ==========================]
E4 Voice/Cap       [spike][voice/flow/cap ====================]
```

- **모두 Phase 0 직후 동시 착수**. E2 의 ingress/launchd(WP2.4)는 **E3·E4·E2 나머지 완료 후**에만(Node 제거는 마지막).
- 상시 상호검증: E1 이 골든 diff 로 3명의 산출을 계속 검문.

### 6-1. 501 해제 게이트 (PENDING_ALLOWED)

P0 기간에는 미구현 라우트가 `501 {error:"not_implemented", contract, owner, golden}` 을 반환하고,
`golden_diff` 는 이를 **실패로 보지 않는다**. 이 유예는 **명시적으로 닫아야** 한다.

| 단계 | 시점 | `PENDING_ALLOWED` | 확인 방법 |
|---|---|---|---|
| P0 | E1 Phase 0 | `true` | `golden.json("...").status == 501` 허용 |
| P1 | 각 WP 착수 | `true` | 계속 허용 |
| **P2 (게이트)** | **주 6 말 — 모든 WP 완료 보고 후, E2 의 WP2.4(ingress/launchd) 착수 직전** | **`false`** | `cargo test -p ol-core --test golden_diff` 가 501 을 **실패**로 보고 |
| P3 | Node 제거 | `false` (유지) | 501 이 하나라도 있으면 CI red |

**왜 주 6 인가:** Node 제거(WP2.4)는 "Rust 가 모든 라우트를 실제로 대답한다"는 전제 위에서만 가능하다.
501 이 남은 채로 ingress 를 바꾸면 **그 라우트가 사용자에게 502/501 로 노출**된다.
따라서 **501 → 0 을 확인한 뒤에만** Node 를 내린다. 되돌리기 비용이 비대칭이다.

**게이트 체크리스트 (E1 이 수행, 주 6)**
1. `cargo test -p ol-core --test golden_diff` — 501 0건
2. `node scripts/capture-golden.mjs` 로 **현재 Node 응답 재캡처** → Rust 와 대조(스냅샷이 낡았을 수 있음)
3. `grep -rn "not_implemented" crates/ol-server/src` — 0건
4. 위 3개 통과 시 `PENDING_ALLOWED=false` 커밋 → **이 커밋이 WP2.4 착수 허가**

> **규율:** 게이트를 통과하지 않고 WP2.4 를 시작하면, 이후 실패는 "기존 기능 회귀"로
> 판정되어 원인 추적이 불가능해진다. 반드시 순서를 지킨다.

---

## 7. 동시 작업 안전 규칙 (요약)

1. 자기 소유 경로만 `git add`(`crates/ol-X`, 자기 tests). `git add -A`/`git commit -a` 금지.
2. 공유 파일(`Cargo.toml` 루트·`Cargo.lock`·`deploy`)은 §4 규칙. `deploy` 는 E2 전담.
3. `ol-core` 타입이 필요하면 **E1 에게 요청**(직접 수정 금지). E1 이 바꾸면 전원 `cargo check` 로 반영.
4. 각 WP 종료 보고: `pwd`(WORK ROOT 확인) + 오리진 무수정 + 커밋 해시 + `cargo test -p <크레이트>` + 골든 diff 결과.
5. 실서비스 프로세스 중단·삭제는 **E2 의 WP2.4 에서만**, 작업 폴더 바이너리로만.

---

## 8. 충돌 시 중재 (오케스트레이터)

- 파일 소유 위반 → 되돌리고 소유자에게 반환.
- `ol-core` 타입 분쟁 → E1 결정(최종).
- `Cargo.lock` 분쟁 → 재생성으로 해소.
- 순서 문제(E2 가 E3 미완 기능을 조립) → E2 는 501/프록시로 임시 유지, E3 완료 후 스위치.
