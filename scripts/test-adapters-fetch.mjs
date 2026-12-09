// Verify server/adapters.js sends the correct HTTP request to the OpenRouter
// Decisions API. No real network — fetch is monkey-patched.
//
// We assert:
//   1) URL = {JEV_JUDGE_URL}/judge
//   2) Authorization: Bearer <OPENROUTER_API_KEY> (JEV_JUDGE_KEY)
//   3) Content-Type: application/json
//   4) Body.choices contain `manner`, `pace`, possibly `is_end_of_turn`
//   5) Body.state mirrors session context (transcript, agent_speaking, etc.)
//   6) translateReply() returns the {action, probs} shape session.js expects.

process.env.JEV_MODE = 'full';
process.env.JEV_JUDGE_URL = 'https://openrouter.ai';
process.env.JEV_JUDGE_KEY = 'sk-or-v1-test-FAKE';
process.env.ELEVENLABS_API_KEY = ''; // disable TTS/ASR for this test
process.env.OPENROUTER_API_KEY = '';

let captured = null;
const realFetch = globalThis.fetch;
globalThis.fetch = async (url, init) => {
  captured = { url, init };
  // Pretend Jev picked "yield" with scores {yield:0.8, carry_on:0.2}.
  return new Response(JSON.stringify({
    choices: {
      manner: { picked: 'yield', scores: { yield: 0.8, carry_on: 0.2 } },
      pace: { picked: 'normal', scores: { normal: 0.7, patient: 0.15, narrate: 0.05, eager: 0.10 } },
      is_end_of_turn: { picked: 'no', scores: { yes: 0.1, no: 0.9 } },
    },
  }), { status: 200, headers: { 'content-type': 'application/json' } });
};

const { judge } = await import('../server/adapters.js');

const profile = {
  name: 'Aria',
  description: 'A friendly demo persona.',
  policies: { yield: 0.6, end_of_turn: 0.5 },
};
const ctx = {
  history: [{ role: 'user', content: 'hi' }, { role: 'assistant', content: 'hello!' }],
  isAgentSpeaking: true,
  isUserSpeaking: true,
  lastPartial: 'hi',
  lastUserText: 'hi',
};

const r = await judge('hi', profile, 'floor', ctx);

globalThis.fetch = realFetch; // restore

const fail = (msg) => { console.error('FAIL:', msg); process.exit(1); };

if (!captured) fail('fetch was not called');
console.log('URL:', captured.url);
if (captured.url !== 'https://openrouter.ai/api/alpha/decisions') fail('URL wrong: ' + captured.url);

const headers = captured.init.headers;
if (!headers.authorization?.startsWith('Bearer ')) fail('Authorization missing');
if (!headers.authorization.includes('sk-or-v1-test-FAKE')) fail('Authorization key wrong');
if (!headers['content-type']?.includes('json')) fail('Content-Type wrong');

const body = JSON.parse(captured.init.body);
if (!body.questions || !body.questions.manner) fail('body.questions.manner missing');
if (!body.questions.pace) fail('body.questions.pace missing');
if (body.model !== 'typesafe/jev-1.14') fail('body.model wrong: ' + body.model);
if (!body.state) fail('body.state missing');
if (body.state.mode !== 'floor') fail('body.state.mode wrong: ' + body.state.mode);
if (body.state.agent_speaking !== true) fail('body.state.agent_speaking wrong');
if (body.state.user_speaking !== true) fail('body.state.user_speaking wrong');
if (!Array.isArray(body.state.transcript)) fail('body.state.transcript not array');
if (body.state.transcript.length !== 2) fail('body.state.transcript length wrong');
if (!body.state.persona) fail('body.state.persona missing');

if (!r) fail('judge() returned null');
if (r.action !== 'yield') fail(`action wrong: ${r.action}`);
if (!r.probs || typeof r.probs.yield !== 'number') fail('probs.yield missing');
if (Math.abs(r.probs.yield - 0.8) > 0.001) fail(`probs.yield wrong: ${r.probs.yield}`);
if (r.pace !== 'normal') fail(`pace wrong: ${r.pace}`);

console.log('OK — adapters.judge() sends the correct Decisions request and translates the reply.');
console.log('translated reply:', JSON.stringify(r, null, 2));
