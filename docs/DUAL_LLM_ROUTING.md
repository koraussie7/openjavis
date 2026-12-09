# 듀얼 LLM 라우팅 설계 (Local + Cloud, 병렬)

> 한 세션에서 **로컬 LLM**과 **클라우드(OpenRouter)**를 동시에 라우팅하여
> 짧은 답변은 로컬로 즉시, 긴/복잡한 작업은 둘을 병렬로 돌려 지연 없이 자연스러운 대화를 만든다.
>
> 대상 코드: `server/adapters.js` (`llm()`), `server/session.js` (`enqueueNextLine()`), `server/cursor.js`

---

## 1. 목표

| 상황 | 지금 (단일 엔드포인트) | 바꾼 뒤 |
|---|---|---|
| "응", "그래서?", "ㅇㅇ" 같은 짧은 되받기 | 클라우드 왕복(300~800ms) | **로컬에서 즉시** (< 100ms) |
| "아까 그 주문이 왜 취소됐는지 코드 보고 설명해줘" 같은 복잡한 요청 | 클라우드 한 번, 끝 | 로컬이 먼저 **초안/프리뷰**를 내보내 반응을 끊지 않고, 클라우드가 **최종 답**을 이어 붙임 |
| 로컬 LLM 다운 | 그냥 실패 | 클라우드로 자동 폴백 |
| 클라우드 다운 | 그냥 실패 | 로컬 답으로 마무리 |

핵심 아이디어: **"먼저 말하게 하고, 더 좋은 답이 오면 덮어쓴다(first-token wins, best-answer replaces)."**

---

## 2. 현재 코드의 한계 (근거)

- `server/adapters.js:293` `llm(history, profile)` — `LLM_BASE_URL` **하나**만 읽고, 폴백 없음.
- `server/session.js:257` `enqueueNextLine()` — `await llm(...)` 결과를 **한 번만** 기다린 뒤 큐에 넣는다.
  즉 LLM 응답이 올 때까지 에이전트가 아무 말도 못 하고 침묵한다(= 지연).
- `judge()`(`server/adapters.js:227`)는 이미 **Ollaya 로컬 우선 → OpenRouter 폴백** 패턴을 갖고 있다.
  → LLM에도 **같은 패턴을 확장**하되, 여기서는 "폴백"이 아니라 **"병렬 + 경쟁(race)"** 으로 발전시킨다.

---

## 3. 아키텍처

```
                         ┌──────────────────────────────┐
  session.js             │        router.llm()          │
  enqueueNextLine() ───► │  1) 분류(classify)           │
                         │  2) 전략 선택(strategy)       │
                         └───────┬───────────────┬──────┘
                                 │               │
                    short/simple │               │ long/complex
                                 ▼               ▼
                        ┌──────────────┐   ┌───────────────────────────┐
                        │  LOCAL only  │   │  LOCAL ∥ CLOUD (parallel)  │
                        │ llama.cpp /  │   │  local = 프리뷰(빠름)       │
                        │ Ollama /v1   │   │  cloud = 최종답(품질)       │
                        └──────┬───────┘   └─────────┬─────────┬───────┘
                               │                     │         │
                               │            first token        │
                               │            (≤ N ms)           │
                               ▼                     ▼         ▼
                        emit line (즉시)      emit 프리뷰     best-answer
                                              (interim)     replaces
```

### 3.1 컴포넌트

1. **Local endpoint** — OpenAI 호환 로컬 서버 (llama.cpp `--server`, Ollama `/v1`, vLLM 등).
   - `LLM_LOCAL_BASE_URL` (예: `http://localhost:11434/v1`), `LLM_LOCAL_MODEL` (예: `qwen2.5:3b`).
   - 키는 보통 불필요(`LLM_LOCAL_API_KEY=local`).
2. **Cloud endpoint** — 기존 `LLM_BASE_URL` / `LLM_API_KEY` / `LLM_MODEL` (OpenRouter 등).
3. **Router** — `server/adapters.js`에 `routeLLM()` 추가. 위 두 엔드포인트를 조합.

---

## 4. 분류 규칙 (어떤 요청이 "긴/복잡"인가)

`classify(history, profile)` → `'short' | 'long'`

가벼운 휴리스틱(토큰 0, 지연 0)으로 시작하고, 필요하면 로컬 소형 모델에게 한 줄 분류를 맡긴다.

