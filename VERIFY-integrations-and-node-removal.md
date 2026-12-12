# 재검증: omniroute · moltis · slipstream 통합 / Node 에이전트 제거 준비

> 확인일: 2026-12-09 · `~/openjavis`(웹+Node에이전트) · `~/openjavis_rust/openlive-rs`(Rust)

---

## 1. 통합 재검증 — **"완벽하게"는 아니다 (3개 중 1개)**

| 통합 | 코드 등록 | 실제 구동 | 판정 |
|---|---|---|---|
| **Slipstream** | ✅ `crates/ol-remote`, `/api/remote/{state,info,start,stop,join,leave}`, UI 폼 | ✅ **실측**: host 기동·비밀번호 발급·GUI 창·종료 감지 | **완전** ✅ |
| **moltis** | ✅ `crates/ol-acp` (ACP 프로토콜, 실제 출력으로 테스트) | ⚠️ **`OJ_ACP=1`일 때만** 실물, 기본은 Echo | **부분** |
| **omniroute** | ✅ `packages/harness/src/registry.ts` 등록만 | ❌ **`:20128` 응답 없음** | **등록만** ❌ |

### 1-1. Slipstream — 완전
- 바이너리: `~/.openjavis/bin/Slipstream.app/.../slipstream`
- MIT 준수: `Command::new(bin)` — 프로세스 실행만, 링크 없음
- 검증: `start` → `slipstream host`(PID), `join(mode=gui)` → GUI 창에 입력값 그대로

### 1-2. moltis — 부분
```rust
// crates/ol-acp/src/lib.rs — 주석이 실제 moltis --echo 출력이라고 명시
"agentInfo":{"name":"moltis","title":"Moltis","version":"20261023.01"}
```
```rust
// crates/ol-server/src/main.rs:197 — 기본은 Echo
// OJ_ACP=1 이면 실제 moltis 로 턴, 아니면 계약 검증용 Echo
```
- **TOFU**: 실제 `agentInfo.version` 이 바뀌면 채널이 닫힌다(의도된 감시)
- 라이선스: **MIT** (moltis.org, 바이너리 문자열 확인 → `NOTICE` 커밋 `e31bb46`)

### 1-3. omniroute — 등록만 (실패)
```ts
// packages/harness/src/registry.ts:146
baseURL: "http://127.0.0.1:20128/v1",
envKeys: ["OMNIROUTE_API_KEY"],
```
- **게이트웨이 미설치·미기동**: `lsof -iTCP:20128` 결과 없음, `/v1/models` 무응답
- Rust 코드에는 **`omniroute` 문자열 0건** → Rust 경로에서 이 프로바이더를 쓰면 **반드시 실패**
- **필요 조치**: `omniroute-rs` 설치/기동 (§3)

---

## 2. Node 에이전트 제거 준비 — **지금 제거 불가**

### 2-1. 규모 비교 (실측)

| | 라우트 수 |
|---|---|
| Node 에이전트 (`services/agent/src`) | **85** |
| Rust `ol-server` | **19** |
| **Rust 커버율** | **약 22%** |

### 2-2. Rust 가 갖고 있는 것 (19)
```
/api/settings  /api/agents  /api/providers  /api/voice/engines  /api/flow/config
/api/remote/{state,info,start,stop,join,leave}
route("/health") route("/live") route("/agents") route("/flow/config")
route("/providers") route("/settings") route("/voice/engines") route("/chats/x")
```

### 2-3. Rust 에 **없는** Node 영역 (제거 시 손실)

| 영역 | 예 | Rust |
|---|---|---|
| `/profiles` | 목록·저장·편집(5) | ❌ |
| 세션 턴 | `/:id`, `/:id/undo`, `/:id/tools/*`(9) | ❌ |
| 음성 | `/stt`, `/tts`, `/voiceprint`, `/engines/*`(상세) | ⚠️ `/voice/engines`만 |
| 성능 | `/perf`, `/perf/engines/:id`(3) | ❌ |
| 커넥터 | `/:id/oauth/start`, `/:id/consent`, `/:id/tools/*`(8+) | ❌ |
| 스킬 | `/skill/*`(2) | ❌ |
| 권한 | `/permissions/*`(2) | ❌ |
| Exa | `/exa-key` | ❌ |
| 메모리/리마인더/애드레시 | `/addressee/*`(3) | ❌ |
| 모델 관리 | `/model`, `/models`, `/model/download`, `/warm` | ❌ |
| 잡동사니 | `/import`, `/on-demand`, `/note/:id`, `/sessions`, `/status`, `/stop`, `/reveal`, `/rewrite` | ❌ |

### 2-4. 결론
**Node 에이전트는 지금 제거할 수 없다.** Rust 는 *설정·프로바이더·원격* 만 담당한다.
제거하려면 **2-3 의 영역을 Rust 로 이식하는 별도 작업**이 선행되어야 한다.

### 2-5. 이번에 확인된 Node 의 실제 가치
- **OpenVoice/Piper TTS, Cohere 로컬 STT** 는 Rust 에 없다
- 프로파일·커넥터 OAuth·스킬·권한은 Node 에만 있다

---

## 3. 다음 단계 (우선순위)

| 순위 | 작업 | 이유 |
|---|---|---|
| 1 | `omniroute-rs` 설치·기동 후 `/v1/models` 왕복 검증 | 유일하게 **실패 상태**인 통합 |
| 2 | `OJ_ACP=1` 로 moltis 실물 턴 1회 검증 | "부분" → "완전" |
| 3 | Rust 에 `/api/profiles`·`/api/stt`·`/api/tts` 이식 | Node 제거의 선행 조건 |
| 4 | 웹의 `AGENT_PORT` 를 **Rust(8899) 기본값**으로 | 이미 적용(`dev.mjs`) |
| 5 | Node 에이전트 **동시 운영** 유지 (점진적 strangler) | 한 번에 끄면 기능 손실 |

> **strangler 권장**: 지금처럼 **두 서버를 함께 띄우고 웹이 유일한 포트를 보게** 두되,
> 이식이 끝난 영역만 Rust 로 옮긴 뒤 마지막에 Node 를 내린다.
