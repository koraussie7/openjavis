# OpenJavis — Cohere Transcribe 이식 작업 핸드오프

> 작성일: 2026-12-09 · 대상 레포: `/Users/brianyeon/openjavis` (openjavis.golive.wiki)
> 관련 레포: `/Users/brianyeon/CodeGPT/jev-interaction-clone-2` (Cohere ASR 코드 원본, Express/WS 서버) — **별개 레포**

---

## 1. 한 줄 요약

클론 서버(`jev-interaction-clone-2`)의 **Cohere ASR**을 `~/openjavis`의 Next.js 모노레포 구조
(`services/agent` + `apps/web`)에 **"설정에서 선택 가능한 STT provider"**로 이식했다.
진입점은 `services/agent/src/voice/routes.ts`·`native.ts`, 카탈로그는
`apps/web/src/lib/live/pipelineConfig.ts`, 키 입력은 `apps/web/.../PipelineSettings.tsx`.

**검증 상태:** 신규/수정 테스트 통과(voice 128/129, web 93/93), 타입체크 통과(아래 §7의 기존 오류 2건 제외).

---

## 2. 구조 차이 (이식 시 핵심)

| | 클론 (`jev-interaction-clone-2`) | `~/openjavis` (이 레포) |
|---|---|---|
| 서버 | `server/adapters.js`, `server/audio.js` (Express/WS) | `services/agent/src/voice/*` (Hono 라우트 + `ws` 업그레이드) |
| STT 진입점 | `POST /api/stt` (자체 VAD 소켓) | `POST /voice/stt`(배치) · `/voice/stream`(WS) |
| 오디오 | PCM/WAV 자체 처리 | **16 kHz mono Float32 PCM** (VAD는 브라우저) |
| 카탈로그 | 없음 | `native-models.ts`(로컬 엔진) ↔ `pipelineConfig.ts`(웹) 동기화 |

**핵심 설계 결정:** Cohere는 **다운로드할 로컬 엔진이 아니므로** `native-models.ts`(= `NATIVE_FAMILIES`)에
넣지 않았다. 그 파일은 `web-catalog.test.ts`가 웹 카탈로그와 **1:1 동일**을 요구하기 때문이다.
대신 **공유 계약** `packages/shared/src/speech/cohere.ts`에 ID/엔드포인트/언어를 두고,
에이전트와 웹이 **같은 상수**를 import하도록 하여 드리프트를 막았다.
→ 웹 카탈로그에는 `native: false`로 등록하고, 테스트는 `native` 가족만 비교한다(그래서 깨지지 않음).

---

## 3. Cohere API 계약 (구현 근거)

```
POST https://api.cohere.com/v2/audio/transcriptions
Authorization: Bearer <key>
multipart/form-data: model=cohere-transcribe-2.0-nano, language=<ISO-639-1>, file=speech.wav
→ { "text": "..." }
```

- 파일 업로드 모델(스트리밍 아님). 턴 종료 시 float32 PCM → **16-bit WAV로 감싸 1회 POST**.
- 응답에 단어 타임스탬프가 없으므로 `at`(워드 타이밍)은 생략.
- 타임아웃 15초, 최대 60초 길이(라우트 `STT_MAX_BYTES`와 동일).
- 키 없으면 `cohere-key-missing`(409)으로 **즉시 거부**, 요청은 보내지 않음.

---

## 4. 신규 파일 (3)

| 파일 | 역할 |
|---|---|
| `packages/shared/src/speech/cohere.ts` | 계약 상수: `COHERE_STT_VARIANT`, `COHERE_STT_MODEL`, `COHERE_STT_ENDPOINT`, `COHERE_STT_KEY_SETTING`, `COHERE_STT_LANGS`(=14개 중 큐레이션 12), `COHERE_STT_CURATED` |
| `services/agent/src/voice/cohere.ts` | `wavFromFloat32()`, `transcribeCohere()`, `cohereKey()`, `cohereLanguages()` — 키는 secret setting → `process.env.COHERE_API_KEY` fallback |
| `services/agent/src/voice/cohere.test.ts` | WAV 헤더/샘플 변환, 키 없음 거부, multipart 요청 검증, 4xx 표면화(키 미노출) |

---

## 5. 수정 파일 (12)

