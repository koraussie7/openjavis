# ol-memory — subconscious-skill 이식 + ACP 배선 설계 메모

> 작성: 2026-12-11 · 대상: [`Square-Q/subconscious-skill`](https://github.com/Square-Q/subconscious-skill)
> 상태: **Phase 1 완료**(스키마·중요도·연상·응축·whisper·encoder·세션 훅 전부 이식, 31 테스트) / **ACP 배선 완료**(선택적, 무회귀, 15 테스트)
> 미완: 파일 저장 계층(`~/.claude/memory/` 호환), 마지막 턴 `end_session` 실행 시점, `ol-live` 노출, dream 스케줄

## 0. 한 줄 결론
Rust 크레이트 `crates/ol-memory`(MIT)로 이식했고 `ol-acp::AcpRunner` 에 **선택적**으로 붙였다.
`AcpRunner::new()` 는 이전과 100% 동일하게 동작하고, `AcpRunner::with_memory()` 를 쓰면 세션 첫 턴에
기억 힌트가 1회 주입되고 턴마다 기록되며 러너 드롭 시 파이프라인이 돈다. **토큰 0** 은 유지된다
(연상·응축·감쇠·패턴 추출은 전부 로컬 계산, LLM 호출 없음).

## 1. 왜 시너지가 있는가 (요약)
| OpenLive 의 기존 축 | subconscious 의 요구 | 시너지 |
|---|---|---|
| `ol-acp::handshake()` / 턴 폴백 | 세션 시작/종료 hook | **이미 존재하는 세션 경계** — 새 런타임 불필요 |
| `ol-live` 의 `user_text → sse(done)` | "대화 로그"에서 결정/문제/패턴 추출 | 음성·타이핑 세션도 코드 세션과 같은 기억으로 누적 |
| `ol-remote` 상시 프로세스 | 유휴기 꿈/감쇠 cron | 서버 태스크로 대체 가능 |
| 로컬 우선·무업로드 | 로컬 JSON, 업로드 없음 | 원격 피어로 기억이 새지 않게 스코프 분리만 하면 정합 |

## 2. 이식 결정 (원본과 의도적으로 다른 점)

### 2.1 설계 경계 — "로직은 ol-memory, 시점은 호출측"
Python 원본은 `Storage` 클래스가 `~/.claude/memory/` 를 직접 읽고 쓴다. Rust 쪽은 **파일 I/O 를 크레이트에서 제거**했다.

| Python | Rust |
|---|---|
| `Storage.save_episodic/load_*` | 없음 — 호출측이 `MemoryIndex` 를 직렬화/저장 |
| `SessionStart` / `SessionEnd` 셸 hook | `MemoryHooks::start_session()` / `end_session()` (호출측이 시점 결정) |
| `session_logger.log()` | `MemoryHooks::record_turn()` |
| `associate(source_id)` (Storage 로 조회) | `Associator::new(&index).associate(..)` (순수 함수) |

이유: AGENTS.md 의 workspace 경계(`crates/` 는 서버·계약, `native/` 는 OS)와 배포(launchd)에
파일 경로 가정을 넣지 않기 위해서. 저장 계층은 후속 단계에서 `ol-server` 쪽에 둔다.

### 2.2 JSON 호환
- 필드명은 Python 과 1:1 (`memory_type`, `importance_total`, `source_episodic_ids` …).
- `#[serde(default)]` 로 **부분 JSON 도 수용** — 파이썬이 만든 `memory_index.json` 을 그대로 읽을 수 있다(테스트 `partial_json_uses_defaults`).
- `ImportanceScore.total` 은 `@property` → `total()` 메서드로(직렬화 시 필드 증가 방지).

### 2.3 ID 생성 — 회귀 1건 발견/수정
`schema.rs` 안에 `static COUNTER` 를 두었더니 컴파일 임계로 모듈별로 인스턴스가 갈라져
에피소딕 3건이 모두 `ep-000000000000` 이 됐다(관계 그래프가 자기 자신만 가리킴).
→ `ids.rs` **단일 전역 카운터**로 옮기고 `ids_are_unique_across_calls_and_types` 회귀 테스트 추가.
(참고: 앞자리에 카운터를 두면 `hex_len=8` 절단 시 0 이 되어 다시 충돌 — 시간 해시 앞, 카운터 뒤로 배치.)

### 2.4 한국어화
원본의 중국어 키워드를 한국어/영어 혼용으로 옮겼다:
- `patterns::builtin_patterns()` 5종 트리거
- `encoder::auto_tags()` 태그 맵
- `encoder::extract_decisions/outcome` 키워드
범주·최소횟수·가중치 등 **의미는 원본 그대로**.

## 3. ACP 배선 (완료)

### 3.1 어디에 붙였나
```
ol-acp/src/lib.rs
  pub fn attach_memory(text, whisper) -> String        // 순수: 빈 whisper 면 원문 그대로
  AcpClient::prompt_turn_hooked(cwd, text, suffix, emit) // session/prompt 에 suffix 붙임
  AcpClient::prompt_turn(...) -> prompt_turn_hooked(.., "", ..)  // 기존 호출 보존
  AcpRunner { memory: Option<Arc<Mutex<MemoryHooks>>> }
  AcpRunner::with_memory(cmd, cwd, hooks)               // 선택적
  AcpRunner::run():  첫 턴에 start_session() → whisper / 끝나면 record_turn()
  impl Drop for AcpRunner:  end_session()               // 세션 종료 = 파이프라인
```

### 3.2 동작 순서
1. **세션 첫 턴**: `start_session()` 이 이전 세션에서 응축된 insight(최대 3건)를 whisper 로 만든다.
   - 이미 말한 insight 는 `spoken` 집합으로 억제(`end_session_does_not_repeat_what_it_just_whispered`).
   - 새 프로세스는 `spoken` 이 비어 있으므로 다시 1회 알린다(원본 `whisper_package.json` 과 동일한 의미).
2. **prompt**: 사용자 텍스트 뒤에 `<memory>…</memory>` 블록을 붙인다. 사용자 화면에는 안 보인다.
3. **턴 종료**: 사용자 발화 + 최종 응답 + 툴 이름/요약(원문 아님) → `EpisodicMemory` + 연상.
4. **러너 드롭**: `condense → consolidate → extract_patterns → 다음 whisper` (파이프라인).

### 3.3 무회귀 보장
- `AcpRunner::new()` 는 `memory: None` — 기존 경로 완전 동일(`runner_without_memory_keeps_old_shape`).
- `attach_memory(text, "")` 는 `text` 를 **바이트 단위로 그대로** 반환(`no_whisper_leaves_prompt_untouched`).
- 기존 `ol-acp` 10 테스트 + 신규 5 테스트 = 15 통과.

## 4. 검증 명령 (이게 초록이어야 한다)
```bash
cargo check --workspace
cargo test -p ol-memory      # 31
cargo test -p ol-acp         # 15
```
`cargo test --workspace` 는 `native/ol-input`(napi) 링크 때문에 120초를 넘길 수 있다 —
크레이트별로 실행하는 편이 빠르다.

## 5. 남은 일 (우선순위)

### P1 — 파일 저장 계층 (`~/.claude/memory/` 호환)
`ol-memory` 는 JSON 만 만들고 저장은 안 한다. 저장은 다음 중 하나로 결정 필요:
- (a) `ol-server` 에 `POST /rust/memory/commit` 엔드포인트 → 클라가 `MemoryIndex` JSON 을 올린다
- (b) `ol-acp` 가 러너 드롭 시 `~/.claude/memory/memory_index.json` 에 직접 쓴다
- **(a) 권장**: 원격 세션(ol-remote)에서 기억이 피어 기기로 새지 않도록 권한 경계가 명확하다.

### P2 — `end_session` 실행 시점
현재는 `AcpRunner` 드롭 = WebSocket 세션 종료. 짧은 세션(1턴)이면 매번 응축을 돌린다.
- 옵션: `ol-live::LiveSession` 에 `Drop`/`close()` 를 주고, 최소 N턴 또는 유휴 T분 조건으로 조건부 실행.
- 응축 비용 자체는 로컬 계산이라 저렴하지만, insight 중복 판정이 O(n²) 이라 1만 건 규모에서 재검토.

### P3 — whisper 전달 경로
현재 prompt suffix(`<memory>` 블록) 방식. 대안:
- `bound_state`/`agent_meta` 에 실어 클라이언트가 표시 → 사용자에게 "기억 힌트"로 보임
- 음성 모드(`ol-live`)에서는 장황하면 방해 → `WhisperMode::Off` 기본값을 존중

### P4 — dream 스케줄
원본 `dream.py`(유휴 교차 연상)는 아직 미이식. `ol-server` 의 tokio interval 로 옮길 후보.
`MemoryIndex` 만 받아 관계를 추가하는 순수 함수로 설계하면 기존 스타일과 일관된다.

### P5 — 기존 데이터 이관
파이썬 `~/.claude/memory/` 가 있는 사용자는 (a) 방식에서 그대로 업로드 가능.
`episodic/*.json` 개별 파일은 인덱스에 병합하는 변환기가 필요(현재는 인덱스만).

## 6. 리스크
| 리스크 | 설명 | 완화 |
|---|---|---|
| 기억 오염 | 툴 출력 원문이 기억화 | `record_turn` 은 `ToolStart{tool, summary}` 만 사용 |
| 원격 유출 | ol-remote 피어가 기억을 봄 | 저장을 서버측(P1-a)에 두고 피어 권한에서 제외 |
| whisper 노이즈 | 음성 UX 방해 | `WhisperMode::Off` 기본 + 3건·80자 상한 |
| 한글 연상 품질 | 태그/키워드 매칭 | P2 의 `tantivy` 등 전문검색은 실사용 데이터 확보 후 |
| ID 충돌 | 위 2.3 회귀 | 단일 카운터 + 회귀 테스트 |

## 7. 파일 맵
```
crates/ol-memory/            # 신규 — MIT
  src/ids.rs                 # 전역 ID/타임스탬프
  src/schema.rs              # Python schemas.py
  src/importance.rs          # importance.py
  src/patterns.rs            # patterns.py (한국어화)
  src/associator.rs          # associator.py (순수 함수화)
  src/consolidator.rs        # consolidator.py
  src/encoder.rs             # encoder.py (신규 이식)
  src/whisper.rs             # whisper.py
  src/hooks.rs               # SessionStart/SessionEnd 등가물 (신규)
crates/ol-acp/src/lib.rs     # +attach_memory, prompt_turn_hooked, AcpRunner::with_memory, Drop
```
