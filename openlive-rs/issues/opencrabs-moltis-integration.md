# OpenCrabs · moltis → OpenJavis 통합 플랜

> 작성 2026-12-11 · 대상 `~/openjavis`, `~/openjavis_rust/openlive-rs`
> **선행 원칙:** 크레이트로 *링크*하지 않는다. 의존성이 가벼운 것만 이식하고,
> 나머지는 기존 경계(`ol-acp`, subprocess, A2A)로 붙인다.
> 이 문서의 모든 수치는 이 저장소를 직접 읽거나 이 Mac 에서 실측한 값이다.

---

## 0. 한 장 요약

| 무엇을 | 어디서 | 효과 | 비용 | 안전성 |
|---|---|---|---|---|
| TTS/STT fallback chain | OpenCrabs `channels/voice/service.rs` | 음성이 한 엔진 실패로 죽지 않음 | 낮음 | ✅ 순수 함수 |
| scope / method 권한 매핑 | OpenCrabs `remote/scopes.rs` | *누가 무엇을 할 수 있는가* 계층 신설 | 낮음 | ✅ 상수·함수 |
| 페어링 코드·토큰 | OpenCrabs `remote/pairing.rs` | 일회성·최소권한 기기 접속 | 낮음 | ✅ 독립 |
| 기기 간 연동 | OpenCrabs `remote/instance_client.rs` | **다른 기기 세션 원격 제어** (현재 전무) | 중간 | ✅ 신규 크레이트 |
| ACP `agentCapabilities` 파싱 | moltis `initialize` 응답 | 엔진 능력을 정확히 표시 | 낮음 | ✅ 현재 전부 버림 |
| 외부 전화 발신 | moltis `voice-call` (CLI) | **PSTN 실통화** | 낮음(코드) / 계정 필요 | ⚠️ 과금·법규 |

**하지 말 것 (중요)**
- OpenCrabs 본체(80MB, TUI/axum0.8)를 `ol-server` 에 링크 → 빌드·런타임 충돌
- `remote/tunnel.rs` 이식 → 고정 도메인(`openjavis.privseai.com`)과 충돌

---

## 1. 실측 기반 현황 — 무엇이 이미 있는가

통합 전에 **이미 있는 것**을 먼저 확정한다. 없는 것만 만든다.

### OpenJavis 음성 (이미 있음)

| 계층 | 보유 | 출처 |
|---|---|---|
| TTS 엔진 | **7종** — edge-tts / pocket / kokoro-native / kitten / matcha / piper / supertonic | `services/agent/src/voice/native-models.ts` |
| STT 엔진 | Cohere + sherpa 네이티브 + canary + moonshine | 동일 |
| 화자 인식 · 받아쓰기 | ✅ `voiceprint`, `dictate/` | — |
| 최속 TTS | **Edge TTS RTF 0.17** (실시간 5.7배) | 이 Mac 실측, agent 경유 |

### OpenJavis 음성 (없음) ← **여기가 OpenCrabs 로 채울 구멍**

- **엔진 fallback 없음**: `routes.ts:186` `const engine = isEngineId(profile.engine) ? profile.engine : defaultEngineId();` — 단일 선택, 실패 시 그대로 에러
- 기기 간 연동 없음
- method 단위 권한 없음 (토큰 하나가 전부 허용)

### moltis 보유 (ACP 로는 안 보임)

| 기능 | 상태 | 근거 |
|---|---|---|
| `voice-call` (Twilio/Telnyx/Plivo) | 구현됨, **꺼져 있음** | `moltis voice-call call --to +E164 --mode conversation`; `defaults.toml [phone] enabled=false` |
| `tools/list` (ACP) | **없음** | 실호출 → `-32601 Method not found` |
| `agentCapabilities` | 있음, **OpenJavis 가 버림** | `handshake()` 가 `initialize` 결과를 `?` 로 버린다 |

---

## 2. OpenCrabs → OpenJavis: 이식 항목별 효과

### 2-1. TTS/STT fallback chain ⭐ **1순위**

**출처** `src/channels/voice/service.rs` — `resolve_tts_fallback_chain()`, `resolve_stt_fallback_chain()`
(+ 테스트: `tts_fallback_chain_test.rs`, `stt_fallback_chain_test.rs`)

**규칙 (테스트에서 확인)**
1. 사용자가 지정한 순서를 그대로 존중한다
2. primary 는 자기 자신의 fallback 에서 제외한다
3. 지정이 비면 기본 우선순위를 쓴다

**왜 필요한가 (실효)**