```js
// server/adapters.js
const SHORT_RE = /^(네|예|응|어|그래|맞아|ㅇㅋ|ㅇㅇ|ok|okay|yes|no|아니|뭐|왜|그래서\??|계속|더)\W*$/i;

function classify(history) {
  const last = [...history].reverse().find((m) => m.role === 'user')?.content || '';
  const text = last.trim();

  // 1) 아주 짧은 되받기 → short
  if (text.length <= 12 || SHORT_RE.test(text)) return 'short';

  // 2) 복잡 신호 → long
  const complexSignals = [
    /코드|함수|버그|리팩터|설계|구현|작성해|만들어|고쳐|분석|비교|요약해|설명해줘/i,
    /```/,                      // 코드 블록 포함
    /\?.*\?/,                    // 질문 여러 개
    /그리고|또한|그런데|하지만/,   // 다중 조건
  ];
  if (complexSignals.some((re) => re.test(text))) return 'long';
  if (text.length > 80) return 'long';       // 길면 복잡으로 간주

  // 3) 애매하면 대화 문맥 길이로 판단
  return history.length > 6 ? 'long' : 'short';
}
```

> 튜닝 포인트: `text.length` 임계값(80), `history.length` 임계값(6), `SHORT_RE`.
> 운영 로그로 오분류율을 보고 조정한다.

---

## 5. 실행 전략

### 5.1 short → **로컬만**

```js
const text = await callLLM(LOCAL, history, profile, { max_tokens: 120, temperature: 0.8 });
```
- 목표 지연: **첫 토큰 < 150ms**, 완료 < 800ms.
- 클라우드는 호출하지 않는다(비용/지연 절약).
- 로컬 실패 시 → 클라우드 1회 폴백.

### 5.2 long → **로컬 ∥ 클라우드 병렬 (first-token wins)**

```js
const localP  = callLLM(LOCAL, history, profile, { max_tokens: 120, temperature: 0.7 });
const cloudP  = callLLM(CLOUD, history, profile, { max_tokens: 400, temperature: 0.7 });
```

동작:

1. **로컬이 먼저 첫 문장을 내면** → 그 문장을 `interim`으로 즉시 전송(사용자는 "말이 나오기 시작"을 체감).
2. **클라우드 최종 답이 오면** → `final`로 교체(replace). 이미 말한 interim 문장과 겹치지 않게 이어붙이거나, 아직 재생 전이면 통째로 교체.
3. 로컬이 `LOCAL_GRACE_MS`(기본 600ms) 안에 첫 토큰을 못 내면 → 클라우드만 기다린다(로컬은 백그라운드로 두되 결과는 버림).
4. 클라우드가 `CLOUD_TIMEOUT_MS`(기본 8000ms) 안에 못 오면 → 로컬 결과로 마무리.

```
timeline (long, 정상)
  t=0     local 시작, cloud 시작
  t=180   local 첫 토큰 → send {type:'line', phase:'interim', text:'음, 그 주문은...'}
  t=900   cloud 최종 → send {type:'line', phase:'final',   text:'...전체 설명...'}  (재생 중이면 이어붙임)
```

---

## 6. 세션 통합 (`server/session.js`)

`enqueueNextLine()`을 "한 번 await"에서 "interim/final 2단계 스트림"으로 바꾼다.
**페이지 wire format은 그대로 두고** `line` 메시지에 `phase` 필드만 추가(하위호환).

```js
// server/session.js — enqueueNextLine() 교체안
async enqueueNextLine() {
  const isOpening = this.lastUserEndAt === 0;

  if (LLM_ENABLED && this.history.length) {
    // router 가 interim/final 을 콜백으로 흘려보낸다.
    let interimShown = false;
    const text = await routeLLM(this.history, this.profile, {
      onInterim: (t) => {
        if (this.ended || !t) return;
        interimShown = true;
        // 아직 재생 전이면 interim 을 먼저 큐에 넣어 침묵을 없앤다.
        this.pushLine(t, { phase: 'interim' });
      },
    });
    if (text) {
      // final 이 오면 interim 을 대체(또는 이어붙임). 아래 pushLine 이 처리.
      this.pushLine(text, { phase: 'final', replaceInterim: interimShown });
      return;
    }
  }

  // 기존 canned fallback 그대로 …
}