| 파일 | 변경 |
|---|---|
| `services/agent/src/voice/routes.ts` | `POST /voice/stt`에서 `engine=cohere-nano` 분기(키/언어 게이트 → PCM 디코드 → `transcribeCohere`). 실패 시 502 |
| `services/agent/src/voice/native.ts` | `/voice/stream`에 `cohereStream()` 추가 — 소켓 형태 유지: float32 프레임 누적 → `end`에서 1회 POST → `final`; `reset`은 버퍼 비움. `partial` 미전송(파일 업로드 모델) |
| `services/agent/src/voice/routes.test.ts` | Cohere 라우트 테스트 4개(키 없음 409 / 언어 400 / 성공 응답 / 502) |
| `services/agent/src/voice/web-catalog.test.ts` | "클라우드 엔진은 `native`가 아니며 ID가 공유 계약과 일치" 테스트 1개 추가 |
| `apps/web/src/lib/live/pipelineConfig.ts` | `cohere` STT 가족 추가(`native:false`, 단일 변형=`cohere-nano`, 언어=큐레이션 목록) |
| `apps/web/src/lib/live/models.ts` | `isApiStt()` export, `stt()` 분기(`isNativeVariant \|\| isApiStt` → `/api/voice/stt`), 워밍업 대상에서 제외(클라우드라 로드/워밍업 없음) |
| `apps/web/src/lib/live/voiceEngine.ts` | `syncAsr()`에서 API 엔진도 스트림 생성(소켓 final = 1회 클라우드 POST) |
| `apps/web/src/lib/live/voiceEngine.test.ts` | `vi.mock("./models")`에 `isApiStt` 추가 |
| `apps/web/src/lib/api.ts` | `AppSettings.cohereKey?: string`(값이 아닌 **존재 여부**만) |
| `apps/web/src/app/api/settings/route.ts` | `cohere_api_key` 저장 허용, GET에서는 **값 미반환**·`cohereKey:"1"/""`만 반환 |
| `apps/web/src/app/api/settings/route.test.ts` | 암호화 저장·잔존 표시·값 미노출·빈 값 삭제 테스트 2개 |
| `packages/shared/src/home/index.mjs` | `SECRET_SETTINGS`에 `cohere_api_key` 추가(암호화 저장) |
| `apps/web/src/components/settings/PipelineSettings.tsx` | `CohereKeyField`(저장/교체/삭제), 엔진 카피, 위치 "Cohere API", 라이선스·Accel·변형선택 숨김 |

---

## 6. 폴백 / UX

- 키 없음 → 에이전트 409 → `models.ts`의 기존 `nativeSttFailed` 경로 → **Whisper로 폴백**.
- 클라우드 호출 실패 → 502 + 오류 메시지(`Cohere transcribe <status>: …`, 키는 절대 포함 안 함).
- 스트림이 아직 안 열렸을 때의 턴 → `stt()` 배치 경로로 처리(음성 유실 없음).
- 언어 미지원 → 400 `language-not-supported`.

---

## 7. 검증 결과 (현재 트리 기준)

```
# 통과
services/agent/src/voice           → 128/129 (실패 1: 아래 기존 이슈)
apps/web/src/lib/live/voiceEngine.test.ts + app/api/settings → 93/93
cohere.test.ts / web-catalog.test.ts / settings route.test.ts → 23/23
tsc -p apps/web/tsconfig.json    → 0 errors
tsc -p services/agent/tsconfig  → 1 error (기존 jev.ts)
```

### 기존(이식 전부터 존재) 이슈 — 이번 변경과 무관
1. `services/agent/src/voice/jev.ts(160,94)` — TS7053 (문자열 인덱스). 이식 전부터 있음.
2. `routes.test.ts > POST /tts (native) > speaks every listed voice...` — 원본 코드에서도 동일하게 실패.
3. `apps/web/src/lib/live/models.test.ts`, `weights.test.ts` — 이 Node 환경에서 상대 URL/양자화 가중치 기대 불일치로 실패(원본 코드도 동일). **이번 작업으로 인한 회귀 아님.**

---

## 8. ⚠️ 레포 상태 (반드시 읽을 것)

`~/openjavis`의 **git 상태가 원래부터 특이**하다:

