# Qwen3-TTS (CustomVoice) — openjavis 실 앱 모드(real app mode) TTS 연동 가이드

> `Qwen/Qwen3-TTS-12Hz-1.7B-CustomVoice`를 openjavis(jev-interaction-clone-2)의 **실제 앱 모드**(`JEV_MODE=full`) TTS 백엔드로 쓰는 방법입니다.
> 앱 코드는 한 줄도 고치지 않고, 기존 OpenVoice TTS HTTP 계약(`/synthesize`)과 **동일한** Python TTS 서버를 띄운 뒤 `OPENVOICE_TTS_URL`만 가리키면 됩니다.

---

## 0. 어떻게 동작하나

```
브라우저/앱  (tts(text, voiceId))
   └─ server/adapters.js  ttsOpenVoice()
        └─ POST {OPENVOICE_TTS_URL}/synthesize  {text, lang, voice_ref}
             └─ [Qwen3-TTS 서버]  Qwen3TTSModel.generate_custom_voice(...)
                  └─ { wav_b64, content_type, duration_s, bytes }
```

앱의 `server/adapters.js`는 이미 `OPENVOICE_TTS_URL`이 설정되면 ElevenLabs보다 우선해 로컬 TTS 서버를 부릅니다(`tts()` 함수, `server/adapters.js` ~806~828줄). 따라서 Qwen3-TTS를 이 계약에 맞추면 **앱 코드 무변경**으로 실 앱 모드에서 사용 가능합니다.

---

## 1. 서버 파일

`server/qwen3_tts_server.py` — `qwen-tts` 패키지의 `Qwen3TTSModel`을 감싸 `/synthesize`, `/tts`, `/health`를 제공합니다.

주요 엔드포인트 (기존 `server/lyra_tts.py`와 동일한 계약):

| 엔드포인트 | 요청 | 응답 |
|---|---|---|
| `POST /synthesize` | `{ text, lang?, voice?/speaker?/voice_ref? }` | `{ wav_b64, content_type, duration_s, bytes }` |
| `POST /tts` | `{ text, lang? }` | `audio/wav` (raw) |
| `GET /health` | — | `{ status, model, speakers }` |

화자(CustomVoice speaker)는 요청의 `voice` / `speaker` / `voice_ref` 중 하나로 지정하며, 미지정 시 `OPENVOICE_TTS_VOICE` 환경변수 또는 모델의 첫 지원 화자를 사용합니다.

지원 언어: Chinese, English, Japanese, Korean, German, French, Russian, Portuguese, Spanish, Italian (`language="Auto"`로 자동 감지도 가능)

지원 화자 예시: Vivian, Serena, Uncle_Fu, Dylan, Eric, Ryan, Aiden, Ono_Anna, Sohee 등 (`--list-speakers` 또는 `/health`로 확인)

> 참고: 이 모델은 **PyTorch CPU 전용**으로 이 Intel Mac에서는 GPU 가속 없이 동작하므로, 실시간 대화보다는 문장 단위 합성에 적합합니다(지연이 클 수 있음).

---

## 2. 설치

제공된 설치 스크립트 사용(권장):

```bash
cd /Users/brianyeon/CodeGPT/jev-interaction-clone-2
bash scripts/setup-qwen3-tts.sh
```

이 스크립트는 `.venv-qwen-tts`를 만들고 `qwen-tts soundfile aiohttp numpy`를 설치합니다.

**검증된 설치 환경 (이 저장소에서 확인함):**

Python 3.11.15 별도 venv에서 아래 순서로 설치하면 `qwen-tts`가 깨끗이 설치되고 임포트됩니다(`scipy`가 numpy 1.x 호환 버전으로 자동 조정됨). 최초 임포트 시 약 15초가 소요되며(모델 로드는 서버 시작 시 한 번만), 이후는 정상 속도입니다.

