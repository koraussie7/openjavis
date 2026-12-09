// Adapters for the real providers behind JEV_MODE=full / llm.
//
// Four functions are exported and consumed by `server/session.js`:
//   judge(question, profile, manner, context)  -> { action, probs, ... }
//   llm(history, profile)                      -> string (next agent line)
//   asr(audioBuffer, opts)                     -> { text, partial } for one frame
//   tts(text, voiceId)                         -> base64 WAV/MP3 string
//
// The first two are HTTP. `asr` opens an ElevenLabs Scribe realtime v2 WebSocket
// and forwards PCM16 frames from the browser; it resolves once a final transcript
// arrives. `tts` is a streamed HTTP POST that concatenates the chunks into a single
// base64 audio payload the page can `<audio>`.
//
// Every adapter is a no-op (returns null / empty) when its env keys are missing,
// so the simulated backend keeps working untouched.

import WebSocket from 'ws';
import { generateTone } from './audio.js';
import {
  isReady as toonstoreReady,
  ttsGet as toonstoreTtsGet,
  ttsSet as toonstoreTtsSet,
} from './adapters/toonstore.js';

import { judgeOllaya, JEV_FALLBACK } from './adapters/ollaya.js';

// 간단한 해시 (TTS 캐시 키 길이 제어용). 보안 목적 아님.
function hashKey(s) {
  let h = 0;
  for (let i = 0; i < s.length; i++) {
    h = ((h << 5) - h + s.charCodeAt(i)) | 0;
  }
  return (h >>> 0).toString(36);
}

// ---------- shared helpers ----------

function env(name) {
  const v = process.env[name];
  return v && v.trim() ? v.trim() : null;
}

async function fetchJson(url, init = {}, { timeoutMs = 15000 } = {}) {
  const ctrl = new AbortController();
  const timer = setTimeout(() => ctrl.abort(), timeoutMs);
  try {
    const res = await fetch(url, { ...init, signal: ctrl.signal });
    if (!res.ok) {
      const body = await res.text().catch(() => '');
      throw new Error(`${res.status} ${res.statusText}: ${body.slice(0, 240)}`);
    }
    return await res.json();
  } finally {
    clearTimeout(timer);
  }
}

async function fetchBinary(url, init = {}, { timeoutMs = 20000 } = {}) {
  const ctrl = new AbortController();
  const timer = setTimeout(() => ctrl.abort(), timeoutMs);
  try {
    const res = await fetch(url, { ...init, signal: ctrl.signal });
    if (!res.ok) {
      const body = await res.text().catch(() => '');
      throw new Error(`${res.status} ${res.statusText}: ${body.slice(0, 240)}`);
    }
    const ab = await res.arrayBuffer();
    return Buffer.from(ab);
  } finally {
    clearTimeout(timer);
  }
}

// ---------- judge (OpenRouter Decisions API · typesafe/jev-1.14) ----------
//
// Wired to the Jev 1.14 community adapter on OpenRouter:
//   https://openrouter.ai/docs/guides/community/jev
//
// Endpoint : POST {JEV_JUDGE_URL}/api/alpha/decisions
//            (JEV_JUDGE_URL defaults to https://openrouter.ai)
// Auth     : Authorization: Bearer OPENROUTER_API_KEY (or JEV_JUDGE_KEY)
// Model    : typesafe/jev-1.14
//
// Request body (OpenRouter Decisions):
//   {
//     model:     "typesafe/jev-1.14",
//     state:     { persona, transcript, history, silence_ms, agent_speaking, ... },
//     questions: {
//       manner: {
//         options: ["floor", "yield", "user_done"],   // the action candidates
//         weights: { ... }                            // per-option priors (optional)
//       },
//       pace:        { options: ["normal", "patient", "narrate", "eager"], ... },
//       is_end_of_turn: { options: ["yes", "no"], ... }
//     }
//   }
//
// Reply body:
//   {
//     choices: {
//       manner:        { picked: "floor" | "yield" | "user_done", scores: { ... } },
//       pace:          { picked: "normal" | ..., scores: { ... } },
//       is_end_of_turn:{ picked: "yes" | "no",   scores: { ... } }
//     }
//   }
//
// We translate those picks back to the wire shape session.js has always used:
//   { action: "yield" | "carry_on" | "wait" | "continue", probs: { ... }, ... }
//
// `manner` is the high-level call mode used by session.js:
//   "floor"      — agent is mid-line, user just started talking (interruption?)
//   "user_done"  — user has stopped speaking, decide what to do next
//   "end_of_turn"— user still speaking, judge if their turn has ended
//   "next_line"  — pick up a new line right now
//
// We bundle them into the Decisions API's `manner` question by mapping each
// session manner to a set of candidate options that Jev is asked to score.

