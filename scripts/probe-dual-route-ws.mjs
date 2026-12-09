// 듀얼 라우팅 end-to-end 검증: 실제 openlive 세션(/ws)에 한국어 '긴' 요청을 보내
// line 프레임의 phase(interim=로컬 프리뷰 / final=클라우드 최종) 흐름을 관찰한다.
//
// 사용:
//   node scripts/probe-dual-route-ws.mjs ws://127.0.0.1:8181/ws lyra-ko
import WebSocket from 'ws';

const url = process.argv[2] || 'ws://127.0.0.1:8181/ws';
const profile = process.argv[3] || 'lyra-ko';
// classify()가 'long'으로 판정하도록 복잡 신호 포함.
const LONG_MSG = '이 코드에서 버그 원인을 분석하고 어떻게 고쳐야 하는지 자세히 설명해줘';

const ws = new WebSocket(url);
const t0 = Date.now();
const lines = [];

ws.on('open', () => {
  console.log(`[${Date.now() - t0}ms] open`);
  ws.send(JSON.stringify({ type: 'start', profile }));
  // 인사(line) 재생이 끝나고 agent 가 유휴 상태가 되도록 충분히 기다린 뒤 long 전송.
  setTimeout(() => {
    console.log(`[${Date.now() - t0}ms] -> user(long): ${LONG_MSG}`);
    ws.send(JSON.stringify({ type: 'user', text: LONG_MSG, partial: false }));
  }, 7000);
  setTimeout(() => ws.close(), 20000);
});

ws.on('message', (raw) => {
  let m; try { m = JSON.parse(raw.toString()); } catch { return; }
  const ts = Date.now() - t0;
  if (m.type === 'line') {
    lines.push({ ts, phase: m.phase || 'final', text: m.text });
    console.log(`[${ts}ms] line phase=${m.phase || 'final'} text="${(m.text || '').slice(0, 60)}"`);
  } else if (m.type === 'persona' || m.type === 'decision') {
    console.log(`[${ts}ms] ${m.type}${m.what ? ' what=' + m.what : ''}${m.name ? ' name=' + m.name : ''}`);
  }
});

ws.on('close', () => {
  console.log(`\n[${Date.now() - t0}ms] close`);
  const interims = lines.filter((l) => l.phase === 'interim');
  const finals = lines.filter((l) => l.phase === 'final');
  console.log(`line frames: interim=${interims.length} final=${finals.length}`);
  if (interims.length > 0) {
    console.log('  ✅ interim(로컬 프리뷰) 관찰됨:', interims[0].ts + 'ms');
  } else {
    console.log('  ⚠️ interim 없음 (로컬이 grace 초과 or 캐시). final만 관찰.');
  }
  console.log(finals.length > 0 ? '  ✅ final(클라우드/최종) 관찰됨' : '  ⚠️ final 없음');
  process.exit(0);
});
ws.on('error', (e) => { console.error('error:', e.message); process.exit(1); });
