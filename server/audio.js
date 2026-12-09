// Tiny utilities for the simulated audio side of the clone.
//
// - `generateTone` makes a 16 kHz mono PCM16 WAV, base64-encoded — the exact shape the
//   `client.js` line/listen handlers expect (an `<audio>` src that just needs to play).
// - `decodePcm` reads a 16 kHz mono Int16 frame buffer and returns a normalised RMS level,
//   which the simulated judge uses as its "did the user speak?" signal.

// Build a WAV that lasts `seconds` at frequency `freq`. The shape is a soft sine with a
// gentle envelope, so the orb's analyser has something to follow and the page does not
// sound like a robot alarm.
export function generateTone(freq, seconds) {
  const sampleRate = 16000;
  const samples = Math.max(1, Math.floor(seconds * sampleRate));
  const buf = Buffer.alloc(44 + samples * 2);
  // RIFF header
  buf.write('RIFF', 0);
  buf.writeUInt32LE(36 + samples * 2, 4);
  buf.write('WAVE', 8);
  buf.write('fmt ', 12);
  buf.writeUInt32LE(16, 16);              // subchunk size
  buf.writeUInt16LE(1, 20);               // PCM
  buf.writeUInt16LE(1, 22);               // mono
  buf.writeUInt32LE(sampleRate, 24);
  buf.writeUInt32LE(sampleRate * 2, 28);  // byte rate
  buf.writeUInt16LE(2, 32);               // block align
  buf.writeUInt16LE(16, 34);              // bits per sample
  buf.write('data', 36);
  buf.writeUInt32LE(samples * 2, 40);

  for (let i = 0; i < samples; i++) {
    const t = i / sampleRate;
    // 30 ms attack / release envelope so the line does not click.
    const env = Math.min(1, t / 0.03, (seconds - t) / 0.03);
    const v = Math.sin(2 * Math.PI * freq * t) * 0.25 * Math.max(0, env);
    const s = Math.max(-1, Math.min(1, v)) * 32767;
    buf.writeInt16LE(s | 0, 44 + i * 2);
  }
  return buf;
}

// Compute the RMS energy of a 16 kHz mono Int16 frame buffer. The clone only needs "is the
// user talking?" so a single normalised value in [0,1] is plenty.
export function decodePcm(buf) {
  if (!buf || buf.byteLength < 2) return 0;
  const view = new DataView(buf.buffer, buf.byteOffset, buf.byteLength);
  let sum = 0;
  for (let i = 0; i < buf.byteLength; i += 2) {
    const s = view.getInt16(i, true) / 32768;
    sum += s * s;
  }
  return Math.sqrt(sum / (buf.byteLength / 2));
}
