// Direct unit test for adapter helpers + judge() (mocked fetch).
import * as A from '../server/adapters.js';

let pass = 0, fail = 0;
function eq(name, got, want) {
  const ok = JSON.stringify(got) === JSON.stringify(want);
  if (ok) { pass++; console.log('  ✓', name); }
  else    { fail++; console.log('  ✗', name, '\n    got: ', JSON.stringify(got), '\n    want:', JSON.stringify(want)); }
}

// 1) buildQuestions for "floor" manner
{
  const q = A.buildQuestions('floor');
  console.log('buildQuestions("floor") ->', q.length, 'questions');
  eq('  floor has manner question', q.find(x => x.name === 'manner') != null, true);
  eq('  floor has pace question', q.find(x => x.name === 'pace') != null, true);
}

// 2) buildQuestions for "end_of_turn" manner
{
  const q = A.buildQuestions('end_of_turn');
  eq('  eot has is_end_of_turn', q.find(x => x.name === 'is_end_of_turn') != null, true);
}

// 3) buildState
{
  const s = A.buildState({ name: 'Lyra', policies: { yield_prob: 0.3 } }, 'user_done', {
    history: [{role:'user',content:'hi'}], isUserSpeaking: false, lastPartial: '', lastUserText: 'hi', silenceMs: 800,
  });
  eq('  state.persona.name', s.persona.name, 'Lyra');
  eq('  state.transcript[0].content', s.transcript[0].content, 'hi');
  eq('  state.silence_ms', s.silence_ms, 800);
  eq('  state.mode', s.mode, 'user_done');
}

// 4) translateReply: yield action
{
  const reply = {
    choices: {
      manner:  { picked: 'yield',           scores: { yield: 0.8, carry_on: 0.2 } },
      pace:    { picked: 'patient',         scores: {} },
      is_end_of_turn: { picked: 'no',       scores: {} },
    }
  };
  const out = A.translateReply(reply, 'floor');
  eq('  action = yield', out?.action, 'yield');
  eq('  probs.yield', out?.probs?.yield, 0.8);
  eq('  probs.carry_on', out?.probs?.carry_on, 0.2);
}

// 5) translateReply: end_of_turn via eot=yes
{
  const reply = {
    choices: {
      manner:  { picked: null,              scores: {} },
      pace:    { picked: 'normal',          scores: {} },
      is_end_of_turn: { picked: 'yes',      scores: {} },
    }
  };
  const out = A.translateReply(reply, 'end_of_turn');
  eq('  eot=yes -> end_of_turn', out?.action, 'end_of_turn');
  eq('  endOfTurn', out?.endOfTurn, true);
}

// 6) judge(): real fetch mocked to confirm URL + body shape
{
  let capturedUrl, capturedInit, capturedBody;
  globalThis.fetch = async (url, init) => {
    capturedUrl = url;
    capturedInit = init;
    capturedBody = JSON.parse(init.body);
    return {
      ok: true,
      status: 200,
      json: async () => ({
        choices: {
          manner:        { picked: 'continue', scores: { continue: 0.9, yield: 0.05, carry_on: 0.05 } },
          pace:          { picked: 'normal',   scores: {} },
          is_end_of_turn:{ picked: 'no',       scores: {} },
        }
      })
    };
  };
  process.env.OPENROUTER_API_KEY = 'sk-or-test';
  delete process.env.JEV_JUDGE_URL;
  delete process.env.JEV_JUDGE_KEY;

  const out = await A.judge(null, { name: 'Lyra', policies: {} }, 'user_done', { history: [], silenceMs: 0 });
  eq('  judge URL ends with /api/alpha/decisions', capturedUrl.endsWith('/api/alpha/decisions'), true);
  eq('  URL host', new URL(capturedUrl).host, 'openrouter.ai');
  eq('  auth header set', capturedInit.headers.authorization, 'Bearer sk-or-test');
  eq('  body has questions', Array.isArray(capturedBody.questions), true);
  eq('  body has state', typeof capturedBody.state === 'object', true);
  eq('  body.state.mode', capturedBody.state.mode, 'user_done');
  eq('  action = continue', out?.action, 'continue');
  eq('  probs.continue', out?.probs?.continue, 0.9);
  console.log('  last fetch URL was:', capturedUrl);
}

// 7) judge(): when no key, returns null
{
  delete process.env.OPENROUTER_API_KEY;
  delete process.env.JEV_JUDGE_KEY;
  let called = false;
  globalThis.fetch = async () => { called = true; return { ok: true, json: async () => ({}) }; };
  const out = await A.judge(null, {}, 'floor', {});
  eq('  no key -> no fetch', called, false);
  eq('  no key -> null', out, null);
}

console.log(`\n${pass} passed, ${fail} failed.`);
process.exit(fail ? 1 : 0);
