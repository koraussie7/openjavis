#!/usr/bin/env node
/**
 * golden/api 캡처기 — E1 Core & Contract 소유.
 *
 * 목적: Node 에이전트(:8790)의 **실제 응답**을 golden JSON 으로 떠서,
 *       Rust 포팅이 같은 계약을 내는지 `golden_diff.rs` 로 대조한다.
 *
 * 원칙
 *  - **읽기 전용 GET 만** 캡처한다. POST/PUT/DELETE 는 상태를 바꾸므로 제외.
 *  - 비결정적 값(타임스탬프·PID·포트·경로·토큰)은 **마스킹**한다.
 *    마스킹 규칙은 `MASK` 에 모아 두고, Rust 쪽 diff 가 같은 규칙을 쓴다.
 *  - 실패(연결 없음/4xx/5xx)도 **기록**한다. "이 라우트는 Node 에서 이렇게 실패한다"도 계약이다.
 *
 * 사용
 *   node scripts/capture-golden.mjs
 *   OPENLIVE_AGENT=http://localhost:8790 OPENLIVE_AGENT_SECRET=... node scripts/capture-golden.mjs
 *   node scripts/capture-golden.mjs --only voice
 */
import { mkdir, writeFile } from "node:fs/promises";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..");
const OUT = join(ROOT, "golden", "api");
const BASE = process.env.OPENLIVE_AGENT ?? "http://localhost:8790";
const SECRET = process.env.OPENLIVE_AGENT_SECRET ?? "";
const ONLY = process.argv.includes("--only")
  ? process.argv[process.argv.indexOf("--only") + 1]
  : null;

/** server.ts 의 `app.route()` 접두사와 일치해야 한다. */
const ROUTES = [
  // 최상위 (server.ts)
  { path: "/health", expect: 200 },
  // /voice (voice/routes.ts)
  { path: "/voice/engines", expect: 200 },
  { path: "/voice/model", expect: 200 },
  { path: "/voice/profiles", expect: 200 },
  { path: "/voice/perf", expect: 200 },
  { path: "/voice/addressee", expect: 200 },
  { path: "/voice/voiceprint", expect: 200 },
  // /voice/jev (voice/jev.ts)
  { path: "/voice/jev/status", expect: 200 },
  // /agents (agents/models-route.ts)
  // ?agent= 필요 — 없으면 400 "unknown agent" (계약의 일부라 그대로 캡처)
  { path: "/agents/models?agent=claude-code", expect: 200 },
  { path: "/agents/sessions?agent=claude-code", expect: 200 },
  // /dictate (dictate/routes.ts)
  // POST 전용 — GET 은 404.
  { path: "/dictate/warm", expect: 404 },
  // /connectors (connectors/routes.ts)
  { path: "/connectors", expect: 200 },
  // /skills (skills/routes.ts)
  { path: "/skills", expect: 200 },
  // /capabilities (capabilities/routes.ts)
  { path: "/capabilities", expect: 200 },
  // POST 전용 — GET 은 404.
  { path: "/capabilities/on-demand", expect: 404 },
  // /edits (capabilities/edit-routes.ts)
  { path: "/edits", expect: 200 },
  // /memory (memory/routes.ts)
  { path: "/memory", expect: 200 },
  // /computer (computer/routes.ts)
  { path: "/computer/permissions", expect: 200 },
  // /reminders (reminders/routes.ts)
  { path: "/reminders", expect: 200 },
];

/**
 * 마스킹 — **JSON 객체 수준**에서 한다.
 *
 * 왜 텍스트 치환이 아니냐: 숫자 자리에 `"<PID>"` 같은 문자열을 넣으면 JSON 이 깨지고,
 * 따옴표를 빼면 타입이 바뀐다. 실제로 두 번 깨졌다. 객체를 순회하며 값만 바꾸면
 * **항상 유효한 JSON** 이 나온다.
 *
 * Rust `golden_diff.rs` 의 `mask_value()` 와 1:1 로 유지한다.
 */
const ISO = /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.\d+)?Z?$/;
const UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;
const ABS_PATH = /^\/(?:Users|home|Volumes|private\/var|var\/folders)\/.*/;
const SECRET_KEY = /secret|token|password|apikey|api_key/i;
const PID_KEY = /^pid$/;
const BIG_BYTES = /(?:bytes?|pid)$/i;

