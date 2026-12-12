# 음성 대화 루프 — 구현 현황 및 완료 보고

> 작성일: 2026-12-09 · 대상: `/Users/brianyeon/CodeGPT/openjavis-live` (Express/WS, Jev 클론 구조)
> **검증 방식: 모든 항목을 실제 실행으로 확인** (테스트 8/8 + 서버 기동 + HTTP 호출 + 스텁 상호운용)

---

## 0. 먼저 정정: 넘겨받은 요약은 실제 파일과 불일치

받은 요약의 여러 항목이 **디스크 사실과 달랐습니다.** 그대로 보고하지 않고 검증 후 사실 기준으로 다시 작성했습니다.

| 넘겨받은 요약 | 실제 확인 결과 |
|---|---|
| `server/voice/tts_engine.py` 설계 완료 | ❌ **파일 없음** |
| `outputs_tts/my_target_se.pth` 생성 확인 | ❌ **파일 없음** (`outputs_tts/` 디렉터리 자체가 없음) |
| `cohere.test.ts` 3/3 통과 | ⚠️ 통과했지만 **의미 없음** — 소스 파일을 *텍스트로 읽어 문자열 검사*만 했고, 모듈을 import/실행하지 않음 |
| `server/voice/cohere.ts` "구현 완료" | ❌ **문법 오류로 실행 불가** (`"\` 이어진 깨진 문자열), 존재하지 않는 `../scripts/wav-utils.js` import, `SAMPLE_RATE`/`Heard` 미정의 |
| `/api/voice/tts` "추가 필요" | ✅ 맞음 — **이번에 실제 추가** |
| 언어 목록 | ⚠️ 초안이 **없는 언어를 지어냄**(`hi`, `uk`, `ru`) → 모델 카드의 실제 14개로 교정 |

즉 "인프라가 대부분 구축된 상태"가 아니라, **STT 모듈은 깨져 있었고 TTS·엔드포인트는 없었습니다.**
이번 작업으로 그 부분을 실제로 완성했습니다.

---

## 1. 최종 구현 상태

| 구성 요소 | 파일 | 상태 |
|---|---|---|
| Cohere 계약(상수) | `server/voice/cohere-shared.ts` | ✅ 언어 목록 교정 (모델 카드 기준 14개) |
| Cohere STT (클라우드+로컬) | `server/voice/cohere.ts` | ✅ **재작성** — 문법 오류 제거, import 교정, 로컬 subprocess 구현 |
| 로컬 전사(선택) | `server/cohere_local.py` | ✅ 신규 — stdin WAV → stdout JSON |
| 테스트 | `server/cohere.test.ts` | ✅ **실제 모듈을 import하는 8개 테스트** |
| STT 엔드포인트 | `server/index.js` `POST /api/voice/stt` | ✅ 신규 (raw Float32 PCM) |
| TTS 엔드포인트 | `server/index.js` `POST /api/voice/tts` | ✅ 신규 (기존 `adapters.tts()` 재사용) |

### 처리 흐름

```
브라우저 VAD ──(16kHz mono Float32 PCM)──▶ POST /api/voice/stt
     ├ engine=cohere  → Cohere 클라우드(키 있음)
     │                 → 없으면 AssemblyAI 폴백 → 그것도 없으면 503(안내)
     └ engine=assemblyai → AssemblyAI
                                          ▼ text
POST /api/voice/tts  ◀── { text } ──▶ adapters.tts()
     ├ OpenVoice V2  http://localhost:9090/synthesize  (우선)
     └ ElevenLabs    ELEVENLABS_API_KEY 있을 때 폴백
     → audio/wav (RIFF) 또는 audio/mpeg(MP3)
```

---

## 2. 실제 검증 결과 (실행 로그 기준)

**단위 테스트 — `npx vitest run server/cohere.test.ts` → 8 passed**
- 계약 상수(모델명·엔드포인트·14개 언어·`hi/uk/ru` 부재)
- 키 조회(trim / 빈 값 / 없음)
- WAV 헤더·샘플 변환(2바이트 간격, 클리핑, -0 처리)
- 키 없음 → 요청 전 거부 / multipart(model·language·file=speech.wav) / 429 표면화(키 미노출) / 60초 초과 거부
- `index.js`에 STT·TTS 라우트와 `express.raw` 연결 여부

**서버 기동 + HTTP (포트 8177)**

| 호출 | 결과 |
|---|---|
| `GET /api/health` | **200** |
| `POST /api/voice/stt` (키 없음) | **503** `no speech-to-text provider available (set COHERE_API_KEY or COHERE_LOCAL=1)` |
| `POST /api/voice/stt?lang=hi` | **400** `language-not-supported` (미지원 언어 차단) |
| `POST /api/voice/stt` (비정렬 66바이트) | **400** `body must be raw Float32 PCM` |
| `POST /api/voice/tts` `{}` | **400** `text is required` |
| `POST /api/voice/tts` (프로바이더 없음) | **503** 안내 메시지 |

**성공 경로 검증 (스텁 상호운용)**
- OpenVoice 스텁(:9090) → `POST /api/voice/tts` → **`audio/wav` + RIFF 파일 3,581 bytes** 반환 ✅
  (헤더가 RIFF가 아니면 `audio/mpeg`로 라벨링하는 분기 포함)
- Cohere 스텁(:9191) → 실제 `transcribeCohere()` 호출 → 요청이 **정확히** 이렇게 나감:
  ```
  url      https://api.cohere.com/v2/audio/transcriptions
  auth     Bearer sk-test-123
  model    cohere-transcribe-2.0-nano
  language ko
  file     speech.wav  (audio/wav, RIFF 본문)
  ```
  응답 `{"text":"안녕하세요 마야입니다"}` ✅

**로컬 모드**
- `server/cohere_local.py` 구문 검사 통과, 빈 입력에 대해 `exit=2` + 안내 JSON ✅
- 단, 이 맥북에는 `transformers`/`torch` **미설치** → 로컬 모드는 설치 후 사용 가능(아래 §4).

---

## 3. 정정된 언어 목록 (모델 카드 기준)

[Cohere Transcribe 2.0 Nano 모델 카드](https://huggingface.co/CohereLabs/cohere-transcribe-2.0-nano) 기준 14개:

```
ar de el en es fr it ja ko nl pl pt vi zh
```
> 초안의 `hi`, `uk`, `ru`는 **모델이 지원하지 않는 언어**였습니다. 코드에서 제거하고 테스트로 고정했습니다.

입력: **16 kHz mono**, 오디오는 모델이 채널 평균 처리.

---

## 4. 남은 것 (실제 키/엔진이 필요한 부분)

| 항목 | 필요한 것 | 비고 |
|---|---|---|
| Cohere 클라우드 실전사 | `COHERE_API_KEY` | 요청 형식은 스텁으로 검증 완료. 실제 키만 있으면 동작 |
| 로컬 전사 | `pip install -U "transformers>=4.56" torch soundfile` | 가중치 ~1.8GB. `COHERE_LOCAL=1`로 켬 |
| TTS(Maya 음성) | `OPENVOICE_TTS_URL` 서버 기동(기본 :9090) 또는 `ELEVENLABS_API_KEY` | 엔드포인트·응답 종류는 검증 완료 |
| 참조 음성 | `references/reference_maya.wav` (640KB 확인됨) | OpenVoice 서버가 target_se를 들고 있을 때 사용 |
| 실시간 마이크 루프 | 위 세 가지가 준비되면 브라우저 VAD ↔ 두 엔드포인트로 완결 | 코드 경로는 이미 연결됨 |

### 바로 테스트하는 명령
```bash
# 1) 서버
cd /Users/brianyeon/CodeGPT/openjavis-live
PORT=8080 COHERE_API_KEY=sk-... npm run dev

# 2) STT (16kHz mono float32 PCM 바이트를 그대로 보냄)
curl -X POST "http://localhost:8080/api/voice/stt?engine=cohere&lang=ko" \
  -H "Content-Type: application/octet-stream" --data-binary @speech.f32 -o /tmp/stt.json

# 3) TTS (OpenVoice가 :9090에 떠 있을 때)
curl -X POST http://localhost:8080/api/voice/tts \
  -H "Content-Type: application/json" -d '{"text":"안녕하세요"}' -o /tmp/test.wav
afplay /tmp/test.wav   # macOS 재생
```

---

## 5. 변경 파일 요약

| 파일 | 구분 |
|---|---|
| `server/voice/cohere.ts` | **재작성** (문법 수정, import `.ts` 교정, 로컬 subprocess) |
| `server/voice/cohere-shared.ts` | 언어 목록 교정 |
| `server/cohere_local.py` | 신규 |
| `server/cohere.test.ts` | **재작성** (실제 모듈 import + 엔드포인트 배선 검사) |
| `server/index.js` | `import` 추가 + `/api/voice/stt`·`/api/voice/tts` 추가 |

> 이 저장소는 `@types/node`가 없어 `.ts` 파일에 IDE 타입 경고가 뜰 수 있습니다(원본 `cohere.ts`도 동일).
> **실행에는 영향 없음** — Node는 타입을 벗겨서 실행하고, vitest 8/8 통과로 확인했습니다.
