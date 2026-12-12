// OpenJavis 서비스 — 계정/기기 등록/원격 제어 중계.
//
// 구조:
//   브라우저 ──(세션쿠키)──> 이 서버 ──(WS)──> 사용자 Mac 의 기기 에이전트 ──> openlive-cu
//
// 왜 이 구조인가: 사용자마다 자기 Mac 이 있고, 그 Mac 은 NAT/방화벽 뒤에 있다.
// 기기 에이전트가 **밖으로** 연결을 열어두면(아웃바운드 WS) 터널·포트포워딩이 필요 없다.
// 사용자 격리: 모든 기기 접근은 로그인 세션의 userId → 기기 ownerId 로 검증한다.
import http from "node:http";
import { readFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import { WebSocketServer } from "ws";
import * as store from "./store.js";

const PORT = Number(process.env.PORT) || 8790;
const PUBLIC = fileURLToPath(new URL("./public/", import.meta.url));

// deviceId -> ws  (온라인 기기)
const agents = new Map();
// reqId -> {resolve, timer}
const pending = new Map();
let seq = 0;

const json = (res, code, obj) => {
  const b = JSON.stringify(obj);
  res.writeHead(code, { "content-type": "application/json; charset=utf-8", "cache-control": "no-store" });
  res.end(b);
};

const body = (req) => new Promise((resolve, reject) => {
  let n = 0; const parts = [];
  req.on("data", (c) => { n += c.length; if (n > 1e6) { reject(new Error("too large")); req.destroy(); } else parts.push(c); });
  req.on("end", () => { try { resolve(parts.length ? JSON.parse(Buffer.concat(parts)) : {}); } catch { reject(new Error("invalid_json")); } });
  req.on("error", reject);
});

const cookie = (req, name) => {
  const raw = req.headers.cookie || "";
  for (const part of raw.split(";")) {
    const [k, ...v] = part.trim().split("=");
    if (k === name) return decodeURIComponent(v.join("="));
  }
  return null;
};

/** 로그인 세션 필수 */
async function requireUser(req, res) {
  const tok = cookie(req, "oj_session");
  const user = tok && store.sessionUser(tok);
  if (!user) { json(res, 401, { error: "로그인이 필요합니다" }); return null; }
  return user;
}

// Cloudflare Tunnel 뒤에서는 req.url 이 http 로 보인다. 실제 스킴은 헤더로 판단한다.
const isHttps = (req) =>
  (req.headers["x-forwarded-proto"] || "").split(",")[0].trim() === "https";

const MIME = { ".html": "text/html; charset=utf-8", ".js": "text/javascript; charset=utf-8", ".css": "text/css; charset=utf-8", ".svg": "image/svg+xml" };

async function serveStatic(req, res, pathname) {
  const rel = pathname === "/" ? "index.html" : pathname.replace(/^\/+/, "");
  if (rel.includes("..")) return json(res, 400, { error: "bad path" });
  try {
    const buf = await readFile(PUBLIC + rel);
    const ext = rel.slice(rel.lastIndexOf("."));
    res.writeHead(200, { "content-type": MIME[ext] || "application/octet-stream", "cache-control": "no-store" });
    res.end(buf);
  } catch { json(res, 404, { error: "not found" }); }
}

const server = http.createServer(async (req, res) => {
  const url = new URL(req.url, "http://x");
  const p = url.pathname;

  try {
    // ── 공개 API ──────────────────────────────────
    if (p === "/api/signup" && req.method === "POST") {
      const { email, password } = await body(req);
      if (!email || !password || String(password).length < 8) return json(res, 400, { error: "이메일과 8자 이상 비밀번호가 필요합니다" });
      const u = store.createUser(email, password);
      const tok = store.createSession(u.id);
      res.setHeader("set-cookie", `oj_session=${tok}; HttpOnly; SameSite=Lax; Path=/; Max-Age=2592000${isHttps(req) ? "; Secure" : ""}`);
      return json(res, 200, { user: u });
    }
    if (p === "/api/login" && req.method === "POST") {
      const { email, password } = await body(req);
      const u = store.findUser(email || "");
      if (!u || !store.verifyPassword(password || "", u)) return json(res, 401, { error: "이메일 또는 비밀번호가 올바르지 않습니다" });
      const tok = store.createSession(u.id);
      res.setHeader("set-cookie", `oj_session=${tok}; HttpOnly; SameSite=Lax; Path=/; Max-Age=2592000${isHttps(req) ? "; Secure" : ""}`);
      return json(res, 200, { user: { id: u.id, email: u.email } });
    }
    if (p === "/api/logout" && req.method === "POST") {
      const tok = cookie(req, "oj_session");
      if (tok) store.destroySession(tok);
      res.setHeader("set-cookie", "oj_session=; HttpOnly; SameSite=Lax; Path=/; Max-Age=0");
      return json(res, 200, { ok: true });
    }

    // ── 기기 에이전트용 (기기 토큰) ─────────────────
    // 페어링 코드로 기기 등록 → 이후 기기 토큰으로 WS 연결
    if (p === "/api/agent/pair" && req.method === "POST") {
      const { code, name } = await body(req);
      try { return json(res, 200, store.redeemPairCode(code, name)); }
      catch (e) { return json(res, 400, { error: e.message }); }
    }
    if (p === "/api/agent/me" && req.method === "GET") {
      const dev = store.deviceByToken((req.headers.authorization || "").replace(/^Bearer /, ""));
      if (!dev) return json(res, 401, { error: "기기 토큰이 유효하지 않습니다" });
      return json(res, 200, { device: { id: dev.id, name: dev.name }, online: agents.has(dev.id) });
    }

    // ── 로그인 필요 API ──────────────────────────
    // 401 은 **API 경로에만** 적용한다. 정적 UI 는 비로그인에도 보여야 한다.
    if (p.startsWith("/api/")) {
      const user = await requireUser(req, res);
      if (!user) return;
      Object.assign(req, { user });
    }

    const user = req.user;
    if (p === "/api/me") return json(res, 200, { user: { id: user.id, email: user.email } });

    if (p === "/api/devices" && req.method === "GET") {
      const list = store.devicesOf(user.id).map((d) => ({ ...d, online: agents.has(d.id) }));
      return json(res, 200, { devices: list });
    }
    if (p === "/api/pair-code" && req.method === "POST") {
      return json(res, 200, { code: store.issuePairCode(user.id), expiresInSec: 600 });
    }
    if (p.startsWith("/api/devices/") && req.method === "DELETE") {
      const deviceId = p.split("/")[3];
      try { store.removeDevice(user.id, deviceId); return json(res, 200, { ok: true }); }
      catch (e) { return json(res, 404, { error: e.message }); }
    }

    // 원격 제어: 소유권 검증 후 그 사용자의 기기로만 중계
    if (p.match(/^\/api\/devices\/[^/]+\/cu$/) && req.method === "POST") {
      const deviceId = p.split("/")[3];
      const owned = store.devicesOf(user.id).find((d) => d.id === deviceId);
      if (!owned) return json(res, 404, { error: "기기를 찾을 수 없습니다" });
      const ws = agents.get(deviceId);
      if (!ws) return json(res, 503, { error: "기기가 오프라인입니다" });

      const { method, params } = await body(req);
      const reqId = `r${++seq}`;
      const reply = await new Promise((resolve) => {
        const timer = setTimeout(() => { pending.delete(reqId); resolve({ error: "기기 응답 시간 초과", code: "timeout" }); }, 30000);
        pending.set(reqId, { resolve, timer });
        ws.send(JSON.stringify({ type: "cu", reqId, method, params: params ?? {} }));
      });
      return json(res, reply.ok ? 200 : 400, reply);
    }

    // ── 정적 UI ─────────────────────────────────
    if (req.method === "GET") return serveStatic(req, res, p);
    json(res, 404, { error: "not found" });
  } catch (e) {
    json(res, 500, { error: e.message });
  }
});

// ── 기기 에이전트 WebSocket ─────────────────────────
const wss = new WebSocketServer({ noServer: true });
server.on("upgrade", (req, socket, head) => {
  const url = new URL(req.url, "http://x");
  if (url.pathname !== "/agent") { socket.destroy(); return; }
  const token = url.searchParams.get("token") || "";
  const dev = store.deviceByToken(token);
  if (!dev) { socket.write("HTTP/1.1 401 Unauthorized\r\n\r\n"); socket.destroy(); return; }
  wss.handleUpgrade(req, socket, head, (ws) => {
    ws.deviceId = dev.id;
    agents.set(dev.id, ws);
    store.touchDevice(dev.id);
    console.log(`[agent] ${dev.name} (${dev.id}) online`);

    ws.on("message", (raw) => {
      let m; try { m = JSON.parse(raw.toString()); } catch { return; }
      if (m.type === "cu-result") {
        const w = pending.get(m.reqId);
        if (w) { clearTimeout(w.timer); pending.delete(m.reqId); w.resolve(m.result); }
      } else if (m.type === "ping") {
        store.touchDevice(dev.id);
        ws.send(JSON.stringify({ type: "pong" }));
      }
    });
    ws.on("close", () => {
      if (agents.get(dev.id) === ws) agents.delete(dev.id);
      console.log(`[agent] ${dev.name} (${dev.id}) offline`);
    });
  });
});

server.listen(PORT, process.env.HOST || "0.0.0.0", () => {
  console.log(`openjavis service on http://127.0.0.1:${PORT}`);
});
