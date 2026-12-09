#!/usr/bin/env node
// openlive-bridge — openlive-cu (Rust 헬퍼) 를 HTTPS 도메인 뒤로 노출하는 인증 브리지.
//
// 구조:
//   브라우저/클라이언트 --HTTPS--> Caddy --HTTP--> 이 브리지(:8787) --Unix 소켓--> openlive-cu
//
// 왜 브리지가 필요한가:
//   헬퍼는 로컬 유닉스 소켓 + NDJSON + 0600 토큰 파일만 말한다(HTTP 없음).
//   원격에서 붙으려면 (1) HTTP 로 바꾸고 (2) 외부 인증을 붙여야 한다.
//
// 보안:
//   - BRIDGE_TOKEN 이 설정되면 모든 요청에 Authorization: Bearer <token> 요구.
//   - 브리지는 127.0.0.1 에만 바인딩한다(Caddy 가 TLS 종료). 외부에 직접 노출 금지.
//   - 헬퍼 토큰은 이 프로세스만 읽고 절대 응답에 싣지 않는다.
import http from "node:http";
import net from "node:net";
import { readFileSync, existsSync } from "node:fs";

const PORT = Number(process.env.BRIDGE_PORT) || 8787;
const HOST = process.env.BRIDGE_HOST || "127.0.0.1";
const SOCK = process.env.CU_SOCKET || "/run/openjavis-cu/cu.sock";
const TOKEN = process.env.BRIDGE_TOKEN || "";
// 헬퍼 토큰. 주의: openlive-cu 는 시작 시 토큰 파일을 읽고 **삭제**한다.
// 그래서 systemd 가 CU_TOKEN 을 환경변수로 넘겨준다(파일을 다시 읽지 않는다).
// CU_TOKEN 이 없을 때만 파일을 시도한다(수동 테스트용).
const CU_TOKEN_FILE = process.env.CU_TOKEN_FILE || "";
const CU_TOKEN = process.env.CU_TOKEN
  || (CU_TOKEN_FILE && existsSync(CU_TOKEN_FILE) ? readFileSync(CU_TOKEN_FILE, "utf8").trim() : "");
const CU_METHODS = new Set([
  "handshake", "permissions", "requestPermission", "listApps", "listWindows",
  "getAppState", "click", "performSecondaryAction", "setValue", "typeText",
  "pasteText", "pressKey", "hotkey", "scroll", "move", "mouseDown", "mouseUp", "drag",
]);

let seq = 0;
let sock = null;          // 헬퍼와의 지속 연결 (헬퍼는 한 owner 만 받는다)
let sockBuf = "";
const waiting = new Map(); // id -> {resolve, reject, timer}

/**
 * 헬퍼에의 단일 연결을 유지한다. 헬퍼는 owner 가 끊기면 종료하므로,
 * 요청마다 새로 연결하지 않고 하나를 재사용한다.
 */
function ensureConnected() {
  return new Promise((resolve, reject) => {
    if (sock && !sock.destroyed) return resolve(sock);
    let settled = false;
    const s = net.connect(SOCK);
    sock = s;
    sockBuf = "";

    s.once("connect", () => { settled = true; resolve(s); });
    s.once("error", (e) => { if (!settled) { settled = true; reject(e); } failAll(e); });
    s.once("close", () => { failAll(new Error("helper connection closed")); sock = null; });

    s.on("data", (chunk) => {
      sockBuf += chunk.toString();
      let idx;
      while ((idx = sockBuf.indexOf("\n")) >= 0) {
        const line = sockBuf.slice(0, idx).trim();
        sockBuf = sockBuf.slice(idx + 1);
        if (!line) continue;
        let msg;
        try { msg = JSON.parse(line); } catch { continue; }
        const w = waiting.get(msg.id);
        if (!w) continue;
        waiting.delete(msg.id);
        clearTimeout(w.timer);
        w.resolve(msg);
      }
    });
  });
}

const failAll = (err) => {
  for (const [id, w] of waiting) { clearTimeout(w.timer); waiting.delete(id); w.reject(err); }
};

/** 헬퍼에 한 줄 보내고 같은 id 응답을 기다린다(연결 재사용). */
async function callHelper(payload, timeoutMs = 30000) {
  const s = await ensureConnected();
  const id = ++seq;
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => { waiting.delete(id); reject(new Error("helper timeout")); }, timeoutMs);
    waiting.set(id, { resolve, reject, timer });
    s.write(`${JSON.stringify({ id, ...payload })}\n`);
  });
}

const send = (res, code, obj) => {
  const body = JSON.stringify(obj);
  res.writeHead(code, { "content-type": "application/json; charset=utf-8", "cache-control": "no-store" });
  res.end(body);
};

const authorized = (req) => {
  if (!TOKEN) return true;                       // 토큰 미설정 = 로컬 전용 모드
  const h = req.headers.authorization || "";
  return h === `Bearer ${TOKEN}`;
};

/** 요청 본문(최대 4MB, 헬퍼 MAX_LINE 과 동일). */
const readBody = (req, limit = 4 * 1024 * 1024) => new Promise((resolve, reject) => {
  let size = 0; const parts = [];
  req.on("data", (c) => { size += c.length; if (size > limit) { reject(new Error("body too large")); req.destroy(); } else parts.push(c); });
  req.on("end", () => resolve(Buffer.concat(parts).toString() || "{}"));
  req.on("error", reject);
});

const server = http.createServer(async (req, res) => {
  const url = new URL(req.url, "http://x");
  if (url.pathname === "/health") {
    try {
      const hello = await callHelper({ method: "handshake", token: CU_TOKEN }, 5000);
      return send(res, 200, { ok: !!hello.ok, helper: hello.ok ? hello.result : null, error: hello.ok ? undefined : hello.error });
    } catch (e) {
      return send(res, 503, { ok: false, error: "helper_unreachable", detail: e.message });
    }
  }
  if (!authorized(req)) return send(res, 401, { error: "unauthenticated" });

  if (url.pathname === "/cu" && req.method === "POST") {
    let body;
    try { body = JSON.parse(await readBody(req)); } catch { return send(res, 400, { error: "invalid_json" }); }
    if (!CU_METHODS.has(body.method)) return send(res, 400, { error: "unknown_method", method: body.method });
    try {
      const reply = await callHelper({ method: body.method, params: body.params ?? {}, token: CU_TOKEN });
      return send(res, reply.ok ? 200 : 400, reply);
    } catch (e) {
      return send(res, 502, { error: "helper_error", detail: e.message });
    }
  }
  send(res, 404, { error: "not_found" });
});

server.listen(PORT, HOST, () => {
  console.log(`openlive-bridge on http://${HOST}:${PORT} -> ${SOCK}${TOKEN ? " (auth required)" : " (no auth: local only)"}`);
});