- `HEAD` = `origin/main` = `10864f3a` → 이 트리에는 **`apps/ services/ packages/`가 없다**(예전 Jev 레이아웃: `server/ public/ firmware/ …`).
- 즉 **OpenLive 모노레포 전체가 untracked** 상태로 working tree에 존재하고 있었고, 이번 이식도 그 untracked 파일들 위에 적용됨.
- 작업 중 `git stash`/`reset`을 오가며 **헷갈린 이력**이 있음. 아래에 남은 흔적과 복구 근거를 기록한다.

**현재 디스크 상태 = 정상.** 실제로 확인한 사실(2026-12-09, `git`으로 검증):

- `HEAD` = `10864f3a` (메시지: "docs: compare Rust router candidates for OpenLive integration").
  HEAD 트리에는 `apps/ services/ packages/`가 **없음** → 모노레포는 **untracked**.
- `git ls-files` ≈ 121(HEAD 기준). `git status`의 `??`에 모노레포 772개 파일이 있음.
- `stash@{0}`(`WIP on main: 10864f3a`)은 **모노레포 772개 파일 전체를 담고 있음**
  (정확히는 stash 트리 자체에 `apps/services/packages` 772개 존재, 부모 = `10864f3a` / `d33f5a27`).
- **내 수정 13개 파일은 `stash@{0}`과 바이트 단위로 전부 동일**(same=13, differ=0) → 복구 근거.
- **신규 파일 3개(`cohere.ts`, `cohere.test.ts`, `packages/shared/src/speech/cohere.ts`)는 stash에 없고 디스크에만 있음.**
  → 백업/공유하려면 이 3개를 **따로 복사**해야 함(아래 §10).
- 16개 파일 모두 존재, 테스트/타입체크 통과.
- **`git stash@{0}` 은 삭제하지 말 것** (수정 13개 파일의 유일한 git 스냅샷).
- **신규 3파일 백업 위치:** `/Users/brianyeon/openjavis-cohere-backup/` (아래 3개, 이 세션에서 복사해 둠)
  - `packages/shared/src/speech/cohere.ts`
  - `services/agent/src/voice/cohere.ts`
  - `services/agent/src/voice/cohere.test.ts`

**다음 사람이 할 일 (권장):**
1. **`git stash list` 확인 후 `stash@{0}` 은 당분간 보존.**
   신규 3파일은 stash에 없으므로, 먼저 `cp`로 안전한 곳에 따로 보관할 것.
2. 모노레포를 정식 추적 대상으로 만들려면, 이 레포의 **원격/브랜치를 OpenLive 정본으로 재정렬**해야 함
   (예: `~/CodeGPT/openlive` = upstream `katipally/openlive` 참고). `10864f3a`(진 Jev 트리)와 섞지 말 것.
   - 이번 작업은 그 재정렬 없이 untracked 파일로 적용된 상태.
3. `.gitignore` 는 `~/CodeGPT/openlive/.gitignore` 정본으로 복사해 두었음(HEAD의 `.gitignore`는 `node_modules /` 등 깨진 내용).
   HEAD가 여전히 깨진 `.gitignore`를 추적하므로, 커밋 전 `.gitignore` 정리 필요.

> 참고: 작업 도중 `git reset --hard`/`stash pop` 충돌로 워크트리가 잠시 어긋났으나,
> **`stash@{0}`(모노레포 772파일 전체)** 로부터 복원했고, 수정 13개 파일이 stash와
> **바이트 단위 동일**임을 확인함. 신규 3파일은 디스크에 온전히 존재. 코드 손실 없음.

---

## 9. 수동 확인 체크리스트 (아직 안 한 것)

- [ ] `apps/web` 실행 후 **Settings → Voice → STT 에서 "Cohere Transcribe" 선택** 렌더링 확인
- [ ] 실제 Cohere 키 입력 → 저장 → `/api/settings` GET에 `cohereKey:"1"`만 오는지
- [ ] 실제 키로 **1회 발화 전사**(배치 `/api/voice/stt`) 실시간 확인
- [ ] 스트리밍 경로(`/voice/stream`) 실발화 확인 — 소켓 final 1회 POST
- [ ] 키 삭제 후 Whisper 폴백 동작 확인
- [ ] (선택) 요청 본문이 정말 `multipart/form-data` + `file=speech.wav` 인지 Cohere 콘솔/프록시로 확인

---

## 10. 되돌리는 방법 (프로덕션 반영 전 테스트용)

