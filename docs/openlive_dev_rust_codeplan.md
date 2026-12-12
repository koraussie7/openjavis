# openlive dev — 코드 플랜 (한국어 전면화 + Rust 점진 전환)

> 짝 문서: `docs/openlive_dev_rust.md`(로드맵). 이 문서는 **실제 파일/함수 단위 실행 계획**.
> 저장소: `openjavis` 모노레포 (pnpm). dev 실행: `pnpm dev` (web:3000 + agent).
> 규칙: 각 작업은 **dev 에서 검증 → 커밋**. UI 는 React 유지, Rust 는 백엔드/네이티브.

---

## PART 1. 한국어 전면화 (apps/web, 157문구 / 112 tsx)

### 1.1 구조
```
apps/web/src/lib/i18n/
  ├─ index.ts     # locale 상태, t(), <I18nProvider>, useT()
  ├─ ko.ts        # 한국어 사전 (157 키)
  ├─ en.ts        # 기존 영문 추출
  └─ detect.ts    # navigator.language → 'ko'|'en'
```

### 1.2 코드 플랜

**Step 1 — 사전 골격**
- `detect.ts`: `const nav=navigator.language; return nav.startsWith('ko')?'ko':'en'`
- `index.ts`: `let locale='ko'(기본) ; t(key)=dict[locale][key] ?? dict.en[key] ?? key`
- 저장: `localStorage['openlive.lang']` (새로고침 유지)

**Step 2 — 루트 적용**
- `apps/web/src/app/layout.tsx`: `<html lang={locale}>`, Provider 주입
- 언어 토글 컴포넌트(상단바) → `setLocale('ko'|'en')`

**Step 3 — 문구 추출 → 키화 (화면 단위)**
- 대상 우선순위:
  1. `components/live/Lobby.tsx` (Set up your call / Who answers / 모델·모드)
  2. 상단바/TopBar (Personas, Settings, Ready, Decisions)
  3. `LiveDock`/통화 컨트롤 (Call, Hang up, Mute)
  4. 설정 패널 (Endpoint, Model, API key, Voice, Language)
- 변환 예:
  ```tsx
  // before
  <h1>Set up your call</h1>
  // after
  <h1>{t('live.setup_title')}</h1>
  ```
- 키 명명: `<screen>.<element>` (예: `live.setup_title`, `live.who_answers`, `common.ready`)

**Step 4 — 자동 검증**
- `scripts/qa-i18n.mjs`(기존) 재사용: `navigator.language=ko-KR` 주입 → 스냅샷
- assert: `document.documentElement.lang==='ko'`, 잔여 영문에 번역대상 문자열 없음

### 1.3 수용 기준(DoD)
- [ ] ko 브라우저 → UI 전체 한국어 (고유명사 Lyra/모델명 제외)
- [ ] 언어 토글 즉시 반영 + 새로고침 유지
- [ ] `pnpm typecheck` / `pnpm test` 통과

---

## PART 2. Rust 점진 전환 (코드 플랜)

### 2.1 공용 crate 도입 (Phase 0)
```
native/openlive-core/
  Cargo.toml        # serde, thiserror, tracing
  src/lib.rs        # OpenliveError, config, telemetry traits
```
- `native/openlive-cu`, `native/ol-input` 이 `openlive-core` 의존하도록 정리

### 2.2 Phase 1 — computer 핫패스 napi (P0)
- `services/agent/src/computer/*.ts` 의 OS 근접 호출을 napi 로 위임
  ```ts
  // computer/input.ts
  import { clickAt, typeText } from '@openlive/cu-native'; // napi
  const USE_NATIVE = process.env.OPENLIVE_CU_NATIVE !== '0';
  export const click = (x,y) => USE_NATIVE ? clickAt(x,y) : jsClick(x,y);
  ```
- `native/openlive-cu` 에 `#[napi] fn click_at(x:i32,y:i32)` export
- **동일성/벤치**: JS vs Rust 지연·CPU 비교 스크립트 `native/openlive-cu/bench/`

### 2.3 Phase 2 — agent HTTP axum (P1)
- 새 crate `services/agent-rs/` (axum + serde)
  ```rust
  // routes/live.rs
  #[derive(Deserialize)] struct StartReq { profile: String }
  async fn start(Json(r): Json<StartReq>) -> Json<Value> { ... }
  Router::new().route("/api/live/start", post(start))
  ```
