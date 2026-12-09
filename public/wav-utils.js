// WAV-format helpers used by public/client.js.
//
// Kept tiny and side-effect free so the page can `<script src="wav-utils.js">`
// before `<script src="client.js">` and use these helpers without a module
// bundler. Exposes a single global `window.LyraWav` that client.js reads.
(function () {
  'use strict';

  // Build an 8 kHz 8-bit mono silence WAV (100 ms) as a blob URL. The page
  // uses this to "warm up" eight pooled <audio> elements on first user
  // interaction so mobile browsers will allow later playback without
  // prompting. Returns a URL.createObjectURL handle.
  function silenceWav() {
    const n = 800;                       // 0.1 s at 8 kHz, 8-bit mono
    const b = new Uint8Array(44 + n);
    const v = new DataView(b.buffer);
    const w = (o, t) => { for (let i = 0; i < t.length; i++) b[o + i] = t.charCodeAt(i); };

    w(0, 'RIFF');                       v.setUint32(4, 36 + n, true);
    w(8, 'WAVEfmt ');                   v.setUint32(16, 16, true);
    v.setUint16(20, 1, true);            // PCM
    v.setUint16(22, 1, true);            // mono
    v.setUint32(24, 8000, true);         // sample rate
    v.setUint32(28, 8000, true);         // byte rate
    v.setUint16(32, 1, true);            // block align
    v.setUint16(34, 8, true);            // bits per sample
    w(36, 'data');                      v.setUint32(40, n, true);
    b.fill(128, 44);                     // silence = midpoint for 8-bit unsigned
    return URL.createObjectURL(new Blob([b], { type: 'audio/wav' }));
  }

  // Format a probability in [0, 1] (or undefined) as a fixed-2 string.
  function fmtProb(v) {
    return (typeof v === 'number' && Number.isFinite(v)) ? v.toFixed(2) : '';
  }

  // Join two consecutive lines of text with a single space, unless the first
  // line already ends in a CJK / Hangul / fullwidth character (which would
  // look weird with a leading space).
  function joinLines(a, b) {
    if (!a) return b;
    const needsSep = !/[㐀-鿿가-힣　-〟\uff00-\uffef]$/.test(a);
    return a + (needsSep ? ' ' : '') + b;
  }

  window.LyraWav = { silenceWav, fmtProb, joinLines };
})();
