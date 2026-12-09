// ToonStore (Redis 호환 RESP 프로토콜) 어댑터.
// 음성 에이전트의 세션 기록, TTS 오디오 캐시, 페르소나 캐시, 사용자 프로필을 KV로 저장.
//
// 환경 변수:
//   TOONSTORE_URL  예) toonstore://lyra-toonstore:6379  또는  redis://localhost:6379
//                  unset 이면 모든 연산이 no-op (기존 동작에 영향 없음)
//
// 키 접두사 (충돌 방지):
//   toonstore:session:<sessionId>  -> JSON [{role, content}, ...]   (대화 기록)
//   toonstore:tts:<sha256(text)>   -> base64 오디오                  (TTS 캐시)
//   toonstore:persona:<id>         -> JSON persona                   (페르소나 캐시)
//   toonstore:user:<userId>        -> JSON {preference, fact, ...}   (사용자 선호도/사실)

// ioredis 5.x is CJS and its `exports` map exposes no named ESM bindings, so
// `import { createClient } from 'ioredis'` throws at load time on Node 22+.
// Default-import the module and fall back to the named export for safety.
import IORedis from 'ioredis';

const createClient = IORedis.createClient || IORedis.default?.createClient || IORedis.default || IORedis;

let client = null;
let ready = false;

function env(name) {
  const v = process.env[name];
  return v && v.trim() ? v.trim() : null;
}

function key(ns, id) {
  return `toonstore:${ns}:${id}`;
}

export async function connect() {
  if (ready) return true;
  const url = env('TOONSTORE_URL');
  if (!url) {
    // 설정되지 않으면 silent no-op: 기존 시뮬레이션/모크 동작 유지
    return false;
  }
  try {
    client = createClient(url, {
      lazyConnect: true,
      maxRetriesPerRequest: 1,
      connectTimeout: 3000,
      retryStrategy: () => 1000, // 1초 후 재시도, 매니저가 제어
    });
    await client.connect();
    ready = true;
    console.log('[adapters.toonstore] connected:', url.replace(/:[^:@]+@/, ':***@'));
    return true;
  } catch (err) {
    client = null;
    ready = false;
    console.error('[adapters.toonstore] connect failed:', err.message);
    return false;
  }
}

export function disconnect() {
  if (client) {
    try { client.disconnect(); } catch (e) { /* ignore */ }
    client = null;
    ready = false;
  }
}

export function isReady() {
  return ready && client !== null;
}

// ---------- 세션 대화 기록 ----------

export async function sessionGet(sessionId) {
  if (!isReady()) return null;
  try {
    const raw = await client.get(key('session', sessionId));
    if (!raw) return null;
    return JSON.parse(raw);
  } catch (err) {
    console.error('[adapters.toonstore] sessionGet failed:', err.message);
    return null;
  }
}

export async function sessionSet(sessionId, history, { ttlSec } = {}) {
  if (!isReady()) return false;
  try {
    const raw = JSON.stringify(history);
    const cmd = client.set(key('session', sessionId), raw);
    if (ttlSec) cmd.ex(ttlSec);
    await cmd;
    return true;
  } catch (err) {
    console.error('[adapters.toonstore] sessionSet failed:', err.message);
    return false;
  }
}

export async function sessionDel(sessionId) {
  if (!isReady()) return false;
  try {
    await client.del(key('session', sessionId));
    return true;
  } catch (err) {
    console.error('[adapters.toonstore] sessionDel failed:', err.message);
    return false;
  }
}

// ---------- TTS 오디오 캐시 ----------

export async function ttsGet(textHash) {
  if (!isReady()) return null;
  try {
    return await client.get(key('tts', textHash));
  } catch (err) {
    console.error('[adapters.toonstore] ttsGet failed:', err.message);
    return null;
  }
}

export async function ttsSet(textHash, audioB64, { ttlSec = 86400 } = {}) {
  if (!isReady()) return false;
  try {
    const cmd = client.set(key('tts', textHash), audioB64);
    if (ttlSec) cmd.ex(ttlSec);
    await cmd;
    return true;
  } catch (err) {
    console.error('[adapters.toonstore] ttsSet failed:', err.message);
    return false;
  }
}

// ---------- 페르소나 캐시 ----------

export async function personaGet(personaId) {
  if (!isReady()) return null;
  try {
    const raw = await client.get(key('persona', personaId));
    if (!raw) return null;
    return JSON.parse(raw);
  } catch (err) {
    console.error('[adapters.toonstore] personaGet failed:', err.message);
    return null;
  }
}

export async function personaSet(personaId, persona, { ttlSec } = {}) {
  if (!isReady()) return false;
  try {
    const raw = JSON.stringify(persona);
    const cmd = client.set(key('persona', personaId), raw);
    if (ttlSec) cmd.ex(ttlSec);
    await cmd;
    return true;
  } catch (err) {
    console.error('[adapters.toonstore] personaSet failed:', err.message);
    return false;
  }
}

// ---------- 사용자 선호도 / 장기 기억 ----------

export async function userGet(userId) {
  if (!isReady()) return null;
  try {
    const raw = await client.get(key('user', userId));
    if (!raw) return null;
    return JSON.parse(raw);
  } catch (err) {
    console.error('[adapters.toonstore] userGet failed:', err.message);
    return null;
  }
}

export async function userSet(userId, data, { ttlSec } = {}) {
  if (!isReady()) return false;
  try {
    const raw = JSON.stringify(data);
    const cmd = client.set(key('user', userId), raw);
    if (ttlSec) cmd.ex(ttlSec);
    await cmd;
    return true;
  } catch (err) {
    console.error('[adapters.toonstore] userSet failed:', err.message);
    return false;
  }
}

// ---------- 제네릭 KV (추가 용도) ----------

export async function get(k) {
  if (!isReady()) return null;
  try { return await client.get(k); } catch (err) { console.error('[adapters.toonstore] get failed:', err.message); return null; }
}

export async function set(k, v, { ttlSec } = {}) {
  if (!isReady()) return false;
  try { const cmd = client.set(k, v); if (ttlSec) cmd.ex(ttlSec); await cmd; return true; }
  catch (err) { console.error('[adapters.toonstore] set failed:', err.message); return false; }
}

export async function del(k) {
  if (!isReady()) return false;
  try { await client.del(k); return true; } catch (err) { console.error('[adapters.toonstore] del failed:', err.message); return false; }
}

// ---------- 헬스체크 ----------

export async function health() {
  if (!isReady()) return { ok: false, reason: 'not_configured_or_disconnected' };
  try {
    const pong = await client.ping();
    return { ok: pong === 'PONG', reason: null };
  } catch (err) {
    return { ok: false, reason: err.message };
  }
}