- 라우트 1:1 매핑표(Hono ↔ axum): `/api/live/*`, `/api/agents`, `/api/health` …
- dev 프록시 분기: web `NEXT_PUBLIC_AGENT_URL` 를 신/구 서버로 → A/B
- 통과 후 Node `services/agent` 제거

### 2.4 Phase 3 — harness/flow-store 동시성 (P1)
- CPU 바운드 루프를 `native/harness-core`(Rust)로, 결과는 napi 또는 SSE
- `packages/harness` 는 얇은 JS 래퍼만 남김

### 2.5 Phase 4 — Electron → Tauri (P2)
- `apps/desktop` 의 `.cjs`(main/tray/orb/talk/input) → `src-tauri/` 명령
- `preload.cjs` IPC 채널 → Tauri `invoke`/`emit` 1:1 표로 매핑
- web 빌드 산출물(`apps/web` out)을 Tauri `frontendDist` 로 로드
- 서명: 기존 `entitlements-mac.plist` 재사용

---

## PART 3. 작업 순서(권장) & 검증

1. [P1-한국어] i18n 골격 + Lobby/상단바 → dev 확인 (반나절)
2. [P1-한국어] 나머지 화면 점진 → dev 확인
3. [Rust P0] computer 핫패스 napi + 벤치 → dev 확인
4. [Rust P1] agent axum 1:1 → A/B → 전환
5. [Rust P2] Tauri PoC(창 1개) → 점진

**매 단계 검증:**
- `pnpm dev` → `node scripts/qa-i18n.mjs`(한국어) / 벤치(성능) / `pnpm test`
- 정식 앱은 dev 검증 후 **재패키징**(`apps/desktop` electron-builder 또는 Tauri)

---

## PART 4. 파일 변경 요약(예상)

| 구분 | 파일 | 변경 |
|---|---|---|
| 한글화 | `apps/web/src/lib/i18n/{index,ko,en,detect}.ts` | 신규 |
| 한글화 | `apps/web/src/app/layout.tsx` | lang/Provider |
| 한글화 | `components/live/*.tsx`, 상단바, 설정 | `t()` 치환 |
| Rust P0 | `native/openlive-cu/src/lib.rs` | `#[napi]` export |
| Rust P0 | `services/agent/src/computer/*.ts` | napi 위임 + 플래그 |
| Rust P1 | `services/agent-rs/**` | 신규 axum |
| Rust P3 | `native/harness-core/**` | 신규 |
| Rust P4 | `apps/desktop/src-tauri/**` | 신규 Tauri |

---

## PART 5. 롤백 & 안전

- 모든 Rust 경로는 env 플래그로 off 가능(`OPENLIVE_CU_NATIVE=0`, `AGENT_IMPL=node|rust`)
- 한글화는 locale 토글 + `localStorage` 로 언제든 en 복귀
- 단계마다 `pnpm test`/`cargo test` 그린 유지

---

## PART 6. 한국어 TTS + 듀얼 보이스 클로닝 엔진 (구현 완료)

### 6.1 배경
- **한국어 TTS**: 이미 지원 — `native-models.ts` 의 **Supertonic 3**(`ko` 포함 11개 언어).
- **보이스 클로닝**: 이미 지원 — `services/agent/src/voice/` 의 ZipVoice(zero-shot).
- **문제**: 기존 클로닝 엔진 ZipVoice 는 **zh/en 전용**(`zipvoice-distill-zh-en`) → 한국어 복제 부적합.
- **해결**: 엔진을 **레지스트리화**해서 ZipVoice + 한국어 엔진(Qwen3-TTS-Base, 외부 HTTP) **둘 다 선택 사용**.

### 6.2 변경 파일 (적용 완료)
| 파일 | 변경 |
|---|---|
| `services/agent/src/voice/engine.ts` | 단일 싱글톤 → **엔진 레지스트리** `EngineId = "zipvoice" \| "qwen3tts" \| "qwen3tts-hd"` |
| `services/agent/src/voice/routes.ts` | 프로필 저장/생성에 `engine`·`lang` 수용, `synthesize(...)` 에 프로필 engine 전달 |
| `packages/db/src/queries.ts` | `VoiceProfile` 에 `engine?`·`lang?` 필드 추가 |

