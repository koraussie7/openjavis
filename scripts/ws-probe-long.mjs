// Long-running probe: stay connected for 8s, count line/decision frames.
import WebSocket from 'ws';

const url = process.argv[2] || 'ws://127.0.0.1:8089/ws';
const profile = process.argv[3] || 'lyra';
const DURATION = Number(process.argv[4] || 8000);

const ws = new WebSocket(url);
const t0 = Date.now();
const frames = [];

ws.on('open', () => {
  ws.send(JSON.stringify({ type: 'start', profile }));
  setTimeout(() => ws.send(JSON.stringify({ type: 'user', text: 'hi there', partial: false })), 500);
  setTimeout(() => ws.send(JSON.stringify({ type: 'user', text: 'still there?', partial: false })), 3500);
  setTimeout(() => ws.close(), DURATION);
});

ws.on('message', (raw) => {
  try {
    const msg = JSON.parse(raw.toString());
    frames.push(msg);
    const dt = Date.now() - t0;
    if (msg.type === 'line') {
      console.log(`[+${dt}ms] line text="${msg.text}" audioLen=${msg.audio?.length} gen=${msg.gen}`);
    } else if (msg.type === 'decision') {
      console.log(`[+${dt}ms] decision what=${msg.what} action=${msg.action} finished=${msg.finished}`);
    } else {
      console.log(`[+${dt}ms] ${msg.type}${msg.name ? ` name="${msg.name}"` : ''}${msg.pace ? ` pace=${msg.pace}` : ''}`);
    }
  } catch (e) {
    console.log('non-json frame', e.message);
  }
});

ws.on('close', () => {
  const counts = frames.reduce((m, f) => (m[f.type] = (m[f.type] || 0) + 1, m), {});
  console.log('frame counts:', counts);
  process.exit(0);
});
ws.on('error', (e) => { console.error('error:', e.message); process.exit(1); });