// session manner → question keys we ask Jev
const MANNER_QUESTION = {
  floor: { options: ['yield', 'carry_on'], priors: { yield: 0.5, carry_on: 0.5 } },
  user_done: { options: ['continue', 'wait', 'floor'], priors: { continue: 0.7, wait: 0.15, floor: 0.15 } },
  end_of_turn: { options: ['yes', 'no'], priors: { yes: 0.5, no: 0.5 } },
  next_line: { options: ['continue', 'wait'], priors: { continue: 0.8, wait: 0.2 } },
};

// session manner → question labels we want Jev to answer (some session manners
// need more than one Jev question to be answered well)
const MANNER_TO_JEV_QUESTIONS = {
  floor: ['manner', 'pace'],
  user_done: ['manner', 'pace'],
  end_of_turn: ['is_end_of_turn', 'manner'],
  next_line: ['manner', 'pace'],
};

const PACE_QUESTION = {
  options: ['normal', 'patient', 'narrate', 'eager'],
  priors: { normal: 0.7, patient: 0.15, narrate: 0.05, eager: 0.10 },
};

const END_OF_TURN_QUESTION = {
  options: ['yes', 'no'],
  priors: { yes: 0.5, no: 0.5 },
};

// Translate one Jev pick (a session-level `manner`) back to session.js action.
function mannerToAction(picked) {
  switch (picked) {
    case 'yield': return 'yield';
    case 'carry_on': return 'carry_on';
    case 'wait': return 'wait';
    case 'continue': return 'continue';
    case 'floor': return 'floor';
    case 'yes': return 'end_of_turn';
    case 'no': return 'carry_on';
    default: return 'continue';
  }
}

// Build the Decisions-API question block for a given session manner.
export function buildQuestions(manner) {
  const wanted = MANNER_TO_JEV_QUESTIONS[manner] || MANNER_TO_JEV_QUESTIONS.user_done;
  const out = {};
  for (const q of wanted) {
    if (q === 'manner') {
      out.manner = { ...MANNER_QUESTION[manner] || MANNER_QUESTION.user_done };
    } else if (q === 'pace') {
      out.pace = { ...PACE_QUESTION };
    } else if (q === 'is_end_of_turn') {
      out.is_end_of_turn = { ...END_OF_TURN_QUESTION };
    }
  }
  return out;
}

// Build the Decisions-API `state` object from session.js context.
export function buildState(profile, manner, context = {}) {
  return {
    persona: {
      name: profile?.name || 'agent',
      policies: profile?.policies || {},
      ...(profile?.description ? { description: profile.description } : {}),
    },
    transcript: Array.isArray(context.history) ? context.history.slice(-12) : [],
    silence_ms: typeof context.silenceMs === 'number' ? context.silenceMs : 0,
    agent_speaking: !!context.isAgentSpeaking,
    user_speaking: !!context.isUserSpeaking,
    last_partial: context.lastPartial || '',
    last_user_text: context.lastUserText || '',
    mode: manner,
  };
}

// Translate a Decisions-API reply back into session.js's {action, probs} shape.
// `reply.choices.<question>.scores` is already a {option: probability} map.
export function translateReply(reply, manner) {
  if (!reply || !reply.choices) return null;
  const mannerPick = reply.choices.manner?.picked || null;
  const pacePick = reply.choices.pace?.picked || 'normal';
  const eotPick = reply.choices.is_end_of_turn?.picked || null;

  // Probabilities for the `manner` question are exactly the wire `probs`.
  const probs = {};
  const scores = reply.choices.manner?.scores || {};
  for (const [k, v] of Object.entries(scores)) probs[mannerToAction(k)] = v;
  if (!probs.continue) probs.continue = 0;
  if (!probs.yield) probs.yield = 0;
  if (!probs.carry_on) probs.carry_on = 0;
  if (!probs.wait) probs.wait = 0;
  if (!probs.floor) probs.floor = 0;
  if (!probs.end_of_turn) probs.end_of_turn = 0;

  const action = mannerToAction(mannerPick || (manner === 'end_of_turn' ? (eotPick === 'yes' ? 'end_of_turn' : 'carry_on') : 'continue'));

  return {
    action,
    probs,
    pace: pacePick,
    endOfTurn: eotPick === 'yes',
    raw: reply,
  };
}

