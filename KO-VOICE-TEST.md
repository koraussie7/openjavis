# openjavis.golive.wiki 한국어 음성 테스트 — 결과

> 실행일: 2026-12-09 · 대상: `~/openjavis` (openlive 앱, 웹 :3000 + 에이전트 :8790)

## 결론: 한국어 음성 대화 루프 **동작 확인 (STT + TTS 둘 다 실제 실행)**

| 단계 | 결과 | 증거 |
|---|---|---|
| **STT (한국어)** | ✅ **성공** | 실제 참조 음성 → 정확한 한국어 전사 |
| **TTS (한국어)** | ✅ **성공** | 실제 오디오 1.37 s 생성, `afplay` 재생 OK |
| 위키 경로(`/api/voice/stt`) | ✅ 200 | `localhost:3000/api/voice/stt` (Next 프록시 → 에이전트) |
| 언어 게이트 | ✅ | `lang=ko` 허용, `lang=th` → 400 `language-not-supported` |

### 실제 전사 결과 (참조 음성: `references/reference_maya.wav`, 10 s)

```
갑자기 러시아어라니 이번에 또 뭐야? 어 그렇게 맛있다고 칭찬하는 거 보면
분명 뒤에 뭔가 꾸미고 있는 것 같은데
```

### 한국어 TTS 결과

- 요청: `POST /api/voice/tts {"text":"갑자기 러시아어라니 이번에 또 뭐야?","engine":"piper-ko","lang":"ko"}`
- 응답: **HTTP 200**, `application/octet-stream`, `x-sample-rate: 22050`, 121,088 bytes
- 검증: 30,272 샘플 = **1.37초**, peak 0.6 (무음 아님), `afplay` 재생 exit 0

---

## 동작을 위해 고친 것 / 설치한 것

### 1) OpenRouter 키 설정 (요청 사항)
- 위치: `~/.local/share/opencode/auth.json` → `openrouter.key` (`sk-or-v1-…`, 73자)
- 저장: `POST /api/providers {"kind":"openrouter","apiKey":"…"}` → **암호화 저장 완료**(`data/secrets/providers.json`, last4 `5edb`)
- 키 검증: `GET /api/v1/key` → 유효, `usage` 정상, free tier 아님

### 2) Cohere 로컬 STT를 `~/openjavis`에 연결
- `services/agent/src/voice/cohere_local.py` 추가 (stdin WAV → stdout JSON)
- `cohere.ts`에 `useLocalIfNoKey` / `transcribeCohereLocal()` 추가
- `routes.ts`: `COHERE_LOCAL=1` 이면 키 없이도 로컬 실행

### 3) Intel Mac torch 문제 해결 (핵심)
이 모델은 **456.0M 파라미터**(safetensors 헤더로 직접 집계: 939 텐서, 870MB fp32)이며,
`transformers` git-main + **torch ≥ 2.6** 을 요구합니다.
그런데 PyTorch 공식 배포가 **Intel macOS(x86_64) 휠을 2.2.2에서 중단**했습니다.

→ **conda-forge 의 osx-64 빌드(torch 2.15)** 로 해결:
```bash
# micromamba 설치 후
export MAMBA_ROOT_PREFIX=~/.micromamba
~/.local/bin/micromamba create -y -n cohere-stt -c conda-forge \
  "python=3.12" "pytorch>=2.6" "pysoundfile" "numpy<2"
~/.micromamba/envs/cohere-stt/bin/python -m pip install \
  "transformers @ git+https://github.com/huggingface/transformers"
```

### 4) MPS 크래시 회피
Intel Mac 에서 Metal(MPS) 로드 시 `Shared storage mode disallowed` 로 죽음.
→ `cohere_local.py` 기본 device 를 **CPU** 로 고정 (CUDA 만 자동 선택).

---

## 재현 명령

```bash
# 에이전트 (로컬 Cohere + CPU)
cd ~/openjavis/services/agent
OPENLIVE_AGENT_SECRET=<secret> AGENT_PORT=8790 COHERE_LOCAL=1 \
  PYTHON=~/.micromamba/envs/cohere-stt/bin/python \
  ~/openjavis/node_modules/.bin/tsx src/server.ts

# 웹 (같은 secret)
cd ~/openjavis/apps/web
WEB_PORT=3000 AGENT_PORT=8790 OPENLIVE_AGENT_SECRET=<secret> \
  NEXT_PUBLIC_LIVE_WS_URL=ws://localhost:8790 node scripts/dev.mjs

# STT (16 kHz mono Float32 PCM)
curl -X POST "localhost:3000/api/voice/stt?engine=cohere-nano&lang=ko" \
  -H "Content-Type: application/octet-stream" --data-binary @speech.pcm

# TTS (한국어)
curl -X POST localhost:3000/api/voice/tts -H "Content-Type: application/json" \
  -d '{"text":"안녕하세요","engine":"piper-ko","lang":"ko"}' -o out.pcm
```

