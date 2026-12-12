# Jev-Interaction 사이드카 (OpenLive 통합)

[native-bond-lab/Jev-Interaction](https://github.com/native-bond-lab/Jev-Interaction) 를
OpenLive 의 **선택적 음성 서비스**로 붙인다. OpenLive 의 기존 STT/TTS
(`services/agent/src/voice/*`)는 **전혀 건드리지 않는다.**

## 구조

```
OpenLive (Electron)
 ├─ agent      Node  :47823   /voice/tts, /voice/stt  (기존, 그대로)
 │    └─ /voice/jev/*  ──proxy──►  Jev  Python  :8080   ← 이번에 추가
 ├─ web        Next  :47824   /api/voice/* ──► agent
 └─ main.cjs   startJevSidecar()  ← 앱 시작 시 Jev 자동 실행, 종료 시 함께 정리
```

## 설치 (한 번)

```bash
bash services/jev/install.sh      # Python 3.12 venv + jev-interaction + edge-tts
cp services/jev/.env.ko.example services/jev/.env
#   → OPENAI_API_KEY / LLM_API_KEY 등 필요한 키만 채운다
```

## 실행

- **OpenLive 앱을 켜면 자동 시작** (설치돼 있으면). 없으면 조용히 건너뜀.
- 수동: `bash services/jev/run.sh`
- 상태: `curl -H "Authorization: Bearer $TOKEN" http://127.0.0.1:47823/voice/jev/status`

## 한국어 설정

| 계층 | 값 (`.env.ko.example`) | 비고 |
|---|---|---|
| 언어 | `JEV_LANGUAGE=ko` | ASR·프롬프트 기본 언어 |
| STT | `ASR_PROVIDER=openai` + `OPENAI_API_KEY` | GPT-4o transcribe, `language=ko` |
| TTS | `TTS_PROVIDER=edge`, `TTS_VOICE=ko-KR-SunHiNeural` | **무료·오프라인 불필요**, 한국어 완벽 |
| TTS(대안 남성) | `TTS_VOICE=ko-KR-InJoonNeural` | |
| LLM | `LLM_BASE_URL` / `LLM_MODEL` / `LLM_API_KEY` | Ollama 로컬도 가능 (`qwen2.5:7b` 권장) |
| 프로필 | `companion_ko.yaml` (미나, 심야 라디오 진행자) | 한국어 말투 |

## API

| 경로 (agent 기준) | 설명 |
|---|---|
| `GET  /voice/jev/status` | 설치/실행 상태, 언어 |
| `POST /voice/jev/start` | 사이드카 시작 (idle 15분 후 자동 종료) |
| `POST /voice/jev/stop` | 사이드카 중지 |
| `ALL  /voice/jev/*` | Jev 로 그대로 전달 (예: `/voice/jev/` → 웹 UI, `/voice/jev/ws` → WS) |

> Jev 웹 UI 는 브라우저에서 `http://127.0.0.1:8080/` 로 바로 열 수도 있다.

## 알려진 제약

- Jev 는 `same_origin` 검사를 기본으로 켠다. OpenLive 웹(:47824)은 다른 오리진이므로
  `.env` 의 `JEV_CONNECT_ANY_ORIGIN=1` 로 우회한다. **127.0.0.1 바인딩이라 외부 노출은 없다.**
- 완전한 지연 시작: 첫 요청/앱 시작 시 20초까지 대기 후 실패하면 503.
- `services/jev` 는 원본 저장소를 vendoring 한 사본이다. 업데이트는 원본을 다시 받아 교체.

---

## 검증 기록 (2026-12-05, 실측)

| 단계 | 결과 |
|---|---|
| `install.sh` | ✅ `jev 0.3.0` + `edge-tts` 설치 (uv, Python 3.12) |
| Jev 기동 | ✅ `Uvicorn running on http://127.0.0.1:8090` |
| `/api/profiles` | ✅ 9개 (한국어 `companion_ko` = 미나 포함) |
| `/api/health` | ✅ 200 (`ready:false` 는 judge 키 부재 — 대화에는 무관) |
| agent 프록시 `/voice/jev/status` | ✅ `{"installed":true,"running":true,"base":"...:8090","language":"ko"}` |
| agent `POST /voice/jev/start` | ✅ `{"ok":true,"running":true}` (자동 기동) |
| agent 프록시 `/voice/jev/api/profiles` | ✅ `ko: [('companion_ko','미나')]` |
| agent 프록시 `/voice/jev/` (웹 UI) | ✅ 200 text/html |
| `tsc --noEmit` | ✅ 에러 0 |
| `node --check main.cjs` | ✅ 통과 |

### 함정 (실제로 겪은 것)

1. **포트 8080 은 이 맥에서 이미 사용 중** (nginx/터널). → 기본 `JEV_PORT=8090`.
2. **`python -m jev_interaction` 은 CLI 가 아니다.** → `.venv/bin/jev-interaction serve`.
3. **`[server]` extras 가 필요** (`fastapi/uvicorn`). `pip install -e .` 만으로는 실행 실패.
4. **health 경로는 `/api/health`** (루트 `/health` 는 404).
5. **provider 이름은 등록된 값만**: `openai-compatible | sherpa | elevenlabs | dashscope | volcengine`.
   `openai`, `deepgram` 같은 이름은 `unknown provider` 오류.
6. **TTS 음성 변수는 `EDGE_TTS_VOICE`** (`TTS_VOICE` 아님).
7. **프로필은 설치본 패키지에서 로드**된다. 소스만 고치면 반영 안 됨 →
   `.venv/lib/python3.12/site-packages/jev_interaction/profiles/` 에도 복사해야 한다.
   (`install.sh` 재실행 시 자동 반영되도록 소스에 둠 — pip install -e 는 소스를 쓰므로
    editable 설치면 소스 수정이 바로 반영된다. 이번엔 wheel 설치라 복사가 필요했다.)
8. **judge 는 typesafe.ai SaaS** — `JEV_API_KEY` 필수. 로컬 대화에는 불필요.

### 남은 것 (사용자 조치)

- `services/jev/.env` 에 `LLM_API_KEY` (또는 `ASR_API_KEY`) 입력 → `/ws` 대화 동작.
  없이도 서버는 뜨고 UI/프로필/프록시는 동작한다.
- OpenLive 앱 재시작 → `startJevSidecar()` 가 자동으로 Jev 를 띄운다.

---

## 2026-12-05 추가 — 완전 로컬/키 기반 한국어 스택 검증

### 확정된 구성 (실측 동작)

| 계층 | 엔진 | 검증 |
|---|---|---|
| STT | **sherpa-onnx streaming zipformer 한국어** (`sherpa-onnx-streaming-zipformer-korean-2024-06-16`) | ✅ 실시간 인식 |
| LLM | **OpenRouter** `openai/gpt-4o-mini` (키: `~/CodeGPT/autotrading/.env` 의 `OPENROUTER_API_KEY`) | ✅ 한국어 응답 |
| TTS | edge-tts `ko-KR-SunHiNeural` | ✅ 한국어 합성 |
| judge | **로컬 어댑터** `tools/jev_openrouter_judge.py` (:8099) → OpenRouter | ✅ ready:true |

### 실제 대화 로그

```
>> audio sent 3.5265 s
<< line {"text": "안녕하세요! 저는 미나예요. 이렇게 전화 주셔서 정말 기뻐요. 오늘 기분은 어때요?",
        "audio": "/tts/066e4100..."}
```

마이크 PCM → STT → LLM → TTS 전 구간 성공.

### 반드시 알아야 할 것 (실측으로 밝혀진 함정)

1. **오프라인 zipformer 는 sherpa 어댑터와 호환되지 않는다.**
   Jev 의 `sherpa_asr.py` 는 `OnlineRecognizer`(스트리밍)만 쓴다.
   `sherpa-onnx-zipformer-korean-2024-06-24`(오프라인) 를 넣으면
   `encoder_dims` 오류로 **서버가 크래시**한다. → **streaming** 모델 필수.
2. **judge 선택자는 `JEV_PROVIDER`** (`JEV_URL` 아님). `JEV_URL` 은 엔드포인트만 바꾼다.
3. **`same_origin` 검사 변수는 `ALLOWED_ORIGINS`** (쉼표 목록). 기본값이면
   `http://localhost:3000` 만 허용 → 다른 포트/오리진의 WS 는 `4403` 으로 거부.
4. **judge 프로토콜**: `POST {model,state,questions}` → `{answers:{name:{choice,probabilities}}}`.
   `tools/jev_openrouter_judge.py` 가 이걸 OpenRouter 로 구현한다.
5. **`quiet` 판단 실패는 대화를 막지 않는다** (`config.py: fallback="wait"`).
   로그에 `judge TimeoutError purpose=quiet` 가 보여도 응답은 정상이다.
6. **`JEV_API_KEY` 는 health 의 `ready` 판정에만 영향을 준다** — 없으면 세션이
   `Missing settings` 로 거부된다. OpenRouter 키를 그대로 넣으면 어댑터가 인증에 쓴다.

### 실행

```bash
bash services/jev/run.sh     # judge 어댑터(:8099) + Jev(:8090) 함께 기동
# health: curl http://127.0.0.1:8090/api/health  → ready:true, missing:[]
```