// The single call session.js makes.
// Ollaya 로컬 판단 모델을 우선 시도하고, 실패/미설정 시 Jev(OpenRouter) 클라우드로 폴백.
// Returns { action, probs, pace, ... } or null.
export async function judge(_question, profile, manner = 'user_done', context = {}) {
  // 1) Ollaya 로컬 우선 시도
  if (JEV_FALLBACK || process.env.OLLAYA_BASE_URL) {
    const ollayaResult = await judgeOllaya(manner, {
      ...context,
      personaName: profile?.name || 'agent',
      policies: profile?.policies || {},
    });
    if (ollayaResult) {
      ollayaResult.source = ollayaResult.source || 'ollaya';
      return ollayaResult;
    }
    console.log('[adapters.judge] Ollaya unavailable or returned null, falling back to Jev cloud.');
  }

  // 2) Jev 클라우드 (OpenRouter Decisions API) 폴백
  const base = env('JEV_JUDGE_URL') || 'https://openrouter.ai';
  const key = env('JEV_JUDGE_KEY') || env('OPENROUTER_API_KEY');
  const model = env('JEV_JUDGE_MODEL') || 'typesafe/jev-1.14';
  if (!key) return null;

  const url = `${base.replace(/\/$/, '')}/api/alpha/decisions`;
  const headers = {
    'content-type': 'application/json',
    authorization: `Bearer ${key}`,
  };
  const appUrl = env('OPENROUTER_APP_URL');
  const appTitle = env('OPENROUTER_APP_TITLE') || 'Lyra';
  if (appUrl) headers['x-app-url'] = appUrl;
  if (appTitle) headers['x-app-title'] = appTitle;
  const sessionId = env('JEV_SESSION_ID');
  if (sessionId) headers['x-session-id'] = sessionId;

  const body = {
    model,
    state: buildState(profile, manner, context),
    questions: buildQuestions(manner),
  };

  return fetchJson(url, {
    method: 'POST',
    headers,
    body: JSON.stringify(body),
  }, { timeoutMs: 8000 })
    .then((reply) => {
      const translated = translateReply(reply, manner);
      if (translated) translated.source = 'jev';
      return translated;
    })
    .catch((err) => {
      console.error('[adapters.jeve] failed:', err.message);
      return null;
    });
}

// ---------- LLM (OpenAI-compatible chat completions) ----------

// Maps to any OpenAI-compatible chat completions endpoint. `LLM_BASE_URL` may end
// with `/v1` or be the bare host; we append `/chat/completions` once.
//
//   POST {LLM_BASE_URL}/chat/completions
//   Headers: authorization: Bearer LLM_API_KEY, content-type: application/json
//   Body:   { model, messages, temperature, max_tokens, stream: false }
//   Reply:  { choices: [{ message: { role, content } }] }
//
// `profile` is passed in as a system prompt so the model speaks as the persona.
export async function llm(history, profile) {
  const base = env('LLM_BASE_URL');
  const key = env('LLM_API_KEY');
  const model = env('LLM_MODEL');
  if (!base || !key || !model) return null;

  const url = base.replace(/\/$/, '').endsWith('/chat/completions')
    ? base
    : `${base.replace(/\/$/, '')}/chat/completions`;

  const sys = [
    `You are ${profile?.name || 'a conversational agent'}.`,
    profile?.description ? `Background: ${profile.description}` : null,
    'Speak naturally, keep turns short (one or two sentences).',
    'Never mention that you are an AI or a language model.',
  ].filter(Boolean).join('\n');

  const messages = [
    { role: 'system', content: sys },
    ...(Array.isArray(history) ? history : []),
  ];

  return fetchJson(url, {
    method: 'POST',
    headers: {
      'content-type': 'application/json',
      authorization: `Bearer ${key}`,
    },
    body: JSON.stringify({
      model,
      messages,
      temperature: 0.8,
      max_tokens: 160,
      stream: false,
    }),
  }, { timeoutMs: 20000 }).then((j) => j?.choices?.[0]?.message?.content?.trim() || null)
    .catch((err) => {
      console.error('[adapters.llm] failed:', err.message);
      return null;
    });
}

// ---------- DUAL LLM ROUTER (local ∥ cloud) ----------
//
// 한 세션에서 로컬 LLM 과 클라우드(OpenRouter)를 함께 쓴다.
//   short  → 로컬만 즉답 (짧은 되받기, 지연 최소화)
//   long   → 로컬 ∥ 클라우드 병렬 (로컬이 먼저 말문을 열고, 클라우드가 마무리)
// 로컬/클라우드 어느 쪽이 먼저/유일하게 살아있어도 침묵 없이 답이 나온다.
//
// 설계 문서: docs/DUAL_LLM_ROUTING.md
// 이 라우터가 본설정되지 않았으면(둘 다 없음) null 을 돌려줘 session.js 의
// 기존 canned fallback 이 그대로 작동한다.