Edge TTS 는 **Microsoft Edge 읽기 기능의 비공식 엔드포인트**다. 언제든 끊길 수 있는데
지금 구조에서는 끊기면 **음성이 완전히 죽는다.** 다음 사다리면 살아남는다:

```
edge-tts (RTF 0.17, 네트워크)  ← 1순위
  └─ 실패 → libra maya (RTF 4.9, 로컬, Maya 음색)
       └─ 실패 → piper-ko (로컬)
```

**이식 형태** — `services/agent/src/voice/chain.ts` (순수 함수, 의존성 0)
```ts
export function resolveTtsChain(primary: string, preferred: string[], available: string[]): string[]
```

**효과**
- 음성 가용성: 단일 실패점 → 3중 사다리
- 비용: 0 (코드만)
- 위험: 낮음 — 기존 `engine` 선택 경로 옆에 추가

---

### 2-2. scope / method 권한 매핑 ⭐ **보안 기반**

**출처** `src/remote/scopes.rs`

```rust
a2a:read    — 호스트에 아무것도 쓰지 않는 조회
a2a:send    — 대화를 진행시키는 것
a2a:manage  — 호스트 상태를 바꾸는 것
```

**판단 근거 (원본 주석 `#3322`)**
> "voice/transcribe" | "voice/speak" 는 MANAGE 다. take 는 이 호스트의 attachment store 에 남고,
> 말한 답장은 이 호스트의 row 에 clip 을 붙인다. **호스트가 peer 를 위해 하는 서비스이지,
> peer 가 대신 쓰는 것이 아니다.**

**OpenJavis 적용안** — `crates/ol-peer/src/scope.rs`
```rust
ol:read   — session/list, transcript, facts, agents/list, providers/list, voice/engines
ol:send   — message/send, message/stream, session/cancel
ol:manage — session/create, delete, voice/transcribe, voice/speak,
            remote/start, remote/stop, phone/call, config/set
```

**OpenJavis 고유 추가: `phone/call` → 반드시 `ol:manage`**
과금이 발생하고 외부(제3자 번호)로 부작용이 나간다. OpenCrabs 에는 없는 항목이다.

**효과**
- 지금 없는 **권한 계층**이 생긴다
- 전화·음성·원격제어를 같은 규칙으로 통제
- 비용: 낮음 (상수 + match 함수)

---

### 2-3. 페어링 (`olpair_`)

**출처** `src/remote/pairing.rs` — 정책 상수를 그대로 채용

| 파라미터 | OpenCrabs | OpenJavis 적용 |
|---|---|---|
| 코드 길이 | 8 | 8 |
| 코드 TTL | 300s | 300s |
| 토큰 TTL | 30일 | 30일 |
| 게스트 TTL | 3600s | 3600s (**손님 기기 임시 접속** — 새 가치) |
| 실패 한도 / 락아웃 | 10회 / 900s | 동일 |
| 접두사 | `ocpair_` | **`olpair_`** |

**핵심 규칙 (원본 주석)**: *"Scopes only ever narrow"* — manage 토큰으로 페어링해도
read 전용 하위 토큰만 발급 가능. 반대는 불가.

**효과**
- 현재 `OPENLIVE_SECRET` 하나(전부 허용) → **최소권한·만료·락아웃**
- 기기별 토큰 → 유출 시 **그 기기만** 회수

---

### 2-4. 기기 간 연동 (instance client) — **가장 큰 공백**

**출처** `src/remote/instance_client.rs`, `instance_store.rs`
GUI 대응: `dashboard_instances.rs`, `instance_strip.rs`

**원본 타임아웃 (그대로 채용 권장)**
```
PROBE   2s    — 살아있나
CALL    8s    — 일반 RPC
UPLOAD  120s  — 파일/오디오
```

**원본 설계 의도** (`dashboard_instances.rs`)
> "rail 은 **이** crab 의 세션을 나열하고, strip 은 그 crab 이 **어느 것인지** 결정한다"

**OpenJavis 대응**
```
OpenJavis A(데스크탑)                  OpenJavis B(노트북/모바일)
  ol-server :8899                        ol-server :8899
  ol-peer ── 페어링 토큰 ──────────────→  ol:read/send/manage
         ←── session/list, transcript, message/send
```

**효과**
- **지금 전무한 기능**: 다른 기기의 세션을 보고 이어간다
- `ol-live` 단일 세션 → **여러 기기에서 같은 대화**
- 비용: 중간 (신규 크레이트 `ol-peer`, 의존성 `reqwest`+`serde_json` 뿐)

