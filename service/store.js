// 사용자·기기·페어링 코드·세션 저장소. SQLite 대신 JSON 파일(단일 노드, 소규모).
// 사용자별 격리는 모든 조회에 ownerId 를 붙여서 강제한다.
import { randomBytes, scryptSync, timingSafeEqual } from "node:crypto";
import { existsSync, readFileSync, writeFileSync, renameSync } from "node:fs";

const FILE = process.env.DATA_FILE || new URL("./data.json", import.meta.url).pathname;

const empty = () => ({ users: {}, devices: {}, pairs: {}, sessions: {} });
let db = existsSync(FILE) ? JSON.parse(readFileSync(FILE, "utf8")) : empty();

const save = () => {
  const tmp = `${FILE}.tmp`;
  writeFileSync(tmp, JSON.stringify(db, null, 2), { mode: 0o600 });
  renameSync(tmp, FILE);
};

export const id = (n = 16) => randomBytes(n).toString("base64url");

export function hashPassword(pw, salt = id(16)) {
  return { salt, hash: scryptSync(pw, salt, 64).toString("hex") };
}
export function verifyPassword(pw, { salt, hash }) {
  const h = scryptSync(pw, salt, 64);
  return timingSafeEqual(h, Buffer.from(hash, "hex"));
}

// ── users ─────────────────────────────────────────────
export function createUser(email, password) {
  const e = email.trim().toLowerCase();
  if (db.users[e]) throw new Error("이미 가입된 이메일입니다");
  const u = { id: id(12), email: e, ...hashPassword(password), createdAt: Date.now() };
  db.users[e] = u; save();
  return { id: u.id, email: u.email };
}
export const findUser = (email) => db.users[email.trim().toLowerCase()] || null;

// ── sessions (로그인 토큰) ───────────────────────────
export function createSession(userId) {
  const t = id(32);
  db.sessions[t] = { userId, expiresAt: Date.now() + 1000 * 60 * 60 * 24 * 30 };
  save();
  return t;
}
export function sessionUser(token) {
  const s = db.sessions[token];
  if (!s || s.expiresAt < Date.now()) return null;
  return Object.values(db.users).find((u) => u.id === s.userId) || null;
}
export function destroySession(token) { delete db.sessions[token]; save(); }

// ── pair codes (기기 등록) ───────────────────────────
// 8자리 코드: 사용자가 UI 에서 발급 → 기기 에이전트가 입력 → 기기 토큰 발급.
export function issuePairCode(userId) {
  const code = randomBytes(4).toString("hex").toUpperCase();     // 8 hex
  db.pairs[code] = { userId, expiresAt: Date.now() + 1000 * 60 * 10 };   // 10분
  save();
  return code;
}

// 기기 에이전트가 호출. 코드는 1회용.
export function redeemPairCode(code, deviceName) {
  const p = db.pairs[String(code).toUpperCase()];
  if (!p || p.expiresAt < Date.now()) throw new Error("코드가 유효하지 않거나 만료되었습니다");
  delete db.pairs[code.toUpperCase()];
  const token = id(32);
  const dev = { id: id(10), ownerId: p.userId, name: deviceName || "내 Mac", token, createdAt: Date.now(), lastSeenAt: null };
  db.devices[dev.id] = dev; save();
  return { deviceId: dev.id, token };
}

// ── devices ──────────────────────────────────────────
export const devicesOf = (userId) =>
  Object.values(db.devices).filter((d) => d.ownerId === userId)
    .map(({ id, name, createdAt, lastSeenAt }) => ({ id, name, createdAt, lastSeenAt }));

export const deviceByToken = (token) => Object.values(db.devices).find((d) => d.token === token) || null;
export function touchDevice(deviceId) { if (db.devices[deviceId]) { db.devices[deviceId].lastSeenAt = Date.now(); save(); } }
export function removeDevice(userId, deviceId) {
  const d = db.devices[deviceId];
  if (!d || d.ownerId !== userId) throw new Error("기기를 찾을 수 없습니다");
  delete db.devices[deviceId]; save();
}
