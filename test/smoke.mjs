#!/usr/bin/env node
// Headless smoke test: confirms the AssemblyAI ASR stream is wired into the
// session and that transcripts flow back to the page.
//
// What it does:
//   1. Connects to ws://localhost:8080/ws (set PORT to override)
//   2. Sends {type:'start', profile} for the first available persona
//   3. Streams a real-speech wav file (16 kHz mono PCM16) in 100ms chunks
//      plus 1 second of silence afterward so AssemblyAI can flush a turn
//   4. Waits up to 25s for any {type:'user', partial:false} message
//   5. Prints PASS / FAIL with the captured transcript
//
// Run with: node test/smoke.mjs
// Requires the server to already be running (e.g. JEV_MODE=full pnpm start).
//
// The wav path can be overridden: ASR_WAV=/path/to/file.wav node test/smoke.mjs

import WebSocket from 'ws';
import { readFileSync, existsSync } from 'node:fs';

const PORT = process.env.PORT || 8080;
const url = `ws://localhost:${PORT}/ws`;

// Pick the first persona so we don't hardcode ids.
const profileId = await (await fetch(`http://localhost:${PORT}/api/profiles`))
  .json()
  .then((list) => {
    if (!Array.isArray(list) || !list.length) throw new Error('no personas available');
    const p = list[0];
    return typeof p === 'string' ? p : (p && p.id) ? p.id : null;
  });
if (!profileId) {
  console.error('[smoke] could not derive a profile id from /api/profiles');
  process.exit(2);
}

// Load a real-speech wav. Default to one of the pre-built female-voice clips
// produced earlier; override with ASR_WAV=...
const WAV_PATH = process.env.ASR_WAV || '/tmp/voice-sample-analysis/female_segments/voice_segment_000.wav';
if (!existsSync(WAV_PATH)) {
  console.error(`[smoke] wav not found: ${WAV_PATH} (set ASR_WAV to override)`);
  process.exit(2);
}
const wav = readFileSync(WAV_PATH);

// Parse 16-bit PCM mono wav header (RIFF/WAVE/fmt  /data) and return raw samples.
function parseWavPcm16Mono(buf) {
  if (buf.toString('ascii', 0, 4) !== 'RIFF' || buf.toString('ascii', 8, 12) !== 'WAVE') {
    throw new Error('not a RIFF/WAVE file');
  }
  let off = 12;
  let sampleRate = 0, numChannels = 0, bitsPerSample = 0;
  let dataOff = 0, dataLen = 0;
  while (off + 8 <= buf.length) {
    const id = buf.toString('ascii', off, off + 4);
    const size = buf.readUInt32LE(off + 4);
    if (id === 'fmt ') {
      const formatTag = buf.readUInt16LE(off + 8);
      numChannels = buf.readUInt16LE(off + 10);
      sampleRate  = buf.readUInt32LE(off + 12);
      bitsPerSample = buf.readUInt16LE(off + 22);
      if (formatTag !== 1 || bitsPerSample !== 16) {
        throw new Error(`unsupported wav format: tag=${formatTag} bits=${bitsPerSample}`);
      }
    } else if (id === 'data') {
      dataOff = off + 8;
      dataLen = size;
      break;
    }
    off += 8 + size + (size & 1); // word-align chunks
  }
  if (!dataOff || !sampleRate) throw new Error('wav missing fmt/data chunks');
  const pcm = buf.subarray(dataOff, dataOff + dataLen);
  if (sampleRate !== 16000) console.warn(`[smoke] WARNING: wav is ${sampleRate}Hz, expected 16000Hz`);
  if (numChannels !== 1) console.warn(`[smoke] WARNING: wav is ${numChannels}ch, expected mono`);
  return pcm;
}

function sendPcmChunks(ws, pcm, chunkMs = 100) {
  // Assume 16kHz/16-bit/mono; 100ms = 1600 samples = 3200 bytes.
  const chunkBytes = (16000 * chunkMs / 1000) * 2;
  let off = 0;
  return new Promise((resolve) => {
    const tick = setInterval(() => {
      if (off >= pcm.length) {
        clearInterval(tick);
        resolve();
        return;
      }
      const slice = pcm.subarray(off, off + chunkBytes);
      off += chunkBytes;
      if (slice.length) ws.send(slice, { binary: true });
    }, chunkMs);
  });
}

function sendSilence(ws, ms, chunkMs = 100) {
  const totalSamples = (16000 * ms) / 1000;
  const chunkSamples = (16000 * chunkMs) / 1000;
  let remaining = totalSamples;
  return new Promise((resolve) => {
    const tick = setInterval(() => {
      const n = Math.min(chunkSamples, remaining);
      remaining -= n;
      ws.send(Buffer.alloc(n * 2), { binary: true });
      if (remaining <= 0) {
        clearInterval(tick);
        resolve();
      }
    }, chunkMs);
  });
}

(async () => {
  const ws = new WebSocket(url);
  const events = [];
  let resolveTranscript;
  const transcriptPromise = new Promise((resolve) => { resolveTranscript = resolve; });

  ws.on('open', async () => {
    console.log(`[smoke] connected to ${url}`);
    console.log(`[smoke] starting session with profile="${profileId}"`);
    ws.send(JSON.stringify({ type: 'start', profile: profileId, language: 'ko' }));

    setTimeout(async () => {
      const pcm = parseWavPcm16Mono(wav);
      const dur = (pcm.length / 2 / 16000).toFixed(2);
      console.log(`[smoke] streaming ${dur}s of speech from ${WAV_PATH}`);
      await sendPcmChunks(ws, pcm);
      console.log('[smoke] streaming 1.0s of trailing silence to flush turn');
      await sendSilence(ws, 1000);
      console.log('[smoke] audio sent, waiting for transcript...');
    }, 500);
  });

  ws.on('message', (data) => {
    if (data.length === 0) return;
    if (data[0] !== 0x7b /* '{' */) return; // skip binary audio echo
    try {
      const msg = JSON.parse(data.toString('utf8'));
      events.push(msg);
      if (msg.type === 'user' && !msg.partial) {
        console.log(`[smoke] FINAL user transcript: "${msg.text}"`);
        resolveTranscript(msg.text);
      } else if (msg.type === 'user' && msg.partial) {
        console.log(`[smoke] partial: "${msg.text}"`);
      } else if (msg.type === 'error') {
        console.error(`[smoke] server error: ${msg.message || JSON.stringify(msg)}`);
      }
    } catch (_) { /* not JSON */ }
  });

  ws.on('error', (err) => {
    console.error(`[smoke] ws error: ${err.message}`);
    process.exit(2);
  });

  const timer = setTimeout(() => {
    console.error('[smoke] TIMEOUT waiting for transcript');
    console.error(`[smoke] events received: ${JSON.stringify(events.map(e => e.type))}`);
    process.exit(1);
  }, 25000);

  const transcript = await transcriptPromise;
  clearTimeout(timer);
  console.log('[smoke] PASS — got transcript:', JSON.stringify(transcript));
  ws.close();
  process.exit(0);
})();
