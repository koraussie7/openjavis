# ToshLLM 테스트 결과 보고서

> 대상: [engeldlgado/toshllm](https://github.com/engeldlgado/toshllm) v0.88.2
> Intel Mac + AMD GPU에서 로컬 LLM을 Metal 가속으로 돌리는 네이티브 macOS 앱.
> 테스트 일자: 2026-12-06 / 테스트 머신: MacBook Pro 16,1

---

## 0. 결론 요약

| 항목 | 결과 |
|---|---|
| 내 맥북 호환성 | ✅ **정확히 타겟** (Intel Mac + AMD Radeon Pro 5300M) |
| 설치 | ✅ DMG 설치 성공 (`/Applications/ToshLLM.app`, v0.88.2) |
| AMD GPU 인식 | ✅ Metal로 `AMD Radeon Pro 5300M` 정상 인식 |
| OpenAI 호환 API | ✅ `/v1/chat/completions` 정상 동작 |
| GPU vs CPU 속도 | ✅ **생성 3.2배 / 프롬프트 5.1배** 빠름 |
| 프로젝트 듀얼 라우터 연동 | ✅ interim→final 병렬 라우팅 실서버로 검증 |

**핵심 수치 (Qwen2.5-1.5B Q4_K_M):**

| 백엔드 | 프롬프트 처리 (pp128) | 생성 (tg64) |
|---|---|---|
| **Metal (AMD GPU)** | **954.75 tok/s** | **77.07 tok/s** |
| CPU only | 188.23 tok/s | 24.02 tok/s |
| 배속 | **5.1×** | **3.2×** |

> 기존 Ollama(CPU 추론)에서 5~13 tok/s 였던 것이, ToshLLM(AMD Metal)에서는 **~77 tok/s**.
> 이 프로젝트의 "짧은 즉답 + 긴 요청 프리뷰"에 충분히 실용적인 속도.

---

## 1. 테스트 환경

```
Model Name    : MacBook Pro
Model ID      : MacBookPro16,1
CPU           : Intel Core i9-9980HK @ 2.40GHz (8-core)
RAM           : 32 GB
GPU           : AMD Radeon Pro 5300M (4 GB, Metal 3) + Intel UHD 630
macOS         : 26.6.2
AVX2          : 지원 (일반 DMG 사용 가능, -noavx2 불필요)
```

- 디스크 여유: ~73 GiB (모델 1개 받기 충분)
- 포트 8080은 **nginx가 점유 중** → ToshLLM 기본 API 포트(8080)와 충돌. 테스트는 `--port 18080` 사용.

---

## 2. 설치

- 릴리스: `v0.88.2` (2026-11-26)
- 받은 파일: `ToshLLM-v0.88.2.dmg` (126 MB, 노치/서명됨)
- `-noavx2` 빌드는 이 CPU에 불필요( AVX2 지원 확인).

```bash
hdiutil attach ~/Downloads/ToshLLM-v0.88.2.dmg
cp -R /Volumes/ToshLLM/ToshLLM.app /Applications/
xattr -dr com.apple.quarantine /Applications/ToshLLM.app   # Gatekeeper 통과
```

- 앱 내부에 **패치된 `llama.cpp` 엔진**이 번들됨:
  `/Applications/ToshLLM.app/Contents/Resources/bin/llama-server` (+ `llama-bench`)

---

## 3. AMD GPU(Metal) 인식 확인

`llama-server` 기동 로그:

```
ggml_metal: device 0: AMD Radeon Pro 5300M (peer group 0, not bridged)
            probed SIMD-group width = 32 (32 = Apple/AMD RDNA, 64 = AMD GCN/Vega)
I common_params_fit_impl: macOS dGPU (MTL0): calibrating default fit target 1024 -> 320 MiB
W resolve_fused_ops: Flash Attention not supported, set to disabled
I srv server_run_i: model loaded
```

- ✅ AMD Radeon Pro 5300M을 Metal 디바이스로 인식
- ⚠️ 이 GPU에서는 **Flash Attention 미지원**으로 자동 비활성(정상 동작엔 문제 없음, 속도만 일부 손해)

---

## 4. 벤치마크 (llama-bench, 반복 2회)

```bash
BIN=/Applications/ToshLLM.app/Contents/Resources/bin/llama-bench
$BIN -m Qwen2.5-1.5B-Instruct-Q4_K_M.gguf -ngl 99 -p 128 -n 64 -r 2   # GPU
$BIN -m Qwen2.5-1.5B-Instruct-Q4_K_M.gguf -ngl 0  -p 128 -n 64 -r 2   # CPU
```

| backend | test | t/s |
|---|---|---|
| MTL,BLAS (`-ngl 99`) | pp128 | 954.75 ± 0.64 |
| MTL,BLAS (`-ngl 99`) | tg64 | 77.07 ± 0.13 |
| CPU (`-ngl 0`) | pp128 | 188.23 ± 1.99 |
| CPU (`-ngl 0`) | tg64 | 24.02 ± 1.07 |

→ GPU 오프로딩(`-ngl 99`)이 확실히 이득. **모델 전체를 GPU에 올리는 것이 최선**(1.5B Q4는 ~935 MiB로 4GB VRAM에 충분).

---

## 5. OpenAI 호환 API 테스트

```bash
llama-server -m Qwen2.5-1.5B-Instruct-Q4_K_M.gguf -ngl 99 \
             --port 18080 -c 4096 --alias local-qwen
```

- `GET /v1/models` → `local-qwen` 노출 ✅
- `POST /v1/chat/completions` 한국어 대화 정상 응답 ✅

```jsonc
// 응답 예
"저도 그런时期를 많이 겪었어. 잠이 안 들 때는 참 답답하지..."
// usage: completion_tokens 47, prompt_tokens 53
```

> 1.5B 모델이라 한국어에 간혹 중국어/오탈자 섞임(`时期`). **짧은 즉답/프리뷰용으로는 충분**하나,
> 한국어 품질이 중요한 최종 답변은 클라우드로 넘기는 현재 라우팅 설계와 잘 맞음.

---

## 6. 프로젝트 듀얼 라우터 연동 검증

`server/adapters.js`의 `routeLLM()`을 **실제 ToshLLM 서버(로컬)** + 모의 클라우드로 통합 테스트.
환경: `LLM_LOCAL_BASE_URL=http://127.0.0.1:18080/v1`, `LLM_LOCAL_GRACE_MS=2500`, `LLM_CLOUD_TIMEOUT_MS=6000`.

```
[interim @1558ms] (ToshLLM local) "네, 코드 버그를 분석하고 수정해줄게요. 필요한 정보나 코드를 제공해주세요."
[final   @2031ms] (cloud)         "[CLOUD] 최종 답변입니다."
```

- ✅ **long 요청**: 로컬(ToshLLM)이 1.56s에 프리뷰(interim) → 클라우드가 최종(final)으로 교체
- ✅ `classify("이 코드 버그 원인 분석하고 고쳐줘")` → `long`
- ⚠️ 관찰: 로컬 응답 지연이 `LLM_LOCAL_GRACE_MS`(기본 600ms)보다 길면 interim이 안 뜸.
  - 이 머신에서 1.5B 첫 응답이 ~1.5s → **grace를 1500~2500ms로 올리거나, 스트리밍(`stream:true`)으로 첫 토큰을 잡아야** interim이 자연스럽게 나옴.

---

## 7. 적용 완료 (이 맥북 기준)

`.env`에 로컬 라우팅을 연결했고, 실제 프로젝트 서버(`node server/index.js`)를 띄워
`/api/health`가 `"llm":"local+cloud"`를 보고하는 것을 확인했다.

```bash
# .env — 듀얼 라우팅 (적용됨)
LLM_LOCAL_BASE_URL=http://127.0.0.1:18080/v1   # ToshLLM llama-server (AMD Metal)
LLM_LOCAL_MODEL=local-qwen
LLM_LOCAL_API_KEY=local
LLM_LOCAL_GRACE_MS=1500      # 1.5B 첫 응답 고려해 상향
LLM_CLOUD_TIMEOUT_MS=8000

# 클라우드(기존) = 최종 답변
OPENROUTER_API_KEY=sk-or-v1-...
LLM_MODEL=openai/gpt-4o-mini
```

기동/검증 명령:

```bash
npm run local-llm            # ToshLLM llama-server 기동 (18080, Qwen2.5-1.5B)
npm start                    # 프로젝트(openjavis) 서버 기동 (8181)
curl -s localhost:8181/api/health   # -> "llm":"local+cloud"
```

### 실측 (웜 상태, 실제 ToshLLM 연동)

| 요청 | 분류 | 결과 | 시간 |
|---|---|---|---|
| "응" | short | 로컬 단독 즉답 | **179~230ms** |
| "이 함수 버그 원인 분석하고 고쳐줘" | long | 로컬 interim → 클라우드 final | interim **~634ms** / final **~1.5s** |

> 콜드 스타트(서버 첫 추론)는 short 가 ~4s 걸려 클라우드로 폴백될 수 있음.
> 웜업 후에는 정상. 운영 시 `scripts/start-local-llm.sh` 로 먼저 띄워두면 회피됨.

모델 선택 가이드(이 머신, 4GB VRAM / 32GB RAM, CPU+AMD):

| 용도 | 추천 모델 | 크기 | 예상 생성속도 |
|---|---|---|---|
| **즉답/프리뷰(권장)** | Qwen2.5-1.5B-Instruct Q4_K_M | ~935 MiB | ~77 tok/s |
| 균형 | Llama-3.2-3B-Instruct Q4_K_M | ~2 GiB | ~40 tok/s (추정) |
| 한국어 품질↑(느림) | Gemma-2/3 4B Q4_K_M | ~3 GiB | ~15~20 tok/s (추정) |

> 4GB VRAM이므로 **1.5B~3B Q4**가 GPU에 통째로 올라가 가장 빠름. 7B 이상은 일부 CPU 분할 필요.

---

## 8. 남은 이슈 / 주의

1. **포트 충돌**: ToshLLM 기본 API 8080 ↔ 이 머신 nginx 8080. `--port 18080` 등으로 변경 필요.
2. **Flash Attention 미지원**: 5300M에서 자동 off. 속도 최적화 여지.
3. **grace 타이밍**: 기본 600ms는 이 하드웨어 첫 응답보다 짧음 → 스트리밍 승격 또는 grace 상향 권장.
4. **한국어 품질**: 1.5B는 최종 답변용으론 부족 → "로컬=프리뷰, 클라우드=최종" 설계 유지가 맞음.
5. 앱은 GUI 중심. 서버만 CLI로 띄워 쓰는 것도 가능(번들 `llama-server`).

---

## 9. 한 줄 정리

> ToshLLM은 **내 Intel MacBook + AMD Radeon Pro 5300M에 정확히 맞는** 로컬 LLM 런처다.
> Ollama CPU(5~13 tok/s) 대비 **3~5배 빠른(~77 tok/s)** 속도로, 이 프로젝트의 로컬 라우팅(짧은 즉답·긴 요청 프리뷰)에 바로 투입 가능하다.
> 단, 첫 응답 지연이 ~1.5s이므로 `LLM_LOCAL_GRACE_MS`를 올리거나 스트리밍으로 interim을 잡는 튜닝이 필요하다.
