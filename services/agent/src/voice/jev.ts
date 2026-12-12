// Jev-Interaction 사이드카 브리지.
//
// 왜 사이드카인가:
//   Jev 는 Python(FastAPI + WebSocket) 스택이라 Node 프로세스 안에 넣을 수 없다.
//   대신 127.0.0.1 의 별도 포트(기본 8080)로 띄우고, 이 모듈이
//     (1) 프로세스 수명을 관리하고 (idle 시 종료),
//     (2) /voice/jev/* 요청을 그쪽으로 프록시하며,
//     (3) WS(/voice/jev/ws) 를 양방향으로 이어준다.
//   OpenLive 의 기존 /voice/tts, /voice/stt 는 전혀 건드리지 않는다.
//
// 실패 정책:
//   Jev 가 설치돼 있지 않거나 키가 없으면 그냥 503 을 돌려주고 OpenLive 는 계속 동작한다.
//   (음성 스튜디오의 기존 기능은 이 모듈과 무관하게 살아있다)

import { spawn, type ChildProcess } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { Hono } from "hono";
import { log } from "../log.js";

const HERE = dirname(fileURLToPath(import.meta.url));
// services/agent/src/voice -> services/jev
const JEV_DIR = resolve(HERE, "..", "..", "..", "jev");
const RUN_SH = join(JEV_DIR, "run.sh");
const VENV_PY = join(JEV_DIR, ".venv", "bin", "python");

// services/jev/.env 의 설정을 읽는다 (없으면 기본값).
// run.sh 와 같은 값을 써야 프록시가 올바른 포트로 붙는다. 8080 은 이 맥에서
// 다른 프로세스가 이미 쓰고 있으므로 기본은 8090 이다.
function readJevEnv(): Record<string, string> {
  const out: Record<string, string> = {};
  try {
    const txt = readFileSync(join(JEV_DIR, ".env"), "utf8");
    for (const line of txt.split("\n")) {
      const m = line.match(/^\s*([A-Z0-9_]+)\s*=\s*(.*)$/);
      if (m && m[1] && m[2] !== undefined) out[m[1]] = m[2].replace(/^["']|["']$/g, "").trim();
    }
  } catch { /* .env 없으면 무시 */ }
  return out;
}
const JEV_ENV = readJevEnv();
const HOST = process.env.JEV_HOST || JEV_ENV.JEV_HOST || "127.0.0.1";
const PORT = Number(process.env.JEV_PORT || JEV_ENV.JEV_PORT || 8090);
const BASE = `http://${HOST}:${PORT}`;
const IDLE_MS = 15 * 60_000;

let child: ChildProcess | null = null;
let starting: Promise<boolean> | null = null;
let idleTimer: NodeJS.Timeout | null = null;

function touch() {
  if (idleTimer) clearTimeout(idleTimer);
  idleTimer = setTimeout(() => {
    if (child && !child.killed) {
      log.debug("voice", "jev: idle timeout, stopping sidecar");
      stop();
    }
  }, IDLE_MS);
  idleTimer.unref?.();
}

export function isInstalled(): boolean {
  return existsSync(RUN_SH) && existsSync(VENV_PY);
}

async function healthy(): Promise<boolean> {
  try {
    const r = await fetch(`${BASE}/api/health`, { signal: AbortSignal.timeout(1500) });
    return r.ok;
  } catch {
    return false;
  }
}

async function ensure(): Promise<boolean> {
  if (await healthy()) return true;
  if (!isInstalled()) return false;
  if (starting) return starting;
  starting = new Promise<boolean>((res) => {
    log.debug("voice", `jev: starting sidecar on ${HOST}:${PORT}`);
    child = spawn("bash", [RUN_SH], {
      cwd: JEV_DIR,
      env: { ...process.env, ...JEV_ENV },
      stdio: ["ignore", "pipe", "pipe"],
    });
    child.stdout?.on("data", (d) => process.stdout.write(`[jev] ${d}`));
    child.stderr?.on("data", (d) => process.stderr.write(`[jev] ${d}`));
    child.on("exit", (code) => {
      log.warn("voice", `jev: sidecar exited code=${code}`);
      child = null;
      starting = null;
    });
    // 최대 20초 대기
    const t0 = Date.now();
    const tick = setInterval(async () => {
      if (await healthy()) {
        clearInterval(tick);
        touch();
        starting = null;
        res(true);
      } else if (Date.now() - t0 > 20_000) {
        clearInterval(tick);
        starting = null;
        res(false);
      }
    }, 500);
  });
  return starting;
}

export function stop() {
  if (idleTimer) { clearTimeout(idleTimer); idleTimer = null; }
  if (child && !child.killed) {
    child.kill("SIGTERM");
    setTimeout(() => child && !child.killed && child.kill("SIGKILL"), 3000).unref?.();
  }
  child = null;
}

// ── 라우트 ────────────────────────────────────────────────────────────────
export const jevRoutes = new Hono();

jevRoutes.get("/status", async (c) => {
  const up = await healthy();
  return c.json({
    installed: isInstalled(),
    running: up,
    base: BASE,
    language: process.env.JEV_LANGUAGE || "ko",
  });
});

jevRoutes.post("/start", async (c) => {
  if (!isInstalled()) {
    return c.json({ ok: false, error: "Jev 미설치 — bash services/jev/install.sh 실행" }, 503);
  }
  const ok = await ensure();
  return c.json({ ok, running: await healthy() }, ok ? 200 : 503);
});

jevRoutes.post("/stop", (c) => {
  stop();
  return c.json({ ok: true });
});

// 나머지 경로는 Jev 로 그대로 전달 (/voice/jev/api/... -> Jev /api/...)
jevRoutes.all("/*", async (c) => {
  if (!(await ensure())) {
    return c.json({ error: "Jev 사이드카가 실행 중이 아닙니다" }, 503);
  }
  touch();
  const url = new URL(c.req.url);
  const sub = url.pathname.replace(/^\/voice\/jev/, "") || "/";
  const target = `${BASE}${sub}${url.search}`;
  try {
    const body = ["GET", "HEAD"].includes(c.req.method) ? undefined : await c.req.arrayBuffer();
    // Drop hop-by-hop headers that undici rejects when re-sending a buffered body
    const h = { ...c.req.header(), host: `${HOST}:${PORT}` };
    for (const k of ["transfer-encoding","content-length","connection","keep-alive"]) delete h[k];
    const r = await fetch(target, {
      method: c.req.method,
      headers: h,
      body,
      signal: AbortSignal.timeout(120_000),
    });
    const out = new Response(r.body, { status: r.status, headers: r.headers });
    return out;
  } catch (e) {
    log.warn("voice", "jev proxy:", e);
    return c.json({ error: "Jev 요청 실패" }, 502);
  }
});