### 6.3 API (하위호환)
```ts
// engine.ts
export type EngineId = "zipvoice" | "qwen3tts" | "qwen3tts-hd";
export function synthesize(text, ref, speed=1, id=defaultEngineId(), lang?): Promise<Audio>
export function engineSupportsKorean(id): boolean   // qwen3tts* → true
export function defaultEngineId(): EngineId          // OPENLIVE_VOICE_ENGINE (기본 zipvoice)
export function unloadEngine(id?)                    // 엔진(또는 전부) 언로드
```
- 기존 3-인자 `synthesize(text, ref, speed)` 호출 **그대로 동작**(기본 엔진=zipvoice).
- 프로필 생성: `POST /voice/profiles { name, transcript, wavBase64, consent, engine?, lang? }`
- 재생: 프로필의 `engine`/`lang` 으로 자동 라우팅(없으면 기본 엔진).

### 6.4 두 엔진 동시 사용 방식
| 방식 | 동작 |
|---|---|
| **선택형(lazy)** | 요청/프로필의 `engine` 에 따라 그 엔진만 로드. ZipVoice 는 idle 5분 언로드 |
| **외부 격리** | `qwen3tts*` 는 **별 HTTP 서버**(`QWEN3_TTS_URL`, 앞서 만든 `server/qwen3_tts_server.py`) 로 위임 → Node 프로세스 메모리/크래시 독립 |
| **동시 상주** | 논리적으로 둘 다 가능하나, RAM(4GB급 Qwen) 고려해 lazy 권장 |

### 6.5 설정 (.env / env)
```bash
# 기본 엔진 (zipvoice | qwen3tts | qwen3tts-hd)
OPENLIVE_VOICE_ENGINE=qwen3tts
# 한국어 클로닝 엔진(Qwen3-TTS-Base) HTTP 서버
OPENVOICE_TTS_URL=http://localhost:9091
QWEN3_TTS_ALIAS=qwen3tts
QWEN3_TTS_TIMEOUT_MS=60000
```
- 한국어 클로닝 서버 기동: `bash scripts/setup-qwen3-tts.sh --run` (clone 모드, `QWEN3_TTS_REF_AUDIO`)
- 참고: Qwen3-TTS 는 **Intel Mac CPU** 추론이라 대화형엔 느림 — 클로닝 품질 우선/배치에 적합.

### 6.6 검증
- `pnpm --filter @openlive/agent exec tsc --noEmit` → 통과
- `npx vitest run --root services/agent src/voice` → **120/120 통과**(기존 ZipVoice 계약 유지)
- (기존 실패 10건은 voice 무관 — `skills/bundled`, `capabilities/registry` 등 사전 존재 버그)

### 6.7 다음 단계(선택)
- [ ] `qwen3tts` 를 **per-profile alias**(프로필마다 다른 화자 서버) 로 확장
- [ ] Voice Studio UI 에 **엔진 선택 드롭다운**(zipvoice / 한국어) 추가
- [ ] 한국어 클로닝을 **sherpa-onnx ko 모델**로 내장화(외부 HTTP 의존 제거)

### 6.8 UI: 엔진 선택 드롭다운 (적용 완료)
- `apps/web/src/components/settings/VoicesSettings.tsx`
  - `VoiceProfile` 에 `engine?`·`lang?` 표시
  - Recorder 폼에 **Cloning engine** `Segmented` 드롭다운: `ZipVoice (zh/en)` ↔ `한국어 (Qwen3-TTS)`
  - 저장 시 `engine`(+ qwen 선택 시 `lang:"ko"`) 를 `/voice/profiles` 로 전송
- web/agent `tsc --noEmit` 0 에러, voice 테스트 120/120 통과

### 6.9 ZipVoice → sherpa-onnx ko 내장화: **불가(조사 결과)**
- sherpa-onnx 의 클로닝 모델 **ZipVoice 는 zh/en 전용**(`zipvoice-distill-zh-en-emilia`).
- Kokoro multi-lang 은 다국어지만 **클로닝이 아니라 고정 음색(sid) 선택** 방식.
- ⇒ **sherpa-onnx 에 한국어 보이스 클로닝 모델이 없음** → "ZipVoice 를 ko 로 내장화"는 현실적으로 불가.
- 대안(유지):
  1. **한국어 TTS**는 sherpa-onnx Kokoro/VITS 계열 또는 Supertonic 3(ko) 로 커버(클로닝 아님).
  2. **한국어 클로닝**은 `qwen3tts`(Qwen3-TTS-Base, 외부 HTTP) 유지 — 유일하게 동작하는 경로.
  3. 향후 sherpa-onnx 에 ko 클로닝 모델이 추가되면 `engine.ts` 레지스트리에 `zipvoice-ko` 로 추가만 하면 됨(구조 준비됨).

