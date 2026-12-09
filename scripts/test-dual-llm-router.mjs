// server/adapters.js 의 듀얼 LLM 라우터(routeLLM/classify) 검증.
// 실제 네트워크 없음 — fetch 를 monkey-patch 해서 로컬/클라우드 응답을 흉내낸다.
//
// 시나리오:
//   1) classify(): 짧은 되받기 → short, 복잡 요청 → long
//   2) short: 로컬만 호출되고 클라우드는 호출되지 않는다
//   3) long: 로컬·클라우드 둘 다 호출, onInterim 으로 로컬 프리뷰가 먼저 오고
//            최종은 클라우드 답으로 반환된다
//   4) short 에서 로컬이 실패하면 클라우드로 폴백한다
//   5) long 에서 클라우드가 실패하면 로컬 답으로 마무리한다

// 로컬/클라우드 엔드포인트를 서로 구분되는 URL 로 지정.
process.env.LLM_LOCAL_BASE_URL = 'http://local.test/v1';
process.env.LLM_LOCAL_MODEL = 'local-model';
process.env.LLM_LOCAL_API_KEY = 'local-key';
process.env.LLM_BASE_URL = 'http://cloud.test/v1';
process.env.LLM_MODEL = 'cloud-model';
process.env.LLM_API_KEY = 'cloud-key';
process.env.LLM_LOCAL_GRACE_MS = '50';
process.env.LLM_CLOUD_TIMEOUT_MS = '500';

const { classify, routeLLM } = await import('../server/adapters.js');

const fail = (msg) => { console.error('FAIL:', msg); process.exit(1); };
const eq = (label, got, want) => {
  if (got !== want) fail(`${label}: got ${JSON.stringify(got)} want ${JSON.stringify(want)}`);
  console.log('  ok:', label);
};

// --- 1) classify ---
console.log('[1] classify');
eq('"응" -> short', classify([{ role: 'user', content: '응' }]), 'short');
eq('"ok" -> short', classify([{ role: 'user', content: 'ok' }]), 'short');
eq('"이 함수 리팩터링하고 테스트도 써줘" -> long',
  classify([{ role: 'user', content: '이 함수 리팩터링하고 테스트도 써줘' }]), 'long');
eq('80자 초과 -> long', classify([{ role: 'user', content: 'x'.repeat(90) }]), 'long');

// fetch 흉내: URL host 로 로컬/클라우드 구분, calls 배열에 기록.
function installFetch({ local, cloud }) {
  const calls = [];
  globalThis.fetch = async (url, init) => {
    const host = new URL(url).host;
    calls.push(host);
    const isLocal = host === 'local.test';
    const handler = isLocal ? local : cloud;
    if (handler instanceof Error) throw handler;
    const content = handler; // 문자열 응답
    // stream:true 요청이면 SSE 프레임으로 응답 (callLLMStreaming 경로)
    let body;
    try { body = JSON.parse(init.body); } catch { body = {}; }
    if (body.stream) {
      const sse = 'data: ' + JSON.stringify({ choices: [{ delta: { content } }] }) + '\n\n' +
        'data: [DONE]\n\n';
      return new Response(sse, { status: 200, headers: { 'content-type': 'text/event-stream' } });
    }
    return new Response(JSON.stringify({
      choices: [{ message: { role: 'assistant', content } }],
    }), { status: 200, headers: { 'content-type': 'application/json' } });
  };
  return calls;
}
const realFetch = globalThis.fetch;

// --- 2) short: 로컬만 ---
console.log('[2] short -> local only');
{
  const calls = installFetch({ local: '로컬 즉답', cloud: '클라우드 답' });
  const out = await routeLLM([{ role: 'user', content: '응' }], { name: 'Aria' });
  eq('result', out, '로컬 즉답');
  eq('local called', calls.includes('local.test'), true);
  eq('cloud NOT called', calls.includes('cloud.test'), false);
}

// --- 3) long: 병렬 + interim + cloud final ---
console.log('[3] long -> parallel, interim=local, final=cloud');
{
  const calls = installFetch({ local: '로컬 프리뷰', cloud: '클라우드 최종답' });
  let interim = null;
  const out = await routeLLM(
    [{ role: 'user', content: '이 코드 버그 원인 분석하고 고쳐줘' }],
    { name: 'Aria' },
    { onInterim: (t) => { interim = t; } },
  );
  eq('final result', out, '클라우드 최종답');
  eq('interim', interim, '로컬 프리뷰');
  eq('local called', calls.includes('local.test'), true);
  eq('cloud called', calls.includes('cloud.test'), true);
}

// --- 4) short: 로컬 실패 -> 클라우드 폴백 ---
console.log('[4] short, local fails -> cloud fallback');
{
  const calls = installFetch({ local: new Error('local down'), cloud: '클라우드 폴백' });
  const out = await routeLLM([{ role: 'user', content: '네' }], { name: 'Aria' });
  eq('result', out, '클라우드 폴백');
  eq('cloud called', calls.includes('cloud.test'), true);
}

// --- 5) long: 클라우드 실패 -> 로컬로 마무리 ---
console.log('[5] long, cloud fails -> local final');
{
  const calls = installFetch({ local: '로컬 답', cloud: new Error('cloud down') });
  const out = await routeLLM(
    [{ role: 'user', content: '이 함수 설계랑 구현 설명해줘' }],
    { name: 'Aria' },
    { onInterim: () => { } },
  );
  eq('result', out, '로컬 답');
  eq('local called', calls.includes('local.test'), true);
}

globalThis.fetch = realFetch;
console.log('\nOK — 듀얼 LLM 라우터가 short=로컬, long=병렬(interim→final), 양방향 폴백을 지킨다.');
