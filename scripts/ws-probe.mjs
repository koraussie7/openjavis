// Tiny WS harness: opens /ws, sends { type: "start", profile: "lyra" }, listens
// for ~3s, prints every server frame. No real audio — just proves the wire
// shape after the adapter refactor.
import WebSocket from 'ws';

const url = process.argv[2] || 'ws://127.0.0.1:8089/ws';
const profile = process.argv[3] || 'lyra';

const ws = new WebSocket(url);
const t0 = Date.now();
const frames = [];

ws.on('open', () => {
  console.log(`[${Date.now() - t0}ms] open`);
  ws.send(JSON.stringify({ type: 'start', profile }));
  setTimeout(() => ws.send(JSON.stringify({ type: 'user', text: 'hello there', partial: false })), 800);
  setTimeout(() => ws.send(JSON.stringify({ type: 'user', text: 'how does this work', partial: false })), 1800);
  setTimeout(() => ws.close(), 6000);
});

ws.on('message', (raw) => {
  try {
    const msg = JSON.parse(raw.toString());
    frames.push(msg);
    if (msg.type === 'line') {
      console.log(`[${Date.now() - t0}ms] line text="${msg.text}" audioLen=${msg.audio?.length}`);
    } else if (msg.type === 'decision') {
      console.log(`[${Date.now() - t0}ms] decision what=${msg.what} action=${msg.action}`);
    } else if (msg.type === 'persona') {
      console.log(`[${Date.now() - t0}ms] persona name="${msg.name}"`);
    } else {
      console.log(`[${Date.now() - t0}ms] ${msg.type}`);
    }
  } catch (e) {
    console.log('non-json frame', e.message);
  }
});

ws.on('close', () => {
  console.log(`[${Date.now() - t0}ms] close. total frames: ${frames.length}`);
  const counts = frames.reduce((m, f) => (m[f.type] = (m[f.type] || 0) + 1, m), {});
  console.log('frame counts:', counts);
  process.exit(0);
});
ws.on('error', (e) => { console.error('error:', e.message); process.exit(1); });