```bash
python3.11 -m venv .venv-qwen-tts
. .venv-qwen-tts/bin/activate
pip install --upgrade pip
pip install "numpy<2" "soundfile" "aiohttp" "qwen-tts"
# 확인
python -c "import qwen_tts; from qwen_tts import Qwen3TTSModel; print('IMPORT_OK')"
```

선택 사항: 더 빠른 추론을 원하면 `pip install flash-attn --no-build-isolation` (미설치 시 수동 PyTorch 버전으로 동작, 경고만 출력됨).

> 참고: 기존 저장소의 Python 3.12 venv에서는 `torch 2.2.2`·`scipy 1.18.1`·`numpy` 간 버전 충돌(`np.long`/`_ARRAY_API`)로 `qwen_tts` 임포트가 원활하지 않을 수 있으므로, 위 Python 3.11 별도 venv 사용을 권장합니다. CUDA가 있는 리눅스 머신이라면 가장 안정적입니다.

모델 가중치는 `Qwen3TTSModel.from_pretrained(...)` 호출 시 허깅페이스에서 다운로드됩니다(서버 기동 시 한 번, 네트워크 필요).

---

## 3. 서버 실행

```bash
cd /Users/brianyeon/CodeGPT/jev-interaction-clone-2
. .venv-qwen-tts/bin/activate

# 모델 서버 기동 (기본 포트 9090; 앱과 충돌 없도록 9091 권장)
QWEN3_TTS_MODEL="Qwen/Qwen3-TTS-12Hz-1.7B-CustomVoice" \
OPENVOICE_TTS_VOICE="Vivian" \
OPENVOICE_TTS_LANG="ko" \
python server/qwen3_tts_server.py --server --port 9091
```

CLI로 단건 테스트:

```bash
python server/qwen3_tts_server.py "안녕하세요, 반갑습니다." --lang ko --voice Vivian -o out.wav
python server/qwen3_tts_server.py --list-speakers
```

헬스 체크:

```bash
curl http://localhost:9091/health
```

---

## 4. 실 앱 모드 적용 (앱 코드 무변경)

`.env` (또는 실행 셸 환경)에 추가:

```env
JEV_MODE=full
OPENVOICE_TTS_URL=http://localhost:9091
OPENVOICE_TTS_VOICE=Vivian
OPENVOICE_TTS_LANG=ko
# ElevenLabs 키가 있어도 OPENVOICE_TTS_URL이 응답하면 로컬 Qwen3-TTS가 우선 사용됨
```

앱을 재시작하면 `server/adapters.js`의 `tts()`가 ElevenLabs 대신 `http://localhost:9091/synthesize`를 호출합니다. `OPENVOICE_TTS_URL=off`로 하면 로컬 TTS를 건너뛰고 ElevenLabs로 폴백됩니다.

---

## 5. 검증 체크리스트

- [ ] `.venv-qwen-tts`에서 `import qwen_tts; from qwen_tts import Qwen3TTSModel`이 에러 없이 동작
- [ ] `python server/qwen3_tts_server.py --list-speakers`로 지원 화자 출력
- [ ] `curl -X POST http://localhost:9091/synthesize -H 'Content-Type: application/json' -d '{"text":"안녕하세요","lang":"ko","voice":"Vivian"}'` → `wav_b64` 포함 JSON 응답
- [ ] `.env`에 `OPENVOICE_TTS_URL=http://localhost:9091` 설정 후 앱 재시작, TTS 재생 확인

---

## 참고

- 모델 카드: https://huggingface.co/Qwen/Qwen3-TTS-12Hz-1.7B-CustomVoice
- 기존 TTS 계약 구현체: `server/lyra_tts.py` (`/synthesize`, `/tts`, `/health`)
- 앱 측 TTS 어댑터: `server/adapters.js` `ttsOpenVoice()` / `tts()` (~784~828줄)
- 설치 스크립트: `scripts/setup-qwen3-tts.sh`
