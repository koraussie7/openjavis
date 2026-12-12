#!/usr/bin/env node
// OpenJavis 기기 에이전트 — 사용자 Mac 에서 실행.
//
// 하는 일:
//   1) 페어링 코드로 서비스에 등록 → **기기 전용 토큰** 저장(기기마다 다름)
//   2) 서비스에 **아웃바운드 WebSocket** 으로 연결 유지(NAT 뒤에서도 동작)
//   3) 서비스가 보내는 cu 명령을 로컬 openlive-cu 헬퍼로 전달, 결과를 회신
//
// 실행:
//   node service/agent.mjs --pair ABCD1234 --name "Brian's Mac"
//   node service/agent.mjs                # 저장된 토큰으로 재연결
//
// 보안: 기기 토큰은 ~/.openjavis/device.json (0600) 에만 저장한다.
import { spawn } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, writeFileSync, chmodSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";
import { randomBytes } from "node:crypto";

const args = process.argv.slice(2);
const arg = (k, d) => { const i = args.indexOf(`--${k}`); return i >= 0 ? args[i + 1] : d; };

const SERVICE = (arg("service", process.env.OJ_SERVICE || "http://127.0.0.1:8790")).replace(/\/$/, "");
const STATE_DIR = arg("state-dir", join(homedir(), ".openjavis"));
const STATE = join(STATE_DIR, "device.json");
const HELPER = arg("helper", join(process.cwd(), "native/openlive-cu/target/debug/openlive-cu"));
// 자기만의 런타임 디렉터리를 쓴다(launchd 브리지와 소켓이 충돌하지 않도록).
const RUNTIME = arg("runtime", join(homedir(), ".openjavis", "runtime"));
const SOCK = join(RUNTIME, "cu.sock");

const log = (...a) => console.log(new Date().toISOString().slice(11, 19), ...a);

mkdirSync(STATE_DIR, { recursive: true, mode: 0o700 });

// ── 1) 페어링 ──────────────────────────────────────
async function pair(code, name) {
  const res = await fetch(`${SERVICE}/api/agent/pair`, {
    method: "POST", headers: { "content-type": "application/json" },
    body: JSON.stringify({ code, name: name || "내 Mac" }),
  });
  const data = await res.json();
  if (!res.ok) throw new Error(data.error || "페어링 실패");
  writeFileSync(STATE, JSON.stringify({ ...data, service: SERVICE }, null, 2), { mode: 0o600 });
  chmodSync(STATE, 0o600);
  log("paired:", data.deviceId);
  return data.token;
}

// ── 헬퍼 접근(단일 지속 연결) ──────────────────────
let helperProc = null, sockConn = null, sockBuf = "", seq = 0;
let cuToken = "";   // 헬퍼는 토큰 파일을 읽고 삭제한다 → 기동 시 메모리에 보관
const waiting = new Map();

function ensureHelper() {
  if (helperProc && !helperProc.killed) return;
  if (!existsSync(HELPER)) throw new Error(`helper not found: ${HELPER} (cargo build 먼저)`);
  mkdirSync(RUNTIME, { recursive: true, mode: 0o700 });
  const tokenFile = join(RUNTIME, "agent-cu-token");
  const t = randomBytes(24).toString("base64url");
  cuToken = t;
  writeFileSync(tokenFile, t, { mode: 0o600 }); chmodSync(tokenFile, 0o600);
  helperProc = spawn(HELPER, ["--socket", SOCK, "--token-file", tokenFile], { stdio: ["ignore", "pipe", "pipe"] });
  helperProc.stderr.on("data", (b) => log("helper:", b.toString().trim()));
  helperProc.on("exit", (c) => { log("helper exited", c); helperProc = null; sockConn = null; });
  log("helper started pid", helperProc.pid);
  process.on("exit", () => { try { helperProc?.kill(); } catch {} });
}

async function connectHelper() {
  ensureHelper();
  if (sockConn && !sockConn.destroyed) return sockConn;
  const net = await import("node:net");
  await new Promise((resolve, reject) => {
    let tries = 0;
    const tick = () => {
      const s = net.connect(SOCK, () => { sockConn = s; resolve(); });
      s.on("data", (buf) => {
        sockBuf += buf.toString();
        let i;
        while ((i = sockBuf.indexOf("\n")) >= 0) {
          const line = sockBuf.slice(0, i).trim(); sockBuf = sockBuf.slice(i + 1);
          if (!line) continue;
          let m; try { m = JSON.parse(line); } catch { continue; }
          const w = waiting.get(m.id); if (w) { waiting.delete(m.id); w(m); }
        }
      });
      s.on("error", () => {
        s.destroy();
        if (tries++ > 200) reject(new Error("helper socket never appeared"));
        else setTimeout(tick, 50);
      });
    };
    tick();
  }).catch((e) => {
    // 토큰 파일은 헬퍼가 소비하므로, sockConn 이 없으면 토큰 재생성이 필요하다.
    log("helper connect retry:", e.message);
    sockConn = null;
    throw e;
  });
  return sockConn;
}

async function callHelper(method, params) {
  const s = await connectHelper();
  const id = ++seq;
  return new Promise((resolve) => {
    const timer = setTimeout(() => { waiting.delete(id); resolve({ ok: false, error: { code: "timeout", message: "helper timeout" } }); }, 25000);
    waiting.set(id, (m) => { clearTimeout(timer); resolve(m); });
    s.write(JSON.stringify({ id, token: cuToken, method, params: params ?? {} }) + "\n");
  });
}

// ── 2) 서비스 연결 ─────────────────────────────────
let ws = null, backoff = 1000;

async function connect(token) {
  const url = `${SERVICE.replace(/^http/, "ws")}/agent?token=${encodeURIComponent(token)}`;
  ws = new WebSocket(url);

  ws.onopen = () => { log("connected to service"); backoff = 1000; };
  ws.onmessage = async (ev) => {
    let m; try { m = JSON.parse(ev.data); } catch { return; }
    if (m.type !== "cu") return;
    let result;
    try { result = await callHelper(m.method, m.params); }
    catch (e) { result = { ok: false, error: { code: "helper_unavailable", message: e.message } }; }
    ws.send(JSON.stringify({ type: "cu-result", reqId: m.reqId, result }));
  };
  ws.onclose = () => {
    log(`disconnected — retry in ${backoff}ms`);
    setTimeout(() => connect(token), backoff);
    backoff = Math.min(backoff * 2, 30000);
  };
  ws.onerror = () => { /* onclose 가 재연결 */ };
}

// ── main ─────────────────────────────────────────
const pairCode = arg("pair");
let token;
if (pairCode) token = await pair(pairCode, arg("name", "내 Mac"));
else if (existsSync(STATE)) token = JSON.parse(readFileSync(STATE, "utf8")).token;
else { console.error("기기 토큰이 없습니다. --pair <코드> 로 먼저 등록하세요."); process.exit(1); }

setInterval(() => { if (ws?.readyState === 1) ws.send(JSON.stringify({ type: "ping" })); }, 20000);
connect(token);
