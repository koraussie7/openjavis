# ToshLLM(AMD GPU)으로 로컬 모델 서빙 — 작은 모델로 빠르게

> 이 MacBook(**Intel i9 / 32GB / AMD Radeon Pro 5300M 4GB**)에서 Ollama 모델을
> **ToshLLM.app 에 번들된 패치된 `llama.cpp`(llama-server)** 로 돌려 AMD Metal GPU
> 가속을 얻는다. Ollama 자체 러너는 Intel Mac 에서 CPU 로 돌아 느리다.
>
> **핵심: "작은 모델로 바꾸기" 와 "ToshLLM 쓰기" 는 택일이 아니다.**
> 작은 모델도 **똑같이 ToshLLM 엔진**으로 돌릴 수 있고, 그게 4GB VRAM 에선 가장 빠르다.

---

## 0. 어떻게 동작하나

```
Ollama 모델 이름  (예: llama3.2:3b)
   └─ manifest → model layer digest → ~/.ollama/models/blobs/sha256-<digest>
        └─ ToshLLM llama-server -m <blob> -ngl <auto>  →  AMD Metal
```

- Ollama 가 이미 받아둔 **GGUF blob 을 그대로** 로드 → 모델 재다운로드 없음.
- `-ngl`(GPU 레이어 수)은 모델 크기로 **자동 추정** (≤3GiB → 99, ≤4.5GiB → 28, 그 이상 → 20).

---

## 1. 실행 — 범용 스크립트 `scripts/start-tosh-llm.sh`

```bash
# Ollama 모델 이름을 주면 그 GGUF blob 을 ToshLLM 엔진으로 서빙 (기본 port 18080)
bash scripts/start-tosh-llm.sh llama3.2:3b
bash scripts/start-tosh-llm.sh qwen3:1.7b        PORT=18081
bash scripts/start-tosh-llm.sh hermes3:8b        # 8B (느림, 아래 표 참고)

# GGUF 파일 직접 지정
bash scripts/start-tosh-llm.sh ~/Models/tosh/Qwen2.5-1.5B-Instruct-Q4_K_M.gguf

# openjavis 와 함께 한 번에 (기본 llama3.2:3b)
npm run up
LOCAL_MODEL=hermes3:8b npm run up                # 모델 바꿔서 통합 실행
LIST_OLLAMA=1 bash scripts/start-tosh-llm.sh     # Ollama 모델 목록 보기
```

`scripts/start-tosh-llm.sh` 옵션(env):

| env | 기본 | 의미 |
|---|---|---|
| `PORT` | 18080 | OpenAI 호환 API 포트 |
| `NGL` | 자동 | GPU 레이어 수 (미지정 시 모델 크기로 추정) |
| `CTX` | 2048 | 컨텍스트 (KV 캐시 절약) |
| `PARALLEL` | 1 | 동시 슬롯 수 |
| `ALIAS` | 입력 이름 | OpenAI `model` 값 |
| `MODEL` | — | 위치 인자 대신 GGUF 경로 직접 |

> `start-hermes-llm.sh` 는 이 범용 스크립트의 얇은 래퍼(하위 호환)다.

---

## 2. 실측 — 모델별 속도 (이 맥북, AMD Metal, `start-tosh-llm.sh`)

| 모델 | `-ngl` | 생성 속도 | 비고 |
|---|---|---|---|
| **llama3.2:3b** | 99 (전부 GPU) | **17~47 tok/s** | **권장 (균형, 안정)** |
| qwen3:1.7b | 99 | ~43 tok/s | `/no_think` 없으면 빈 응답(추론 모델) |
| Qwen2.5-1.5B (GGUF) | 99 | ~33 tok/s | 한국어 보통 |
| hermes3:8b | 28 | **~4 tok/s** | 8B > 4GB VRAM, 느림 |