이식 변경은 "공유 계약 + 에이전트 2곳 분기 + 웹 카탈로그/디스패치/설정 1곳"에 국한된다.

1. 신규 3파일 삭제: `packages/shared/src/speech/cohere.ts`, `services/agent/src/voice/cohere.ts`, `.../cohere.test.ts`
2. 수정 12파일에서 `cohere` 관련 분기/import를 제거(테스트 3곳 포함)
3. `web-catalog.test.ts`의 클라우드 테스트 1개, `routes.test.ts`의 Cohere 테스트 4개 제거

> 더 확실한 방법: 수정 13파일은 `stash@{0}` 스냅샷으로 비교·복원 가능.
> 신규 3파일은 stash에 없으므로 `openjavis-cohere-backup/` 의 사본을 사용할 것.

---

## 11. OpenRouter 키 설정 (2026-12-09 조사)

### 결론: 이 맥북에는 OpenRouter 키가 없다 → 앱에 **설정할 값이 없음**

`openlive` 앱(`~/openjavis`, 데이터 `~/openjavis/data`)은 **이미 `liveProviderId: "openrouter"`**
로 선택돼 있는데, **키가 저장돼 있지 않아** 실호출이 불가능한 상태다.

### 검색 범위와 결과 (`sk-or-v1…` 접두사 + `OPENROUTER_API_KEY`)

| 위치 | 결과 |
|---|---|
| 현재 셸 `printenv` | 없음 |
| `~/.zshenv` `~/.zshrc` `~/.zprofile` `~/.bashrc` `~/.bash_profile` `~/.profile` | 없음 |
| `launchctl getenv OPENROUTER_API_KEY` / launchd 전체 | 없음 |
| 커맨드 키체인 (`security find-generic-password -s openrouter`) | 없음 |
| `~/openjavis`, `apps/web`, `services/agent` 의 `.env*` | 없음 |
| `~/.config` 전체 (`opencode.json`, `moltis.toml` 등) | OpenRouter **제공자 항목만** 있고 실제 키는 없음 |
| `~/openjavis/data/secrets/providers.json`, DB `providers` | 비어 있음(키 미저장) |
| `~/.zsh_sessions/*.history` | `OPENROUTER_API_KEY` **문자열 언급만**(코드 수정 이력), 실제 키 값 없음 |

> `~/.config/opencode/opencode.json` 에 실제 키가 있는 제공자는 `omniroute`(로컬 게이트웨이
> `127.0.0.1:20128`) 와 `smartrouter`(외부 게이트웨이) 등이지 **OpenRouter 본체가 아니다.**
> 이 키들을 OpenRouter 키로 오인해 넣으면 안 된다.

### 키를 갖게 되면 (OpenRouter 대시보드 → Keys 에서 발급)

앱은 **DB(암호화) 우선**, 없으면 **`process.env.OPENROUTER_API_KEY`** 를 읽는다
(`services/agent/src/providers.ts` → `getProviderKey()`). 둘 중 하나만 하면 된다.

**A. GUI (권장)**
`Settings → Models` → OpenRouter 선택 → API key 입력 → Save.
(내부: `POST /api/providers` `{kind:"openrouter", apiKey:"sk-or-v1-…"}`)

**B. 환경변수 (터미널/서버 실행 시)**
```bash
echo 'export OPENROUTER_API_KEY="sk-or-v1-…"' >> ~/.zshrc && source ~/.zshrc
```
`ensureSeedProviders()` 는 에이전트 기동 시(`services/agent/src/server.ts`) 돌며, env 키가 있고
**DB에 그 제공자 행이 없거나 키가 비어 있으면** env 키로 시드/채운다. 이미 DB에 키가 있으면
**DB 값을 유지**한다(`getProviderKey()` = DB 우선, 없으면 env). 키를 바꿨는데 반영이 안 되면
GUI에서 교체할 것.

### 확인 방법
```bash
# 1) 앱 설정에 선택된 제공자 확인
python3 -c "import json;print(json.load(open('/Users/brianyeon/openjavis/data/settings.json')).get('liveProviderId'))"
# 2) 실제 호출 테스트 (키 노출 없이 상태코드만)
curl -s -o /dev/null -w "%{http_code}\n" https://openrouter.ai/api/v1/models \
  -H "Authorization: Bearer $OPENROUTER_API_KEY"
```
