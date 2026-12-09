#!/usr/bin/env node
// Standalone probe: open AssemblyAI realtime v3 WS, log everything, no audio.
import WebSocket from 'ws';

const KEY = '6fb4d3ab4f5549dca911384443844d0b';
if (!KEY || KEY === 'replace-me') {
  console.error('No key set in script');
  process.exit(2);
}

const params = new URLSearchParams({
  sample_rate: '16000',
  encoding: 'pcm_s16le',
  speech_model: 'assemblyai-stt-3-7-realtime-agent',
  language_codes: JSON.stringify(['ko', 'en']),
  end_of_turn_confidence_threshold: '0.4',
  min_end_of_turn_silence: '200',
  max_end_of_turn_silence: '800',
});
const url = `wss://streaming.assemblyai.com/v3/ws?${params.toString()}`;
console.log('[probe] connecting', url);

const ws = new WebSocket(url, { headers: { Authorization: KEY } });

ws.on('open', () => console.log('[probe] OPEN'));
ws.on('message', (raw) => {
  const s = raw.toString();
  console.log('[probe] MSG', s.length > 400 ? s.slice(0, 400) + '...' : s);
});
ws.on('error', (e) => console.error('[probe] ERR', e.message));
ws.on('close', (code, reason) => {
  console.error('[probe] CLOSE', code, reason?.toString?.() || '');
  process.exit(0);
});

// Auto-quit after 8s — we only care about the first few messages.
setTimeout(() => {
  console.log('[probe] timeout, terminating');
  try { ws.send(JSON.stringify({ type: 'Terminate' })); } catch { }
  try { ws.close(); } catch { }
}, 8000);