**안전성**: ✅ 새 크레이트라 `ol-server`(axum 0.7 / tower-http 0.5)와 **충돌 없음**.
`native/openlive-cu`·`tools/agentring` 처럼 exclude 할 필요도 없다.

---

### 2-5. 이식하지 **않는** 것

| 대상 | 이유 |
|---|---|
| OpenCrabs 본체 (TUI, 채널 SDK, axum 0.8) | 80MB, 실행모델 충돌(프로필당 하나), 빌드 오염 |
| `remote/tunnel.rs` | OpenJavis 는 이미 **고정 도메인** Named Tunnel. quick tunnel 과 충돌 |
| A2A `message/send` 메서드 그대로 | OpenJavis `ol-live` 는 자체 `ClientMsg`. **어댑터 필요** |

---

## 3. moltis → OpenJavis: 이식 항목

### 3-1. ACP `agentCapabilities` 파싱 ⭐ **즉효**

**현재 손실** — `crates/ol-acp/src/lib.rs:372`
```rust
pub async fn handshake(&mut self, cwd: &str) -> std::io::Result<String> {
    self.call("initialize", json!({"protocolVersion":1,"clientCapabilities":{}}), |_| {}).await?;
    //                                                                        ^^^^^^ 응답 버림
```

moltis 가 실제로 주는 값 (**실호출**):
```json
"agentCapabilities": {
  "loadSession": true,
  "promptCapabilities": { "image": false, "audio": false, "embeddedContext": false },
  "mcpCapabilities":    { "http": false, "sse": false },
  "sessionCapabilities": {}
},
"authMethods": [],
"agentInfo": { "name": "moltis", "title": "Moltis", "version": "20261023.01" }
```

**가져올 필드와 효과**

| 필드 | 값 | 효과 |
|---|---|---|
| `promptCapabilities.audio` | **false** | **moltis 에 ACP 로 오디오를 보낼 수 없다**는 판정 → 설계 오류 예방 |
| `authMethods` | `[]` | 인증 불필요 판정. codex/claude 가 채우면 `authenticate` 선행 |
| `agentInfo.version` | `20261023.01` | UI 에 실제 버전 표시(현재 `"Moltis"` 하드코딩) |
| `loadSession` | true | 세션 재개 가능 → `session/new` 만 쓰는 지금 구조 개선 |
| `sessionCapabilities` | `{}` | 세션관리 미구현 신호 (`tools/list` -32601 과 일치) |
| `protocolVersion` | 1 | **검증 추가** — 2가 오면 조용히 깨지는 것 방지 |

**구현** — `InitializeResult` 구조체 3개 추가 + `handshake()` 반환형 변경
```rust
pub async fn handshake(&mut self, cwd: &str) -> io::Result<(String, InitializeResult)>
```

**효과**
- UI: `Moltis v20261023.01 · ACP/1 · audio ✗`
- 음성 경로 설계가 근거를 갖게 됨 (ACP 아닌 voice-call 로)

---

### 3-2. 외부 전화 (`moltis voice-call`)

**확인된 사실**
```
moltis voice-call call --to +82... --mode conversation|call
moltis voice-call init | status | end
defaults.toml: [phone] enabled=false, [phone.twilio|telnyx|plivo]
```

**ACP 로는 불가** (`tools/list` -32601, `audio:false`). ⇒ **subprocess 경로만.**

OpenJavis 는 이미 `ol-remote` 가 Slipstream 을 **프로세스로 관리(링크 안 함)** 한다.
**같은 패턴**으로 붙인다.

```
OpenJavis 음성 명령
  → ol-peer (ol:manage 필요)
  → subprocess: moltis voice-call call --to +E164 --mode conversation
  → Twilio/Telnyx/Plivo → 실제 전화
```

**효과**
- **PSTN 실통화** — OpenCrabs 에도 없는 기능
- 다중 턴 대화(`--mode conversation`), 수신(`inbound_policy`)

**비용 / 전제**
- 코드: 낮음 (라우트 + subprocess)
- **Twilio/Telnyx/Plivo 계정·번호·크레딧 필요** (한국 번호는 규제 지역, 별도 신청)
- `max_duration_secs`(기본 3600) 제한 필수 — 무한통화 방지
- **법규**: 녹음·AI 발신은 한국 통신비밀보호법 대상. 운영자 책임
- `inbound_policy = "allowlist"` 권장

---

## 4. 구현 순서 (효과 큰 것부터, 의존성 순)

