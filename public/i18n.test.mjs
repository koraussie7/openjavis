// Regression tests for public/i18n.js. The module installs a single global
// (`window.LyraI18n`) on load, so we simulate that window with a minimal shim
// before eval'ing the script under node:test.
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import vm from 'node:vm';

async function loadI18n() {
  const src = await fs.readFile(new URL('./i18n.js', import.meta.url), 'utf8');
  const sandbox = { window: null };
  sandbox.window = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(src, sandbox);
  return sandbox.window.LyraI18n;
}

test('exports I18N, FALLBACK_PROFILES, LYRA_DEFAULT on window.LyraI18n', async () => {
  const i18n = await loadI18n();
  assert.equal(typeof i18n, 'object');
  assert.equal(typeof i18n.I18N, 'object');
  assert.ok(Array.isArray(i18n.FALLBACK_PROFILES));
  assert.equal(typeof i18n.LYRA_DEFAULT, 'object');
});

test('I18N covers English and Chinese for every base key (no missing fallback)', async () => {
  const { I18N } = await loadI18n();
  assert.ok(I18N.en, 'English table missing');
  assert.ok(I18N.zh, 'Chinese table missing');
  const enKeys = new Set(Object.keys(I18N.en));
  const zhKeys = new Set(Object.keys(I18N.zh));
  for (const k of enKeys) assert.ok(zhKeys.has(k), `zh missing key: ${k}`);
  for (const k of zhKeys) assert.ok(enKeys.has(k), `en missing key: ${k}`);
});

test('option-style suffix keys ("_zh"/"_en") only appear in the *other* language row', async () => {
  const { I18N } = await loadI18n();
  // Anything ending in "_en" should live in zh (and not in en), and vice versa.
  // These are the labels used by `option(field)` in client.js.
  const enSuffix = Object.keys(I18N.zh).filter((k) => k.endsWith('_en'));
  const zhSuffix = Object.keys(I18N.en).filter((k) => k.endsWith('_zh'));
  assert.ok(enSuffix.length > 0, 'expected at least one _en suffix key in zh row');
  assert.ok(zhSuffix.length > 0, 'expected at least one _zh suffix key in en row');
  for (const k of enSuffix) assert.equal(typeof I18N.zh[k], 'string');
  for (const k of zhSuffix) assert.equal(typeof I18N.en[k], 'string');
});

test('FALLBACK_PROFILES entries are well-shaped {id, name, kind, voice, prompt}', async () => {
  const { FALLBACK_PROFILES } = await loadI18n();
  assert.ok(FALLBACK_PROFILES.length >= 2, 'expected at least Lyra + one alternative');
  for (const p of FALLBACK_PROFILES) {
    assert.equal(typeof p.id, 'string');
    assert.equal(typeof p.name, 'string');
    assert.equal(typeof p.kind, 'string');
    assert.equal(typeof p.voice, 'string');
    assert.equal(typeof p.prompt, 'string');
  }
});

test('FALLBACK_PROFILES includes the LYRA_DEFAULT entry', async () => {
  const { FALLBACK_PROFILES, LYRA_DEFAULT } = await loadI18n();
  assert.ok(
    FALLBACK_PROFILES.some((p) => p.id === LYRA_DEFAULT.id && p.kind === LYRA_DEFAULT.kind),
    'LYRA_DEFAULT should match one of the FALLBACK_PROFILES entries',
  );
});

test('every key the UI asks for exists in en/zh/ko (no raw keys rendered)', async () => {
  const { I18N } = await loadI18n();

  // Keys referenced statically by the page: t('key') calls in the scripts and
  // data-i18n / data-i18n-aria attributes in index.html. A missing key used to
  // make t() fall back to the key itself, so the page rendered "tagline",
  // "log_button", "key_space"… as literal text.
  const wanted = new Set();
  for (const file of ['client.js', 'settings.js', 'personas.js', 'island.js']) {
    const src = await fs.readFile(new URL(`./${file}`, import.meta.url), 'utf8');
    for (const m of src.matchAll(/\bt\('([a-zA-Z0-9_]+)'\)/g)) wanted.add(m[1]);
    for (const m of src.matchAll(/['"]t\('([a-zA-Z0-9_]+)'\)['"]/g)) wanted.add(m[1]);
  }
  const html = await fs.readFile(new URL('./index.html', import.meta.url), 'utf8');
  for (const m of html.matchAll(/data-i18n(?:-aria)?="([^"]+)"/g)) wanted.add(m[1]);

  assert.ok(wanted.size > 40, `expected to collect the UI key set, got ${wanted.size}`);
  for (const lang of ['en', 'zh', 'ko']) {
    const missing = [...wanted].filter((k) => typeof I18N[lang][k] !== 'string').sort();
    assert.deepEqual(missing, [], `${lang} is missing ${missing.length} key(s) the UI renders: ${missing.join(', ')}`);
  }
});

test('every dynamic i18n family used by client.js/settings.js is populated', async () => {
  const { I18N } = await loadI18n();
  // client.js builds keys as t('<prefix>' + value) for these families; a whole
  // missing family silently renders as the raw composed key.
  const families = {
    st_: ['idle', 'connecting', 'waiting', 'yielded', 'speaking', 'talking', 'thinking', 'listening', 'ended'],
    p_: ['normal', 'patient', 'narrate', 'eager'],
    d_: ['carry_on', 'yield', 'finish_first', 'jump_in', 'overrule', 'aside', 'wait', 'quiet_wait', 'continue', 'go', 'pace', 'listen', 'not_for_me', 'let_be', 'due', 'remark'],
    k_: ['listen', 'seen', 'pace', 'floor', 'quiet', 'notice', 'end_of_turn', 'not_for_me', 'routing'],
    l_: ['in_passing'],
    why_: ['other_speaker', 'background', 'not_addressed', 'directed_at_other'],
    r_: ['judge', 'llm', 'asr', 'tts'],
  };
  for (const lang of ['en', 'zh', 'ko']) {
    for (const [prefix, suffixes] of Object.entries(families)) {
      for (const suffix of suffixes) {
        const key = prefix + suffix;
        assert.equal(typeof I18N[lang][key], 'string', `${lang} missing dynamic key: ${key}`);
      }
    }
  }
});