pushLine(text, { phase = 'final', replaceInterim = false } = {}) {
  if (replaceInterim) {
    // 아직 재생 전인 interim 라인만 제거 (이미 말한 문장은 유지)
    this.queue = this.queue.filter((l) => l.phase !== 'interim');
  }
  const durationMs = Math.round(text.length * 60 + 600);
  const audio = REAL_TTS
    ? null /* tts 는 tick 에서 비동기로 채움 */
    : generateTone(220 + Math.random() * 220, durationMs / 1000).toString('base64');
  this.queue.push({ text, audio, durationMs, phase });
  this.history.push({ role: 'assistant', content: text });
  if (this.history.length > 12) this.history.shift();
  if (this._toonstoreLoaded) toonstoreSessionSet(this.sessionId, this.history, { ttlSec: TOONSTORE_SESSION_TTL_SEC });
}
```

> 주의: `history`에는 **final만** 남기는 게 좋다(interim을 대화기록으로 쓰면 문맥이 오염됨).
> 위 예시에서 interim은 큐에만 넣고 history push는 final에서만 한다.

---

## 7. Router 구현 스케치 (`server/adapters.js`)

기존 `llm()`은 그대로 두고(호환), 새 `routeLLM()`을 추가한다.

```js
// ---------- DUAL LLM ROUTER ----------

const LOCAL = {
  base:  () => env('LLM_LOCAL_BASE_URL') || 'http://localhost:11434/v1',
  key:   () => env('LLM_LOCAL_API_KEY')  || 'local',
  model: () => env('LLM_LOCAL_MODEL')    || 'qwen2.5:3b',
};
const CLOUD = {
  base:  () => env('LLM_BASE_URL')  || 'https://openrouter.ai/api/v1',
  key:   () => env('LLM_API_KEY')   || env('OPENROUTER_API_KEY') || '',
  model: () => env('LLM_MODEL')     || 'openai/gpt-4o-mini',
};

const LOCAL_GRACE_MS  = Number(process.env.LLM_LOCAL_GRACE_MS || 600);
const CLOUD_TIMEOUT_MS = Number(process.env.LLM_CLOUD_TIMEOUT_MS || 8000);

// OpenAI 호환 1회 호출. stream=false 로 단순화(초기 버전).
async function callLLM(ep, history, profile, { max_tokens = 200, temperature = 0.7 } = {}) {
  const base = ep.base(), key = ep.key(), model = ep.model();
  if (!base || !model) throw new Error('endpoint not configured');
  const url = base.replace(/\/$/, '').endsWith('/chat/completions')
    ? base : `${base.replace(/\/$/, '')}/chat/completions`;
  const sys = [
    `You are ${profile?.name || 'a conversational agent'}.`,
    profile?.description ? `Background: ${profile.description}` : null,
    'Speak naturally, keep turns short.',
    'Never mention that you are an AI or a language model.',
  ].filter(Boolean).join('\n');
  const j = await fetchJson(url, {
    method: 'POST',
    headers: { 'content-type': 'application/json', authorization: `Bearer ${key}` },
    body: JSON.stringify({
      model,
      messages: [{ role: 'system', content: sys }, ...history],
      temperature, max_tokens, stream: false,
    }),
  }, { timeoutMs: CLOUD_TIMEOUT_MS });
  return j?.choices?.[0]?.message?.content?.trim() || null;
}

function withTimeout(p, ms, fallback = null) {
  return Promise.race([
    p.catch(() => fallback),
    new Promise((r) => setTimeout(() => r(fallback), ms)),
  ]);
}

