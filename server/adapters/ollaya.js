// Ollaya 로컬 판단 어댑터 (Jev 호환)
// Ollaya는 TypeSafe Jev API와 호환되는 로컬 판단 모델 서버입니다.
// 환경 변수:
//   OLLAYA_BASE_URL  (기본: http://localhost:11435)
//   OLLAYA_API_KEY   (기본: local)
//   OLLAYA_DEFAULT_MODEL (기본: winnow:e4b)
//   JEV_FALLBACK_ENABLED (기본: true — Ollaya 실패 시 Jev 클라우드로 폴백)
//
// Ollaya /v1/judge 요청 형식 (TypeSafe Jev 호환):
//   POST {OLLAYA_BASE_URL}/v1/judge
//   Headers: Authorization: Bearer {OLLAYA_API_KEY}
//   Body: {
//     state: string,          // 판단에 사용할 상황 설명
//     questions: [            // 최대 6개
//       { id, type: "noul"|"choice"|"score", question: string, options?: string[] }
//     ]
//   }
//   Reply: { noul?: number, confidence?: number, choice?: string, score?: number }

const OLLAYA_BASE = process.env.OLLAYA_BASE_URL || 'http://localhost:11435';
const OLLAYA_KEY = process.env.OLLAYA_API_KEY || 'local';
const OLLAYA_MODEL = process.env.OLLAYA_DEFAULT_MODEL || 'winnow:e4b';

const JEV_FALLBACK = process.env.JEV_FALLBACK_ENABLED !== 'false';

async function fetchJsonOllaya(url, init = {}, { timeoutMs = 15000 } = {}) {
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

// session manner → Ollaya 질문 매핑
// Ollaya는 typed question을 받으므로, 세션 매너를 yes/노울 또는 choice 질문으로 변환함.
function buildOllayaQuestions(manner, context = {}) {
  const questions = [];

  // 1) end_of_turn: noul (예/아니오 확률)
  if (manner === 'end_of_turn' || manner === 'user_done') {
    questions.push({
      id: 'end_of_turn',
      type: 'noul',
      question: '사용자의 발화가 종료되어 에이전트가 응답할 차례인가?',
    });
  }

  // 2) manner: choice (액션 선택)
  const mannerOptions = (() => {
    switch (manner) {
      case 'floor': return ['yield', 'carry_on'];
      case 'user_done': return ['continue', 'wait', 'floor'];
      case 'next_line': return ['continue', 'wait'];
      default: return ['continue', 'wait'];
    }
  })();

  questions.push({
    id: 'manner',
    type: 'choice',
    question: '이 시점에서 에이전트가 취해야 할 최적 행동은 무엇인가?',
    options: mannerOptions,
  });

  // 3) pace: choice (응답 속도)
  questions.push({
    id: 'pace',
    type: 'choice',
    question: '에이전트 응답 속도는 어떻게 설정할 것인가?',
    options: ['normal', 'patient', 'narrate', 'eager'],
  });

  return questions;
}

// Ollaya 응답을 session.js가 기대하는 {action, probs, pace, endOfTurn} 형태로 변환
function translateOllayaReply(reply, manner) {
  if (!reply) return null;

  const choice = reply.choice || null;
  const noul = typeof reply.noul === 'number' ? reply.noul : null;
  const confidence = typeof reply.confidence === 'number' ? reply.confidence : null;
  const score = typeof reply.score === 'number' ? reply.score : null;

  // mannerToAction 매핑 (기존 adapters.js와 동일)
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

  const probs = { continue: 0, yield: 0, carry_on: 0, wait: 0, floor: 0, end_of_turn: 0 };
  if (choice) {
    const action = mannerToAction(choice);
    probs[action] = confidence ?? 0.5;
  }

  const endOfTurn = manner === 'end_of_turn'
    ? (noul !== null ? noul > 0.5 : false)
    : (reply.choice === 'yes');

  return {
    action: manner === 'end_of_turn'
      ? (endOfTurn ? 'end_of_turn' : 'carry_on')
      : (choice ? mannerToAction(choice) : 'continue'),
    probs,
    pace: reply.choice === 'pace' ? choice : 'normal',
    endOfTurn,
    raw: reply,
    source: 'ollaya',
  };
}

// Ollaya 서버가 기동되어 있는지 간단 확인 (모델 목록 조회)
async function ollayaPing() {
  try {
    const ctrl = new AbortController();
    const timer = setTimeout(() => ctrl.abort(), 3000);
    const res = await fetch(`${OLLAYA_BASE.replace(/\/+$/, '')}/v1/models`, {
      headers: { Authorization: `Bearer ${OLLAYA_KEY}` },
      signal: ctrl.signal,
    });
    clearTimeout(timer);
    return res.ok;
  } catch {
    return false;
  }
}

// Ollaya로 판단 요청. 성공하면 {action,...} 반환, 실패하면 null.
export async function judgeOllaya(manner, context = {}) {
  const alive = await ollayaPing();
  if (!alive) return null;

  const questions = buildOllayaQuestions(manner, context);
  const state = JSON.stringify({
    persona: { name: context.personaName || 'agent', policies: context.policies || {} },
    transcript: Array.isArray(context.history) ? context.history.slice(-12) : [],
    silence_ms: typeof context.silenceMs === 'number' ? context.silenceMs : 0,
    agent_speaking: !!context.isAgentSpeaking,
    user_speaking: !!context.isUserSpeaking,
    last_partial: context.lastPartial || '',
    last_user_text: context.lastUserText || '',
    mode: manner,
  });

  try {
    const ctrl = new AbortController();
    const timer = setTimeout(() => ctrl.abort(), 8000);
    const res = await fetchJsonOllaya(
      `${OLLAYA_BASE.replace(/\/+$/, '')}/v1/judge`,
      {
        method: 'POST',
        headers: {
          'content-type': 'application/json',
          authorization: `Bearer ${OLLAYA_KEY}`,
        },
        body: JSON.stringify({ state, questions }),
      },
      { timeoutMs: 8000 }
    );
    clearTimeout(timer);
    return translateOllayaReply(res, manner);
  } catch (err) {
    console.error('[adapters.ollaya] failed:', err.message);
    return null;
  }
}

export { OLLAYA_BASE, OLLAYA_MODEL, JEV_FALLBACK };