- **작은 모델(1.5B~3B)은 전부 GPU(`-ngl 99`)에 올라가 17~47 tok/s** 로 대화에 충분.
- **8B(hermes)는 4.3GB > 4GB VRAM** 이라 일부 레이어가 CPU 로 가 ~4 tok/s 로 떨어진다.

`llama-bench` 로 본 hermes 8B 의 `-ngl` 스윕(참고): 24→4.8, **28→6.3(최적)**, 32→2.9, 99→2.5 tok/s.
(8B 는 전체 GPU(`99`)가 오히려 느림 — VRAM 초과. 그래서 28 이 최적.)

> 투기적 디코딩(draft=Qwen1.5B)도 시험: hermes 8B + draft = 2.84 tok/s 로 **오히려 느려짐**.
> 4GB VRAM 에선 draft 모델까지 올릴 여유가 없어 이득 없음.

---

## 3. openjavis 연결 (.env) — 기본 llama3.2:3b

라우터(`server/adapters.js` `routeLLM`)의 **로컬 슬롯**:

```bash
LLM_LOCAL_BASE_URL=http://127.0.0.1:18080/v1
LLM_LOCAL_MODEL=llama3.2
LLM_LOCAL_API_KEY=local
LLM_LOCAL_GRACE_MS=800          # 3B 는 빠름(첫 토큰 <1s)
LLM_CLOUD_TIMEOUT_MS=8000
OPENROUTER_API_KEY=sk-or-v1-...  # 클라우드 = 최종 답변
LLM_MODEL=openai/gpt-4o-mini
```

- `/api/health` → `"llm":"local+cloud"`
- **short 요청** → llama3.2:3b 로 즉답(빠름)
- **long 요청** → 로컬(스트리밍 첫 토큰 → interim) ∥ 클라우드(최종).
  로컬은 **스트리밍**으로 호출되어 첫 content 청크가 오면 즉시 interim 을 흘려보낸다(진짜 첫토큰 지연).

### 실측 (실제 세션 /ws, llama3.2:3b 로컬 + OpenRouter 클라우드)

```
[7035ms] -> user(long): 이 코드에서 버그 원인을 분석하고…
[8468ms] line phase=interim "코드"          ← 로컬 첫 토큰 (~1.4s)
[9277ms] line phase=final   "코드를 보여주시면 분석해드릴게요…"  ← 클라우드 최종
```

→ interim(로컬 프리뷰) 과 final(클라우드 최종) 둘 다 정상 출력.

> hermes 8B 를 쓰려면 `.env` 를 `LLM_LOCAL_MODEL=hermes`, `LLM_LOCAL_GRACE_MS=3000` 으로.
> (단, 8B 라 interim 이 grace 를 넘겨 클라우드 최종만 나올 수 있음.)

---

## 4. 모델 선택 가이드

| 원하는 것 | 모델 | 명령 |
|---|---|---|
| **빠른 대화 (권장)** | llama3.2:3b | `bash scripts/start-tosh-llm.sh llama3.2:3b` |
| 더 가볍게 | qwen3:1.7b | `... qwen3:1.7b` (프롬프트에 `/no_think`) |
| 한국어 1.5B | Qwen2.5-1.5B GGUF | `... ~/Models/tosh/Qwen2.5-1.5B-Instruct-Q4_K_M.gguf` |
| hermes 품질(느림) | hermes3:8b | `... hermes3:8b` |

> "hermes3 의 3B 급" 을 원하면 해당 GGUF 를 받아 `MODEL=` 또는 위치 인자로 넘기면 된다.
> 현재 Ollama 에는 hermes 8B 만 있음.

---

## 5. 검증 명령

```bash
curl -s localhost:18080/v1/models            # -> llama3.2 (또는 선택 모델)
curl -s localhost:8181/api/health            # -> llm: local+cloud
node scripts/probe-dual-route-ws.mjs ws://127.0.0.1:8181/ws lyra-ko
```