// 메인 엔트리: session.js 가 호출. 최종 텍스트(또는 null) 반환.
// onInterim(text) 로 로컬 프리뷰를 먼저 흘려보낸다.
export async function routeLLM(history, profile, { onInterim } = {}) {
  const kind = classify(history);

  // --- short: 로컬 우선, 실패 시 클라우드 ---
  if (kind === 'short') {
    try {
      const t = await withTimeout(callLLM(LOCAL, history, profile, { max_tokens: 120 }), 2500);
      if (t) return t;
    } catch { /* fall through */ }
    return await withTimeout(callLLM(CLOUD, history, profile, { max_tokens: 160 }), CLOUD_TIMEOUT_MS);
  }

  // --- long: 로컬 ∥ 클라우드 병렬 ---
  const localP = callLLM(LOCAL, history, profile, { max_tokens: 140 });
  const cloudP = callLLM(CLOUD, history, profile, { max_tokens: 400 });

  // 로컬이 grace 안에 먼저 오면 interim 전송
  const early = await withTimeout(localP, LOCAL_GRACE_MS, null);
  if (early && onInterim) onInterim(early);

  // 최종은 클라우드 우선, 없으면 로컬
  const final = await withTimeout(cloudP, CLOUD_TIMEOUT_MS, null);
  if (final) return final;
  return early || await withTimeout(localP, 4000, null);
}
```

---

## 8. 환경 변수 (.env.example 추가안)

```bash
# ---------- Dual LLM routing ----------
# 로컬 LLM (OpenAI 호환). 예: Ollama http://localhost:11434/v1, llama.cpp http://localhost:8080/v1
LLM_LOCAL_BASE_URL=http://localhost:11434/v1
LLM_LOCAL_MODEL=qwen2.5:3b
LLM_LOCAL_API_KEY=local

# 클라우드는 기존 LLM_BASE_URL / LLM_API_KEY / LLM_MODEL 공유
# 타이밍
LLM_LOCAL_GRACE_MS=600        # long 요청에서 로컬 프리뷰를 기다리는 시간
LLM_CLOUD_TIMEOUT_MS=8000     # 클라우드 최종답 타임아웃
```

---

## 9. 지연 예산 (목표)

| 단계 | short | long (정상) | long (로컬 느림) |
|---|---|---|---|
| 첫 소리까지 | ~150ms | ~180ms (로컬 interim) | ~cloud TTFB (≈400ms) |
| 최종 답 완료 | ~800ms | ~1.2s | ~1.2s |
| 사용자 체감 침묵 | 거의 없음 | 없음(interim) | 짧음 |

---

## 10. 실패/경계 처리

- **로컬 다운**: `callLLM(LOCAL)` throw → catch → 클라우드 폴백. (`ollaya.js`의 ping 패턴 재사용 가능)
- **클라우드 다운**: `withTimeout` → 로컬 결과로 마무리.
- **둘 다 다운**: `routeLLM` → `null` → `enqueueNextLine`의 기존 canned fallback이 받는다.
- **interim/final 중복 재생 방지**: `replaceInterim`으로 아직 재생 전인 interim만 제거.
- **비용 가드**: short는 클라우드 호출 안 함. long도 `max_tokens` 상한.
- **history 오염 방지**: interim은 큐에만, history에는 final만 push.

---

## 11. 단계적 적용 순서

1. `routeLLM()` + `classify()` + `callLLM()`를 `server/adapters.js`에 추가 (기존 `llm()` 유지).
2. `.env.example`에 로컬/타이밍 변수 추가.
3. `server/session.js`의 `enqueueNextLine()`을 `routeLLM` + `pushLine`로 교체.
4. `scripts/`에 단위 테스트: `classify()` 케이스, `routeLLM`의 short/long/폴백 시나리오(fetch monkey-patch, 기존 `scripts/test-adapters-fetch.mjs` 스타일).
5. (선택) `cursor.js`의 `generateLLMReply`/`applyLLMEdit`도 `routeLLM` 사용하도록 통일.
6. (선택) 스트리밍(`stream:true`)로 승격 → 첫 토큰 지연을 수십 ms 단위로 단축.

---

## 12. 테스트 체크리스트

- [ ] `classify("응")` → `short`
- [ ] `classify("이 함수 리팩터링하고 테스트도 써줘")` → `long`
- [ ] short: 로컬만 호출됨(클라우드 호출 0회)
- [ ] long: 로컬·클라우드 둘 다 호출됨, interim 후 final 교체
- [ ] 로컬 throw → 클라우드 단독으로 정상 응답
- [ ] 클라우드 timeout → 로컬 결과로 정상 응답
- [ ] 둘 다 실패 → canned fallback 동작
- [ ] `history`에 interim 미포함, final만 포함
- [ ] 페이지 `line` 메시지 하위호환(`phase` 없어도 기존 클라 재생)

---

## 13. 한 줄 요약

> **짧은 말은 로컬로 즉답, 복잡한 말은 로컬로 먼저 말문을 열고 클라우드로 마무리.**
> 실패하면 서로가 서로의 폴백이 되어, 침묵 없이 항상 말이 나온다.