| # | 작업 | 출처 | 산출물 | 비용 | 선행 |
|---|---|---|---|---|---|
| **1** | TTS/STT fallback chain | OpenCrabs `voice/service.rs` | `voice/chain.ts` + `routes.ts` 연결 | 낮음 | — |
| **2** | ACP `agentCapabilities` 파싱 | moltis `initialize` | `ol-acp` 구조체 + UI 표시 | 낮음 | — |
| **3** | `ol-peer/scope.rs` | OpenCrabs `scopes.rs` | 메서드→권한 매핑 | 낮음 | — |
| **4** | `ol-peer/pairing.rs` | OpenCrabs `pairing.rs` | `olpair_` 코드·토큰 | 낮음 | 3 |
| **5** | `ol-peer/store.rs` | OpenCrabs `instance_store.rs` | `instances.json` | 낮음 | 4 |
| **6** | `ol-peer/client.rs` | OpenCrabs `instance_client.rs` | probe/call/send | 중간 | 3·4·5 |
| **7** | `/rust/api/peer/*` 라우트 | — | 올서버 노출 | 중간 | 6 |
| **8** | UI 기기 스트립 | `instance_strip.rs` | `Rust backend` 탭 확장 | 중간 | 7 |
| **9** | `phone/call` subprocess | moltis `voice-call` | 라우트 + UI | 낮음 | 3·계정 |

**1·2번을 먼저 하는 이유**: 각각 반나절 이내, 기존 동작을 깨지 않고, 즉시 이득(음성 가용성·정확한 상태표시)이 있다.

---

## 5. 검증 방법 (각 단계)

```bash
# 1. fallback chain
#    Edge TTS 서버를 내리고 → libra maya 로 자동 전환되는지
curl -X POST localhost:8790/voice/tts -d '{"engine":"edge-tts-ko","text":"테스트"}'
#    edge-tts 서버 stop 후 같은 요청이 libra 결과를 내야 한다

# 2. agentCapabilities
curl -X POST localhost:8899/rust/api/acp/probe -d '{"engine":"moltis"}'
#    응답에 agentInfo.version, promptCapabilities.audio 가 실려야 한다

# 3~8. peer
curl -X POST localhost:8899/rust/api/peer/pair -d '{}'        # 코드 발급
curl -H 'authorization: Bearer olpair_...' localhost:8899/rust/api/peer/sessions
#    ol:read 토큰으로 session/create 호출 시 403 이어야 한다 (좁히기 검증)
```

---

## 6. 위험과 완화

| 위험 | 완화 |
|---|---|
| Edge TTS 차단 | 1번(fallback chain)으로 흡수 — **그래서 1번이 먼저다** |
| `olpair_` 토큰 유출 (30일) | `host_id` 바인딩 + 기기별 revoke |
| peer 권한 오남용 | `scope_for_method` 에 없는 메서드는 **거부**(default `None`) |
| 전화 과금 폭주 | `max_duration_secs`, `ol:manage` 요구, allowlist |
| A2A 메서드명 혼동 | `ol-peer` 에 **어댑터 계층**을 두고 `ol-live` `ClientMsg` 로 변환 |
| OpenCrabs 본체 링크 유혹 | 이 문서 0장 "하지 말 것" — **신규 크레이트만** |

---

## 7. 기대 효과 총괄

| 항목 | 지금 | 통합 후 |
|---|---|
| 음성 엔진 실패 시 | **음성 전면 중단** | 3중 사다리로 계속 |
| 기기 간 대화 이어가기 | 불가 | 가능 (`ol-peer`) |
| 권한 | 토큰 하나 = 전부 허용 | read/send/manage 3단계 |
| 기기 접속 | 고정 시크릿 | `olpair_` + TTL + 락아웃 |
| 엔진 능력 표시 | 하드코딩 | `agentInfo` + `audio ✗` 실값 |
| **외부 전화** | **없음** | **Twilio/Telnyx/Plivo** |
| 메모리·채널(OpenCrabs 본체) | 없음 | A2A 브리지로 **연결만** (링크 아님) |

---

## 8. 미해결 / 확인 필요

- [ ] Twilio/Telnyx/Plivo 중 무엇으로 전화를 붙일지, 한국 번호 발급 가능 여부
- [ ] OpenCrabs A2A 메서드 ↔ `ol-live` `ClientMsg` 어댑터 매핑표 (별도 문서)
- [ ] 로컬 STT(whisper.cpp) 를 OpenCrabs 에서 가져올지, 현재 sherpa/canary 로 충분한지
- [ ] `voice/routes.ts` 인증 강화 — peer 경유 시 `ol:manage` 강제 필요
- [ ] 메모리(OpenCrabs 0.917) 를 `session/facts` 로 노출할지 여부