const LOCAL_LLM = {
  base:  () => env('LLM_LOCAL_BASE_URL') || 'http://localhost:11434/v1',
  key:   () => env('LLM_LOCAL_API_KEY')  || 'local',
  model: () => env('LLM_LOCAL_MODEL')    || 'qwen2.5:3b',
  on:    () => !!env('LLM_LOCAL_BASE_URL'),   // 명시적으로 켜야 로컬 사용
};
const CLOUD_LLM = {
  base:  () => env('LLM_BASE_URL')      || 'https://openrouter.ai/api/v1',
  key:   () => env('LLM_API_KEY')       || env('OPENROUTER_API_KEY') || '',
  model: () => env('LLM_MODEL')         || 'openai/gpt-4o-mini',
  on:    () => !!(env('LLM_BASE_URL') || env('OPENROUTER_API_KEY')),
};

const SHORT_RE = /^(네|예|응|어|그래|맞아|ㅇㅋ|ㅇㅇ|ok|okay|yes|no|아니|뭐|왜|그래서\??|계속|더)\W*$/i;

// 가벼운 휴리스틱 (토큰 0, 지연 0): short = 로컬로 충분한 짧은 되받기.
export function classify(history = []) {
  const last = [...history].reverse().find((m) => m.role === 'user')?.content || '';
  const text = String(last).trim();
  if (text.length <= 12 || SHORT_RE.test(text)) return 'short';
  const complexSignals = [
    /코드|함수|버그|리팩터|설계|구현|작성해|만들어|고쳐|분석|비교|요약해|설명해줘/i,
    /```/,
    /그리고|또한|그런데|하지만/,
  ];
  if (complexSignals.some((re) => re.test(text))) return 'long';
  if (text.length > 80) return 'long';
  return history.length > 6 ? 'long' : 'short';
}

// 공통: 엔드포인트 → chat/completions URL + 시스템 프롬프트 메시지
function buildLLMRequest(ep, history, profile) {
  const base = ep.base();
  const key = ep.key();
  const model = ep.model();
  if (!base || !model || !key) throw new Error('endpoint not configured');
  const url = base.replace(/\/$/, '').endsWith('/chat/completions')
    ? base
    : `${base.replace(/\/$/, '')}/chat/completions`;
  const sys = [
    `You are ${profile?.name || 'a conversational agent'}.`,
    profile?.description ? `Background: ${profile.description}` : null,
    'Speak naturally, keep turns short (one or two sentences).',
    'Never mention that you are an AI or a language model.',
  ].filter(Boolean).join('\n');
  const messages = [{ role: 'system', content: sys }, ...(Array.isArray(history) ? history : [])];
  return { url, key, model, messages };
}

// OpenAI 호환 1회 호출 (stream=false).
async function callLLM(ep, history, profile, { max_tokens = 200, temperature = 0.7, timeoutMs } = {}) {
  const { url, key, model, messages } = buildLLMRequest(ep, history, profile);
  const j = await fetchJson(url, {
    method: 'POST',
    headers: { 'content-type': 'application/json', authorization: `Bearer ${key}` },
    body: JSON.stringify({ model, messages, temperature, max_tokens, stream: false }),
  }, { timeoutMs: timeoutMs || Number(env('LLM_CLOUD_TIMEOUT_MS') || 8000) });
  return j?.choices?.[0]?.message?.content?.trim() || null;
}

// 스트리밍 호출: 첫 content 청크가 오면 onFirst(부분텍스트) 를 부르고,
// 끝나면 전체 텍스트로 resolve 한다. 첫 토큰 지연을 interim 으로 쓴다.
async function callLLMStreaming(ep, history, profile, { max_tokens = 200, temperature = 0.7, timeoutMs, onFirst } = {}) {
  const { url, key, model, messages } = buildLLMRequest(ep, history, profile);
  const ctrl = new AbortController();
  const timer = setTimeout(() => ctrl.abort(), timeoutMs || Number(env('LLM_CLOUD_TIMEOUT_MS') || 8000));
  let text = '';
  let fired = false;
  try {
    const res = await fetch(url, {
      method: 'POST',
      headers: { 'content-type': 'application/json', authorization: `Bearer ${key}` },
      body: JSON.stringify({ model, messages, temperature, max_tokens, stream: true }),
      signal: ctrl.signal,
    });
    if (!res.ok || !res.body) throw new Error(`${res.status} ${res.statusText}`);
    const reader = res.body.getReader();
    const dec = new TextDecoder();
    let buf = '';
    while (true) {
      const { value, done } = await reader.read();
      if (done) break;
      buf += dec.decode(value, { stream: true });
      let nl;
      while ((nl = buf.indexOf('\n')) >= 0) {
        const line = buf.slice(0, nl).trim();
        buf = buf.slice(nl + 1);
        if (!line.startsWith('data:')) continue;
        const payload = line.slice(5).trim();
        if (payload === '[DONE]') continue;
        try {
          const chunk = JSON.parse(payload);
          const delta = chunk?.choices?.[0]?.delta?.content || '';
          if (delta) {
            text += delta;
            if (!fired && typeof onFirst === 'function' && text.trim()) {
              fired = true;
              try { onFirst(text.trim()); } catch (e) { /* noop */ }
            }
          }
        } catch (e) { /* skip malformed chunk */ }
      }
    }
    return text.trim() || null;
  } finally {
    clearTimeout(timer);
  }
}

// Promise 경합: ms 안에 안오거나 실패하면 fallback.
function withTimeout(p, ms, fallback = null) {
  return Promise.race([
    p.catch(() => fallback),
    new Promise((r) => setTimeout(() => r(fallback), ms)),
  ]);
}

// 메인 엔트리. 최종 텍스트(또는 null) 반환.
// onInterim(text) 로 로컬 프리뷰를 먼저 흘려보낸다 (긴 요청일 때).
export async function routeLLM(history = [], profile, { onInterim } = {}) {
  const localOn = LOCAL_LLM.on();
  const cloudOn = CLOUD_LLM.on();
  if (!localOn && !cloudOn) return null;  // 라우터 미구성 → canned fallback

  const kind = classify(history);
  const graceMs = Number(env('LLM_LOCAL_GRACE_MS') || 600);
  const cloudMs = Number(env('LLM_CLOUD_TIMEOUT_MS') || 8000);

  // --- 로컬만 있는 경우 ---
  if (localOn && !cloudOn) {
    return withTimeout(callLLM(LOCAL_LLM, history, profile, { max_tokens: 200 }), 5000, null);
  }
  // --- 클라우드만 있는 경우 (기존 동작과 동등) ---
  if (!localOn && cloudOn) {
    return withTimeout(callLLM(CLOUD_LLM, history, profile, { max_tokens: 200 }), cloudMs, null);
  }

  // --- 둘 다 있는 경우 ---
  if (kind === 'short') {
    // 로컬 우선, 실패/지연 시 클라우드 폴백.
    const t = await withTimeout(callLLM(LOCAL_LLM, history, profile, { max_tokens: 120 }), 2500, null);
    if (t) return t;
    return await withTimeout(callLLM(CLOUD_LLM, history, profile, { max_tokens: 160 }), cloudMs, null);
  }

  // long: 로컬 ∥ 클라우드 병렬.
  // 로컬은 스트리밍으로 호출 → 첫 토큰이 오는 즉시 interim 을 흘려보낸다(진짜 첫토큰 지연).
  // 클라우드는 일반(최종 품질). 클라우드가 먼저 오면 그게 최종이 된다.
  let finalValue = null;
  const emitInterim = (t) => {
    if (t && finalValue === null && typeof onInterim === 'function') {
      try { onInterim(t); } catch (e) { /* 콜백 오류는 무시 */ }
    }
  };
  const localP = callLLMStreaming(LOCAL_LLM, history, profile, {
    max_tokens: 140,
    timeoutMs: Math.max(cloudMs, 10000),
    onFirst: (partial) => emitInterim(partial),
  }).catch(() => null);
  const cloudP = callLLM(CLOUD_LLM, history, profile, { max_tokens: 400 });

  const final = await withTimeout(cloudP, cloudMs, null);
  finalValue = final; // 이후 로컬 콜백이 최종과 중복되지 않도록
  if (final) return final;
  // 클라우드 실패 → 로컬 결과로 마무리
  return await withTimeout(localP, 5000, null);
}

// 서버 부팅 시 로컬 LLM 을 미리 깨워 콜드 스타트(첫 요청 ~4s)를 피한다.
// 비동기로 호출되며 실패해도 무시한다(로컬 미설정/미기동 시).
export function warmLocalLLM() {
  if (!LOCAL_LLM.on()) return;
  callLLM(LOCAL_LLM, [{ role: 'user', content: 'hi' }], { name: 'warmup' }, { max_tokens: 1, timeoutMs: 20000 })
    .then(() => console.log('[adapters.localLLM] warmed up'))
    .catch(() => {});
}

// ---------- ASR (AssemblyAI streaming v3) ----------

// AssemblyAI realtime streaming v3.
//
//   wss://streaming.assemblyai.com/v3/ws
//     ?sample_rate=16000
//     &encoding=pcm_s16le
//     &language_codes=["ko","en"]
//     &speech_model=assemblyai-stt-3-7-realtime-agent
//     &end_of_turn_confidence_threshold=0.4
//     &min_end_of_turn_silence=200
//     &max_end_of_turn_silence=800
//   Headers: Authorization: ASSEMBLYAI_API_KEY   (no "Bearer" prefix)
//
// Wire format:
//   - Client -> server: raw binary frames of PCM16 LE (no base64 wrapper).
//   - Client -> server (control): JSON `{ type: "ForceEndpoint" }` to flush,
//     `{ type: "Terminate" }` to close.
//   - Server -> client (JSON):
//       { type: "Begin", id, expires_at, configuration: {...} }   <-- v3 handshake ack
//       { type: "Turn", turn_order, transcript: "...",
//         end_of_turn: bool, utterance: "..." }   <-- utterance is final text
//       { type: "Error", error: "code", message: "..." }
//     There is no separate "partial" event in v3; `end_of_turn: false` is the
//     partial, `end_of_turn: true` is the committed one. We treat the latest
//     `transcript` field as the live echo (mirrors the ElevenLabs partial shape).
//
// The caller (`session.js`) drives the lifecycle: `feed(buf)` pushes a frame,
// `commit()` forces a turn flush, `close()` tears down. Each call to `feed()`
// returns the most recent partial text so the page can echo the user's words
// while they are still speaking.
export function createAsrStream({ language, onPartial, onCommitted, onError } = {}) {
  const key = env('ASSEMBLYAI_API_KEY');
  const model = env('ASSEMBLYAI_ASR_MODEL') || 'assemblyai-stt-3-7-realtime-agent';
  const endpoint = env('ASSEMBLYAI_ASR_ENDPOINT') || 'wss://streaming.assemblyai.com/v3/ws';

  // language_codes is a JSON-encoded array. Korean primary, English secondary
  // for code-switching (the user toggles EN/中文/KO in the UI).
  const langParam = (() => {
    const raw = language || env('ASSEMBLYAI_ASR_LANGUAGE_CODES') || '["ko","en"]';
    // Accept comma-separated "ko,en" for ease of editing in .env.
    const cleaned = raw.trim().replace(/^["']|["']$/g, '');
    if (cleaned.startsWith('[')) return cleaned;
    const list = cleaned.split(',').map((s) => s.trim()).filter(Boolean);
    return JSON.stringify(list.length ? list : ['ko', 'en']);
  })();

  const params = new URLSearchParams({
    sample_rate: '16000',
    encoding: 'pcm_s16le',
    speech_model: model,
    language_codes: langParam,
    end_of_turn_confidence_threshold: String(Number(env('ASSEMBLYAI_TURN_CONFIDENCE') ?? 0.4)),
    min_end_of_turn_silence: String(Number(env('ASSEMBLYAI_MIN_TURN_SILENCE_MS') ?? 200)),
    max_end_of_turn_silence: String(Number(env('ASSEMBLYAI_MAX_TURN_SILENCE_MS') ?? 800)),
  });

  const url = `${endpoint.replace(/\/$/, '')}?${params.toString()}`;
  const ws = key ? new WebSocket(url, { headers: { Authorization: key } }) : null;

  const state = {
    open: false,
    lastPartial: '',
    lastCommitted: '',
    error: null,
  };

  if (!ws) {
    // No key configured -> simulate silence (caller will fall back to canned
    // inputs, same as before with ElevenLabs).
    return {
      state,
      feed(_pcmBuffer) { return state.lastPartial; },
      commit() { /* no-op */ },
      close() { /* no-op */ },
    };
  }

  ws.on('open', () => {
    console.log('[adapters.asr] AA socket open, url=', url);
    state.open = true;
  });
  ws.on('error', (err) => {
    console.error('[adapters.asr] AA socket error:', err.message, err.code ?? '');
    state.error = `socket: ${err.message}`;
  });
  ws.on('close', (code, reason) => {
    console.error('[adapters.asr] AA socket close:', code, reason?.toString?.() || reason);
  });
  ws.on('unexpected-response', (_req, res) => {
    let body = '';
    res.on('data', (c) => (body += c));
    res.on('end', () => {
      console.error('[adapters.asr] AA handshake failed:', res.statusCode, body.slice(0, 400));
      state.error = `handshake ${res.statusCode}: ${body.slice(0, 240)}`;
    });
  });
  ws.on('message', (raw) => {
    let msg;
    try { msg = JSON.parse(raw.toString()); } catch (e) {
      console.error('[adapters.asr] non-JSON message:', e.message, raw?.slice?.(0, 120));
      return;
    }
    // Debug: log every incoming frame so we can see the exact handshake order.
    // Comment out once stable.
    console.log('[adapters.asr] <-', msg.type, msg.type === 'Turn' ? `eot=${msg.end_of_turn} "${msg.transcript?.slice?.(0, 60)}"` : '');
    if (msg.type === 'Begin') {
      // v3 handshake ack. Older docs sometimes called this "SessionBegins";
      // the real server sends "Begin".
      state.open = true;
    } else if (msg.type === 'Turn') {
      const text = msg.transcript ?? msg.utterance ?? '';
      if (msg.end_of_turn) {
        state.lastCommitted = text;
        onCommitted?.(text);
        // Also push as latest partial so the page shows the final echo until
        // the next turn starts.
        state.lastPartial = text;
        onPartial?.(text);
      } else {
        state.lastPartial = text;
        onPartial?.(text);
      }
    } else if (msg.type === 'Error' || msg.error || msg.error_type || msg.type === 'error') {
      const errMsg =
        msg.error?.message ||
        msg.error ||
        msg.message ||
        msg.error_type ||
        JSON.stringify(msg) ||
        'ASR error';
      state.error = errMsg;
      console.error('[adapters.asr] upstream error:', JSON.stringify(msg));
      onError?.(errMsg);
    }
  });
  ws.on('error', (err) => {
    const detail = {
      message: err.message || 'ASR socket error',
      code: err.code,
      // The ws library attaches the full event in some versions; capture it.
      event: typeof err === 'object' ? Object.keys(err) : null,
    };
    state.error = detail.message;
    console.error('[adapters.asr] socket error:', JSON.stringify(detail), 'readyState=', ws.readyState);
    onError?.(detail.message);
  });
  ws.on('close', (code, reason) => {
    const reasonStr = reason?.toString?.() || (Buffer.isBuffer(reason) ? reason.toString('utf8') : String(reason || ''));
    console.error(`[adapters.asr] closed code=${code} reason="${reasonStr}"`);
    if (!state.open && !state.error) {
      const msg = `ASR socket closed before open (code=${code} reason="${reasonStr}")`.trim();
      console.error('[adapters.asr] closed-before-open', msg);
      state.error = msg;
      onError?.(msg);
    } else if (state.error) {
      console.error('[adapters.asr] close after error', code, reasonStr);
    } else {
      // Normal close after open (we called .close()).
      console.log('[adapters.asr] normal close code=' + code);
    }
    state.open = false;
  });

  return {
    state,
    feed(pcmBuffer) {
      if (ws.readyState !== WebSocket.OPEN) return state.lastPartial;
      // Raw PCM16 LE bytes — no base64 wrap.
      try { ws.send(Buffer.from(pcmBuffer)); } catch (e) { /* socket race */ }
      return state.lastPartial;
    },
    commit() {
      if (ws.readyState !== WebSocket.OPEN) return;
      try { ws.send(JSON.stringify({ type: 'ForceEndpoint' })); } catch { /* race */ }
    },
    close() {
      try {
        if (ws.readyState === WebSocket.OPEN) {
          ws.send(JSON.stringify({ type: 'Terminate' }));
        }
      } catch { /* race */ }
      try { ws.close(); } catch { /* already closed */ }
    },
  };
}

// One-shot ASR for short audio buffers (e.g. microphone previews).
// We open a socket, push the whole buffer, send `ForceEndpoint`, then close
// once we see the first final Turn. Returns the committed text or null.
export async function asr(pcmBuffer) {
  const key = env('ASSEMBLYAI_API_KEY');
  if (!key) return null;

  return new Promise((resolve) => {
    const stream = createAsrStream({
      onCommitted: (text) => { stream.close(); resolve(text || null); },
      onError: () => { stream.close(); resolve(null); },
    });
    // Wait for the socket to open, then stream the buffer.
    const i = setInterval(() => {
      if (stream.state.open || stream.state.error) {
        clearInterval(i);
        if (stream.state.error) return resolve(null);
        stream.feed(pcmBuffer);
        stream.commit();
      }
    }, 20);
    // Hard stop after 5 s so a wedged socket never blocks the call loop.
    setTimeout(() => { clearInterval(i); stream.close(); resolve(null); }, 5000);
  });
}

// ---------- TTS (ElevenLabs streaming | OpenVoice V2 local clone) ----------
//
// Two providers, selected by env. OpenVoice wins if its server is reachable
// because it carries the locally-cloned Lyra voice.
//
//   ElevenLabs
//     POST {ELEVENLABS_TTS_URL or api.elevenlabs.io}/v1/text-to-speech/{voice_id}/stream
//     Headers: xi-api-key, content-type, accept: audio/mpeg
//     Body:    { text, model_id, voice_settings: { stability, similarity_boost, ... } }
//
//   OpenVoice V2 (local)
//     POST {OPENVOICE_TTS_URL}/synthesize
//     Headers: content-type, accept: application/json
//     Body:    { text, lang, voice_ref?, speed? }
//     Reply:   { wav_b64, duration_s, bytes }
//
//   The OpenVoice reply is WAV PCM16; the page accepts whatever base64 audio
//   payload we hand it, so we just pass wav_b64 through. Returns the same
//   shape (base64-encoded audio) regardless of provider.

async function ttsElevenLabs(text, voiceId) {
  const key = env('ELEVENLABS_API_KEY');
  if (!key) return null;

  const voice = voiceId || env('ELEVENLABS_TTS_VOICE_ID') || '21m00Tcm4TlvDq8ikWAM';
  const model = env('ELEVENLABS_TTS_MODEL_ID') || 'eleven_multilingual_v2';
  const host = env('ELEVENLABS_TTS_URL') || 'https://api.elevenlabs.io';
  const url = `${host.replace(/\/$/, '')}/v1/text-to-speech/${encodeURIComponent(voice)}/stream`;

  return fetchBinary(url, {
    method: 'POST',
    headers: {
      'content-type': 'application/json',
      'xi-api-key': key,
      accept: 'audio/mpeg',
    },
    body: JSON.stringify({
      text,
      model_id: model,
      voice_settings: { stability: 0.5, similarity_boost: 0.75 },
    }),
  }, { timeoutMs: 20000 }).then((buf) => Buffer.from(buf).toString('base64'))
    .catch((err) => {
      console.error('[adapters.tts.elevenlabs] failed:', err.message);
      return null;
    });
}

async function ttsOpenVoice(text, voiceId) {
  const base = env('OPENVOICE_TTS_URL') || 'http://localhost:9090';
  const url = `${base.replace(/\/$/, '')}/synthesize`;

  // Lang auto-detect from the text content: Hangul -> ko, else en. The server
  // also has its own detection, but feeding it explicitly avoids an extra pass.
  const lang = /[\uAC00-\uD7AF]/.test(text) ? 'ko' : 'en';

  try {
    const res = await fetchJson(url, {
      method: 'POST',
      headers: { 'content-type': 'application/json', accept: 'application/json' },
      body: JSON.stringify({ text, lang, voice_ref: voiceId || undefined }),
    }, { timeoutMs: 25000 });
    if (!res || !res.wav_b64) return null;
    return res.wav_b64;
  } catch (err) {
    console.error('[adapters.tts.openvoice] failed:', err.message);
    return null;
  }
}

export async function tts(text, voiceId) {
  // ToonStore TTS 캐시: 같은 텍스트 + 음성 조합은 TTS API 호출 없이 재사용.
  const cacheKey = `tts:${hashKey(text + '|' + (voiceId || ''))}`;
  if (toonstoreReady()) {
    const cached = await toonstoreTtsGet(cacheKey);
    if (cached) return cached;
  }

  // Prefer local OpenVoice if its URL responds, fall back to ElevenLabs.
  // OPENVOICE_TTS_URL defaults to localhost:9090 so the local Lyra clone
  // takes over whenever the Python server is running.
  const useOpenVoice = env('OPENVOICE_TTS_URL') !== 'off';

  let audio = null;
  if (useOpenVoice) {
    audio = await ttsOpenVoice(text, voiceId);
    if (!audio && !env('ELEVENLABS_API_KEY')) return null;
  }
  if (!audio) audio = await ttsElevenLabs(text, voiceId);

  // 성공한 오디오는 toonstore에 캐싱 (기본 24h TTL).
  if (audio && toonstoreReady()) {
    await toonstoreTtsSet(cacheKey, audio, { ttlSec: 86400 }).catch(() => {});
  }
  return audio;
}

// ---------- defaults so old callers keep working ----------
//
// session.js still imports `generateTone` from `./audio.js`; nothing in the
// page-facing API has changed — only what happens behind the scenes.
export { generateTone };
