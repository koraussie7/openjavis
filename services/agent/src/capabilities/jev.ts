// Jev 음성 대화를 OpenLive 의 도구(역량)로 노출한다.
//
// 왜 도구인가:
//   Jev 는 Python 사이드카(:8090)이고 UI 는 이미 Voice 탭에서 쓴다. 그런데
//   **모델이** "전화 걸어줘/음성으로 말해줘" 같은 요청을 스스로 처리하게 하려면
//   도구로도 있어야 한다 (Capabilities 목록에 보이고, 켜고 끌 수 있다).
//
// 사이드카 수명은 voice/jev.ts 가 관리한다(agent 시작 시/미설정이면 503).
// 여기서는 그 HTTP API 만 호출한다.
//
//   GET  /voice/jev/status          설치/실행 상태
//   POST /voice/jev/start           사이드카 기동
//   GET  /voice/jev/api/profiles    프로필 목록
//
// 통화 자체는 HTTP 로 시작할 수 없다. Jev 는 WebSocket(/ws)에서만 통화를
// 시작하므로(첫 메시지 {"type":"start","profile":...,"language":...}),
// 도구는 사이드카를 준비하고 **Voice 창을 열 URL** 을 돌려준다.
//   GET  /voice/jev/api/profiles    프로필 목록

import type { Tool, ToolResult } from "./types.js";

const BASE = "http://127.0.0.1:47823"; // agent 자신 (자기 포트). 아래는 상대 경로만 쓴다.

type Status = { installed: boolean; running: boolean; language?: string };

const ok = <D>(text: string, details: D): ToolResult<D> => ({ content: [{ type: "text", text }], details });

async function call<T>(path: string, init?: RequestInit): Promise<T> {
  const res = await fetch(`${BASE}${path}`, {
    ...init,
    headers: { "content-type": "application/json", ...(init?.headers ?? {}) },
    signal: AbortSignal.timeout(45_000),
  });
  const body = (await res.json().catch(() => ({}))) as Record<string, unknown>;
  if (!res.ok) {
    const msg = typeof body.error === "string" ? body.error : res.statusText;
    throw new Error(`Jev ${path} 실패 (${res.status}): ${msg}`);
  }
  return body as T;
}

export const JEV_TOOLS: Tool[] = [
  {
    name: "jev_status",
    group: "jev",
    description:
      "Check whether the Jev voice assistant is installed and running. Korean speech in and out, full-duplex (it can be interrupted). Use before trying to start a voice call.",
    parameters: { type: "object", properties: {} },
    async execute() {
      const s = await call<Status>("/voice/jev/status");
      const where = s.running ? "실행 중" : s.installed ? "설치됨 · 중지 상태" : "미설치";
      return ok(
        `Jev voice assistant: ${where}${s.language ? ` (language: ${s.language})` : ""}.` +
          (s.installed && !s.running ? " Call jev_start to launch it." : ""),
        s,
      );
    },
  },
  {
    name: "jev_start",
    group: "jev",
    description:
      "Start the Jev voice assistant sidecar so a voice call can begin. Safe to call when already running (returns the current state).",
    parameters: { type: "object", properties: {} },
    async execute() {
      const r = await call<{ ok: boolean; running: boolean }>("/voice/jev/start", { method: "POST" });
      return ok(r.running ? "Jev voice assistant is running." : "Jev started but is not yet reachable — try again in a moment.", r);
    },
  },
  {
    name: "jev_profile_list",
    group: "jev",
    description:
      "List the Jev conversation profiles (personas) available for a voice call, with their language. Korean profile is 'companion_ko' (미나).",
    parameters: { type: "object", properties: {} },
    async execute() {
      const d = await call<{ profiles?: { id: string; name?: string; language?: string }[] }>(
        "/voice/jev/api/profiles",
      );
      const rows = d.profiles ?? [];
      if (!rows.length) return ok("No Jev profiles found.", d);
      const lines = rows.map((p) => `- ${p.id}${p.name ? ` (${p.name})` : ""}${p.language ? ` · ${p.language}` : ""}`);
      return ok(`Jev profiles:\n${lines.join("\n")}`, d);
    },
  },
  {
    name: "jev_call_start",
    group: "jev",
    description:
      "Open a Jev voice call so the user can talk with their microphone. There is no HTTP endpoint for this — calls run over a WebSocket in the Jev window (Voice tab, /api/voice/jev/). This tool starts the sidecar (if needed) and returns the URL to open. Profile companion_ko is Korean.",
    parameters: {
      type: "object",
      properties: {
        profile: { type: "string", description: "Profile id, like companion_ko (Korean) or lyra. Default companion_ko." },
        language: { type: "string", description: "ko or en. Default ko." },
      },
      required: [],
    },
    async execute(args: { profile?: string; language?: string }) {
      const profile = args.profile || "companion_ko";
      const language = args.language || "ko";
      const s = await call<Status>("/voice/jev/status");
      if (!s.installed) {
        throw new Error("Jev is not installed. Run: bash services/jev/install.sh");
      }
      if (!s.running) await call("/voice/jev/start", { method: "POST" });
      // 통화는 WS(/ws) 로만 성립한다. 도구는 열 수 있는 창을 알려준다.
      const url = `/api/voice/jev/?lang=${encodeURIComponent(language)}&profile=${encodeURIComponent(profile)}`;
      return ok(
        `Jev is ready. Open the Voice tab (or ${url}) and press call to talk — Korean profile: ${profile}.`,
        { profile, language, url, ws: "ws://127.0.0.1:8090/ws" },
      );
    },
  },
  {
    name: "jev_call_end",
    group: "jev",
    description:
      "A Jev call is a WebSocket in the Jev window, so this tool cannot hang it up. Tell the user to press hang up in the Voice tab.",
    parameters: { type: "object", properties: {} },
    async execute() {
      return ok("A Jev call runs over a WebSocket in the Voice tab — press hang up there to end it.", {});
    },
  },
];