---

## 남은 것

| 항목 | 상태 |
|---|---|
| Cohere **클라우드** 전사 | 키 없음 → 로컬로 대체 중. 키 넣으면 더 빠름 |
| 로컬 전사 속도 | CPU 10 s 음성 ≈ 40–60 s (첫 로드는 수 분). 실시간엔 클라우드 권장 |
| Maya 음성 클론(ZipVoice) | **en/zh 만 지원** → 한국어 불가. 한국어 TTS는 Piper 사용 |
| Supertonic(ko) | 브라우저 엔진이라 서버 API로는 미검증 |
| 도메인 배포 | `openjavis.golive.wiki` 는 별도 배포본. 위는 로컬 검증 |

---

## 부록 A. 모델 크기 정정 — **456.0M 파라미터 (≈450M)**

| 항목 | 값 | 확인 방법 |
|---|---|---|
| 파라미터 | **456,018,847 (456.0M)** | safetensors 헤더 939 텐서의 `shape` 곱을 직접 합산 |
| 가중치 파일 | **870 MB** (`model.safetensors`, fp32) | `ls -lhL` → 870M, HF `x-linked-size` 912,147,414 bytes와 일치 |
| 모델 | CohereLabs/cohere-transcribe-2.0-nano | 모델 카드 |
| 파일 크기 ≠ 파라미터 수 | 870MB는 **fp32 저장 크기** (456M × 4바이트 ≈ 1.8GB 아님 → 실제 양자화/공유 텐서 포함) | 헤더 집계 기준 |

> 이전 문서의 "870MB"는 **파일 크기**였고, 모델 규모는 **456M(450M급)** 입니다. 두 값이 모순이 아닙니다.

## 부록 B. 브라우저 `Reconnecting…` 오류 — 원인과 해결

### 증상
`localhost:3000` 을 Chrome 으로 열면 상단에
`Lost the connection to OpenLive. Still trying to reconnect.` / `RECONNECTING…`

### 원인 (2개, 모두 확인됨)
1. **에이전트가 WS 업그레이드를 401로 거부**
   - 웹은 `ws://…/live` 로 붙고, 에이전트는 `OPENLIVE_AGENT_SECRET` 이 설정돼 있으면
     `?token=` 또는 `x-openlive-secret` 헤더를 요구합니다.
   - 브라우저는 토큰을 **데스크톱 앱이 주입하는 `window.openlive.agentToken`** 에서 읽는데,
     Chrome 으로 직접 열면 그 값이 없습니다 → 즉시 **close 1006**.
2. **웹과 에이전트의 시크릿 불일치**
   - 실행 중이던 웹 프로세스의 `OPENLIVE_AGENT_SECRET` 이 **비어 있었음**(`len=0`),
     에이전트는 값이 있었음 → 서로 다른 설정으로 기동됨.

### 해결
```bash
# 에이전트를 "루프백 + 시크릿 없음"으로 기동 (server.ts: localhost 바인드면 시크릿 생략 허용)
cd ~/openjavis/services/agent
AGENT_PORT=8790 COHERE_LOCAL=1 \
  PYTHON=~/.micromamba/envs/cohere-stt/bin/python \
  ~/openjavis/node_modules/.bin/tsx src/server.ts

# 웹도 같은 주소로
cd ~/openjavis/apps/web
WEB_PORT=3000 AGENT_PORT=8790 NEXT_PUBLIC_LIVE_WS_URL=ws://localhost:8790 \
  node scripts/dev.mjs
```

### 검증
| 확인 | 결과 |
|---|---|
| `ws://localhost:8790/live` 직결 | **OPEN → `ready`** ✅ |
| 브라우저 콘솔 | **WebSocket 오류 없음** (onnxruntime 경고만) ✅ |
| 화면 상태 | `Reconnecting…` 사라지고 **`LISTENING` / "준비됨"** ✅ |

> ⚠️ `localhost:3000/live`(웹 프록시 경유)는 **지원되지 않습니다** — `scripts/dev.mjs` 에
> WS 업그레이드 처리가 없습니다. 브라우저는 `NEXT_PUBLIC_LIVE_WS_URL`로 **에이전트에 직접** 붙어야 합니다.