function maskValue(v, key = "") {
  if (Array.isArray(v)) return v.map((x) => maskValue(x, key));
  if (v && typeof v === "object") {
    const o = {};
    for (const [k, val] of Object.entries(v)) o[k] = maskValue(val, k);
    return o;
  }
  if (typeof v === "string") {
    if (ISO.test(v)) return "<TIMESTAMP>";
    if (UUID.test(v)) return "<UUID>";
    if (ABS_PATH.test(v)) return "/<PATH>";
    if (SECRET_KEY.test(key)) return "<REDACTED>";
    // ★ 문자열 **안에** 박힌 절대경로도 지운다.
    //   세션 제목이 "Run /Users/<user>/... " 처럼 경로를 포함하기 때문에
    //   전체 일치(ABS_PATH)만으로는 부족하다 — 실제로 개인정보가 새어 나갔다.
    // ★ 모델 ID 에 박힌 hex 인코딩 경로.
    //   `anthropic/claude-ccr-h3131302047617465...` 를 디코딩하면
    //   "110 Gateway/deepseek-v4-f...", "Ollama Local/dolphin..." 처럼
    //   **사용자의 로컬 게이트웨이/모델 구성**이 그대로 드러난다.
    return v
      .replace(/\/Users\/[^\s"'\n]+/g, "/<PATH>")
      .replace(/\/home\/[^\s"'\n]+/g, "/<PATH>")
      .replace(/\/Volumes\/[^\s"'\n]+/g, "/<PATH>")
      .replace(/(claude-ccr-h)[0-9a-f]{16,}/g, "$1<HEX>");
  }
  if (typeof v === "number") {
    if (PID_KEY.test(key) || BIG_BYTES.test(key)) return "<NUMBER>";
    return v;
  }
  return v;
}

function canonicalize(body) {
  try {
    return JSON.stringify(stabilize(maskValue(JSON.parse(body))), null, 2);
  } catch {
    return maskText(body);
  }
}

/** JSON 이 아닌 응답(HTML/에러 문자열)용 최소 마스킹. */
function maskText(t) {
  return t
    .replace(/\/Users\/[^"\s]+/g, "/<PATH>")
    .replace(/http:\/\/(?:localhost|127\.0\.0\.1):\d+/g, "http://<HOST>");
}

function stabilize(v) {
  if (Array.isArray(v)) {
    const arr = v.map(stabilize);
    if (arr.length > 1 && arr.every((x) => x && typeof x === "object" && !Array.isArray(x))) {
      const key = ["id", "name", "family", "path"].find((k) => k in arr[0]);
      if (key) arr.sort((a, b) => String(a[key]).localeCompare(String(b[key])));
    }
    return arr;
  }
  if (v && typeof v === "object") {
    const o = {};
    for (const k of Object.keys(v).sort()) o[k] = stabilize(v[k]);
    return o;
  }
  return v;
}

async function capture(route) {
  const url = BASE + route.path;
  const started = Date.now();
  let status = 0;
  let body = "";
  let error = null;
  try {
    const res = await fetch(url, {
      headers: SECRET ? { "x-openlive-secret": SECRET } : {},
      signal: AbortSignal.timeout(45000),
    });
    status = res.status;
    body = await res.text();
  } catch (e) {
    error = String(e?.message ?? e);
  }
  const canon = canonicalize(body);
  return {
    path: route.path,
    method: "GET",
    status,
    error,
    durationMs: Date.now() - started,
    contentType: "application/json",
    body: canon,
    meta: {
      expect: route.expect,
      masked: canon !== body,
      bytes: Buffer.byteLength(body),
      capturedAt: "<TIMESTAMP>",
    },
  };
}

async function main() {
  const routes = ONLY ? ROUTES.filter((r) => r.path.includes(ONLY)) : ROUTES;
  await mkdir(OUT, { recursive: true });
  const index = { base: "http://<HOST>", count: 0, routes: [] };
  const warnings = [];

  for (const route of routes) {
    const rec = await capture(route);
    const name =
      route.path
        .split("?")[0]
        .replace(/^\//, "")
        .replace(/\//g, "_")
        .replace(/[^A-Za-z0-9_-]/g, "-") +
      (route.path.includes("?") ? "__" + route.path.split("?")[1].replace(/[^A-Za-z0-9_-]/g, "-") : "") ||
      "root";
    await writeFile(join(OUT, `${name}.json`), JSON.stringify(rec, null, 2) + "\n");
    index.routes.push({ path: route.path, status: rec.status, file: `${name}.json` });
    if (rec.status !== route.expect) {
      warnings.push(`${route.path}: 기대 ${route.expect} 실제 ${rec.status}${rec.error ? ` (${rec.error})` : ""}`);
    }
    process.stdout.write(`  ${String(rec.status).padStart(3)} ${route.path}\n`);
  }

  index.count = index.routes.length;
  await writeFile(join(OUT, "_index.json"), JSON.stringify(index, null, 2) + "\n");
  console.log(`\n${index.count}개 캡처 → ${OUT}`);
  if (warnings.length) {
    console.log("\n⚠ 기대와 다른 응답:");
    for (const w of warnings) console.log("  " + w);
  }
}

main().catch((e) => { console.error(e); process.exit(1); });