### 6.10 MOSS-TTS-Nano 엔진 추가 + CPU 최적화 (적용/실측)

**엔진 추가 (적용 완료):**
- `engine.ts`: `EngineId` 에 `"moss-nano"` 추가. 외부 HTTP 엔진(`MOSS_TTS_URL`, 기본 `:9092`)으로 라우팅.
  `engineSupportsKorean("moss-nano")` = true. alias `MOSS_TTS_ALIAS`.
- `VoicesSettings.tsx`: 드롭다운 3번째 옵션 **"한국어 (MOSS-Nano, 경량)"**. qwen/moss 선택 시 `lang:"ko"` 전송.
- `scripts/moss_tts_server.py`: MOSS-TTS-Nano(`OnnxTtsRuntime`)를 openlive `/synthesize` 계약으로 감싼 서버. PyTorch 불필요(ONNX/CPU).
- agent/web `tsc --noEmit` 0 에러.

**모델 설치:** `OpenMOSS-Team/MOSS-TTS-Nano-100M-ONNX`(440M+229M) + Audio Tokenizer. `--disable-wetext`(한국어엔 불필요).

**CPU 최적화 실측 (Intel i9, ONNX CPU, 모델 1회 로드 서버 기준):**

| 설정 | 생성 시간 | 오디오 3.76s | RTF |
|---|---|---|---|
| CLI(재로드, threads=8) | 33.35s | 3.76s | 4.63 |
| **서버 threads=8** | **5.4~5.6s** | 3.76s | **1.44~1.50** ✅최적 |
| 서버 threads=12 | 8.3~8.8s | 3.76s | 2.25 |
| 서버 threads=16 | 15.8~17.9s | 3.76s | 4.20~4.76 |

- **결론: threads=8 최적**(기본값 반영). 스레드 과다(16)는 **경합+스래싱으로 3배 느려짐**.
- 모델을 **1회 로드 후 재사용**하면 CLI 대비 **~2배** 빠름(로드 비용 제거).
- 이 맥북 swap 96% 상태였음 → 메모리 여유 확보 시 추가 개선 가능.
- 남은 RTF ~1.5 는 **실시간 대화엔 아직 느림** → **프리렌더(문장 사전 합성)** 권장.

**설정 (.env):**
```bash
OPENLIVE_VOICE_ENGINE=moss-nano
MOSS_TTS_URL=http://localhost:9092
MOSS_TTS_THREADS=8
MOSS_TTS_REF_AUDIO=/path/to/ref24k.wav
```

### 6.11 자동 기동 + ONNX 세부 튜닝 (적용/실측)

**자동 기동 스크립트 (적용 완료):**
- `scripts/start-moss-tts.sh` + `package.json` 의 `npm run moss-tts`
  - 기본: `PORT=9092 THREADS=6`, `MODEL_DIR=/tmp/moss_model`, `MOSS_TTS_REF_AUDIO`
  - venv 자동 활성화, 모델/repo/포트 사전 점검
- `ort_cpu_runtime.py` 를 env 로 튜닝 가능하게 패치:
  `MOSS_INTRA_OP`, `MOSS_INTER_OP`, `MOSS_EXEC_MODE=parallel`, `MOSS_SPIN=1`

**ONNX 세부 튜닝 스윕 (Intel i9, 오디오 3.76s, 모델 1회 로드):**

| intra_op | inter_op | 실행모드 | RTF(웜) |
|---|---|---|---|
| 4 | 1 | seq | **1.41** |
| **6** | 1 | seq | **1.43** ✅기본 |
| 8 | 1 | seq | 1.64 |
| 10 | 1 | seq | 1.85 |
| 8 | 2 | parallel | 1.58 |
| 8 | 1 | spin off | 1.69 |

- **최적: intra_op=4~6**. 스레드가 많으면 CPU 캐시 경합으로 느려짐(특히 swap 97% 상태).
- `inter_op=2(parallel)`, spin off 는 개선 없음 → 기본 유지.
- **결론: 기본 `MOSS_TTS_THREADS=6`** (start 스크립트/서버 모두 반영).
- `npm run moss-tts` 기동→`/health` 정상 확인(status ok, threads 6).
