# ol-core 계약 (Phase 0) — E1 소유

> 4개 에이전트가 **동시에** 의존하는 유일한 surface. 이 문서와 `src/lib.rs` 의
> 트레이트/구조체는 **E1 만 수정**한다.

## 1. 동결된 것 (freeze)

| 항목 | 위치 | 소유 | 비고 |
|---|---|---|---|
| `FlowEvent` | `ol-core` | E1 | variant 추가 = 계약 변경 |
| `TurnRunner` | `ol-core` | E1 | `run()` 동기, `finish()` async |
| `AgentProvider` | `ol-core` | E1 | `list_models()` 는 느릴 수 있음 |
| `VoiceEngineProvider` | `ol-core` | E1 | `synthesize/transcribe` 는 **한 엔진만** |
| `VoiceFamily`/`VoiceVariant` | `ol-core` | E1 | `golden/api/voice_engines.json` |
| `MemoryStats`/`SkillList`/`ConnectorList`/`AgentModel` | `ol-core` | E1 | golden 실측 |
| `golden/api/*.json` | 루트 | E1 | 재캡처 스크립트도 E1 |
| `ol-core/tests/golden_diff.rs` | `ol-core` | E1 | 계약 위반 시 CI 실패 |

## 2. 각 에이전트가 구현할 것

### E2 — Server & Integrations (`ol-server`, `ol-remote`, `deploy/**`)
- `Box<dyn AgentProvider>` / `Box<dyn VoiceEngineProvider>` 를 **조립**한다(E3/E4 것을 받아).
- 라우트 응답은 `golden/api/*.json` 과 **키 이름·타입이 같아야** 한다.
- `deploy/**`(ingress/launchd, Node 제거)는 **마지막**.

### E3 — Agents & Live (`ol-acp`, `ol-live`, `ol-memory`)
- `TurnRunner` 구현 → `AgentProvider::turn_runner()` 로 반환.
- `FlowEvent` 를 발생 순서대로 `emit` (순서 보장은 구현 책임).
- **주의:** 서버 이벤트 루프 안에서 `block_on` 금지 → 전용 스레드+런타임.

### E4 — Voice & Capabilities (`ol-voice`, `ol-flow`, `ol-cap`)
- `VoiceEngineProvider` 구현. 엔진 선택은 `ol_voice::resolve_tts_chain`(순수) 사용.
- 카탈로그 응답은 `VoiceFamily[]` 형태.
- 루트 `Cargo.toml` 수정은 **E4 단독** (workspace member 추가 시).

## 3. 501 스텁 규칙

E2/E3/E4 가 서로 기다리지 않도록, 미구현 라우트는 **501 + 계약 JSON** 을 반환한다:

```json
{ "error": "not_implemented", "contract": "VoiceFamily[]", "owner": "E4", "golden": "golden/api/voice_engines.json" }
```

- `golden_diff.rs` 는 501 을 **실패로 보지 않는다**(P0 기간 허용).
- 최종 통합 시 501 이 하나라도 남으면 CI 실패로 바꾼다(`PENDING_ALLOWED=false`).

## 4. 검증

```bash
node scripts/capture-golden.mjs   # Node :8790 재캡처 (E1)
cargo test -p ol-core             # 계약 타입 + golden 대조
```

## 5. 변경 절차

1. 계약 변경이 필요하면 **E1 에 요청**한다(다른 에이전트가 직접 고치지 않는다).
2. E1 이 `ol-core` + `golden` + `golden_diff.rs` 를 **한 커밋**으로 바꾼다.
3. 변경 후 4개 에이전트가 리베이스한다.
