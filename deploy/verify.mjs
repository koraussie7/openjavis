#!/usr/bin/env node
// 원격 배포 검증 — 로컬/원격 어디서든 실행.
//   node deploy/verify.mjs https://openjavis.privseai.com [BRIDGE_TOKEN]
import { randomUUID } from "node:crypto";

const BASE = (process.argv[2] || "https://openjavis.privseai.com").replace(/\/$/, "");
const TOKEN = process.argv[3] || process.env.BRIDGE_TOKEN || "";

const results = [];
const check = (name, ok, detail) => {
  results.push({ name, ok });
  console.log(`${ok ? "PASS" : "FAIL"}  ${name}${detail ? `  — ${detail}` : ""}`);
};

async function req(path, { method = "GET", body, auth = true } = {}) {
  const headers = { "content-type": "application/json" };
  if (auth && TOKEN) headers.authorization = `Bearer ${TOKEN}`;
  const ctrl = new AbortController();
  const t = setTimeout(() => ctrl.abort(), 20000);
  try {
    const res = await fetch(`${BASE}${path}`, { method, headers, body: body && JSON.stringify(body), signal: ctrl.signal });
    let json = null;
    try { json = await res.json(); } catch { /* non-JSON */ }
    return { status: res.status, json };
  } catch (e) {
    return { status: 0, error: e.name === "AbortError" ? "timeout" : e.message };
  } finally { clearTimeout(t); }
}

console.log(`target: ${BASE}  (auth: ${TOKEN ? "bearer" : "none"})\n`);

// 1) TLS + health  (525 이면 여기서 바로 실패)
const health = await req("/health", { auth: false });
check("TLS ok + /health reachable", health.status === 200, `status=${health.status}${health.error ? ` ${health.error}` : ""}`);
if (health.status === 525) {
  console.error("\n525 = Cloudflare SSL handshake failed. origin Caddy 에 openjavis.privseai.com vhost/인증서가 없습니다. deploy/install.sh 실행 필요.");
}
check("/health reports helper ready", health.json?.ok === true && health.json?.helper?.protocol === 1,
  JSON.stringify(health.json?.helper ?? health.json?.error ?? null));

// 2) 인증 게이트 (토큰이 설정된 경우에만 의미 있음)
if (TOKEN) {
  const anon = await req("/cu", { method: "POST", body: { method: "listWindows" }, auth: false });
  check("no-token request rejected (401)", anon.status === 401, `status=${anon.status}`);
}

// 3) 실제 호출 (읽기 전용 — 입력을 만들지 않는다)
const win = await req("/cu", { method: "POST", body: { method: "listWindows" } });
check("listWindows returns data", win.status === 200 && win.json?.ok === true,
  `status=${win.status} windows=${win.json?.result?.windows?.length ?? "n/a"}`);

const apps = await req("/cu", { method: "POST", body: { method: "listApps" } });
check("listApps returns data", apps.status === 200 && apps.json?.ok === true,
  `status=${apps.status} apps=${apps.json?.result?.apps?.length ?? "n/a"}`);

// 4) 계약 검사
const bad = await req("/cu", { method: "POST", body: { method: "definitelyNotAMethod" } });
check("unknown method rejected", bad.status === 400 && bad.json?.error === "unknown_method", `status=${bad.status}`);

// 5) 연속 호출 (브리지가 헬퍼 연결을 재사용하는지 — 단일 owner 제약)
const again = await req("/cu", { method: "POST", body: { method: "listApps" } });
check("second call works (connection reuse)", again.status === 200 && again.json?.ok === true, `status=${again.status}`);

const failed = results.filter((r) => !r.ok);
console.log(`\n${results.length - failed.length}/${results.length} checks passed`);
if (failed.length) process.exitCode = 1;
