// Mimic the browser: open /ws, send start, then 200ms PCM16 frames of
// a 440Hz tone for ~1s, then Terminate. Print every event verbatim.
import WebSocket from 'ws';
const SR = 16000;
const FRAME_MS = 200;
const FRAME_SAMPLES = SR * FRAME_MS / 1000; // 3200 samples = 6400 bytes
const TOTAL_MS = 1200;
const ws = new WebSocket('ws://localhost:8080/ws');
ws.binaryType = 'arraybuffer';
ws.on('open', () => {
  ws.send(JSON.stringify({ type: 'start', profile: 'spicy-aicc' }));
});
ws.on('message', (raw, isBinary) => {
  if (isBinary) {
    console.log('[BIN]', raw.byteLength, 'bytes');
    return;
  }
  const msg = JSON.parse(raw.toString());
  console.log('['+msg.type+']', msg.text ?? msg.action ?? msg.audio ? (msg.audio ? `(audio ${msg.audio.length}b64)` : '') : '');
  if (msg.text) console.log('     text=', JSON.stringify(msg.text));
  if (msg.action) console.log('     action=', msg.action);
});
ws.on('error', (e) => console.error('[WS ERR]', e.message));
ws.on('close', (code, reason) => {
  console.log('[WS CLOSED]', code, reason?.toString() || '');
  process.exit(0);
});
// After start, send a couple of audio frames then close.
setTimeout(() => {
  for (let off = 0; off < TOTAL_MS; off += FRAME_MS) {
    const samples = FRAME_SAMPLES;
    const buf = Buffer.alloc(samples * 2);
    for (let i = 0; i < samples; i++) {
      const t = (off/1000) + i/SR;
      const v = Math.sin(2 * Math.PI * 440 * t) * 0.3 * 32767;
      buf.writeInt16LE(Math.round(v), i*2);
    }
    ws.send(buf);
  }
}, 800);
// Hang up after a couple seconds so we see the close path.
setTimeout(() => { try { ws.close(); } catch {} }, 4500);
