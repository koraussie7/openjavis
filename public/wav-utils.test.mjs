// Regression tests for public/wav-utils.js. The module installs a single
// global (`window.LyraWav`) on load, so we simulate that window with a
// minimal shim before eval'ing the script under node:test.
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import vm from 'node:vm';

async function loadWavUtils() {
  const src = await fs.readFile(new URL('./wav-utils.js', import.meta.url), 'utf8');
  const sandbox = {
    window: null,
    URL: { createObjectURL: () => 'blob:fake', revokeObjectURL: () => {} },
    Blob: class { constructor(parts) { this.parts = parts; } },
  };
  sandbox.window = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(src, sandbox);
  return sandbox.window.LyraWav;
}

test('exports silenceWav, fmtProb, joinLines', async () => {
  const wav = await loadWavUtils();
  assert.equal(typeof wav.silenceWav, 'function');
  assert.equal(typeof wav.fmtProb, 'function');
  assert.equal(typeof wav.joinLines, 'function');
});

test('fmtProb returns a 2-digit string for finite numbers', async () => {
  const wav = await loadWavUtils();
  assert.equal(wav.fmtProb(0.42), '0.42');
  assert.equal(wav.fmtProb(1), '1.00');
  assert.equal(wav.fmtProb(0), '0.00');
  // Non-finite values (undefined, NaN, strings) produce "" so the page does not
  // show "NaN" or "undefined" in a probability bar.
  assert.equal(wav.fmtProb(undefined), '');
  assert.equal(wav.fmtProb(NaN), '');
  assert.equal(wav.fmtProb('0.5'), '');
});

test('joinLines joins two strings with a single space, no space when first ends in CJK', async () => {
  const wav = await loadWavUtils();
  assert.equal(wav.joinLines('', 'hello'), 'hello');
  assert.equal(wav.joinLines('hello', 'world'), 'hello world');
  assert.equal(wav.joinLines('hello.', 'world'), 'hello. world');
  // Last char is a CJK ideograph: skip the space.
  assert.equal(wav.joinLines('안녕', 'world'), '안녕world');
  // Fullwidth punctuation also counts as "no space".
  assert.equal(wav.joinLines('안녕。', 'world'), '안녕。world');
});

test('silenceWav returns a blob URL and never throws', async () => {
  const wav = await loadWavUtils();
  const url = wav.silenceWav();
  assert.match(url, /^blob:/);
});
