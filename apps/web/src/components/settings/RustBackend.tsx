"use client";
// Rust 백엔드 (openlive-rs) — 포팅된 Rust 크레이트가 제공하는 표면을 한 화면에서 본다.
//
// 왜 이 화면이 있나: OpenLive 의 서버·프로토콜·원격제어·ACP·네이티브 입력은
// openlive-rs 의 Rust 크레이트(ol-core / ol-live / ol-acp / ol-remote / ol-server)
// 로 포팅되어 있고, 이 앱은 그 앞단이다. 여태 그 표면은 어디에도 보이지 않아
// "연결됐는지" 확인할 방법이 없었다. 이 탭이 그 확인 지점이다.
//
// 데이터 경로: 이 화면 -> /rust/api/* (공개 터널 경로, 같은 오리진) -> ol-server:8899
import { useCallback, useEffect, useState } from "react";
import { Section } from "./Section";

const BASE = "/rust";

type Probe = { ok: boolean; status: number; body?: unknown; error?: string; ms: number };

const ENDPOINTS: { id: string; path: string; crate: string; what: string }[] = [
  { id: "health", path: "/health", crate: "ol-server", what: "프로세스 생존 · 버전" },
  { id: "providers", path: "/api/providers", crate: "ol-core", what: "에이전트 제공자 목록 (golden 스키마)" },
  { id: "settings", path: "/api/settings", crate: "ol-core", what: "설정 스냅샷" },
  { id: "agents", path: "/api/agents", crate: "ol-core", what: "설치된 코딩 에이전트 프로브" },
  { id: "flow", path: "/api/flow/config", crate: "ol-core", what: "Flow 설정" },
  { id: "voice", path: "/api/voice/engines", crate: "ol-core", what: "음성 엔진 후보 (TTS/VAD/STT)" },
  { id: "remote-state", path: "/api/remote/state", crate: "ol-remote", what: "Slipstream 상태" },
  { id: "remote-info", path: "/api/remote/info", crate: "ol-remote", what: "Slipstream 정보" },
  { id: "acp-engines", path: "/api/acp/engines", crate: "ol-acp", what: "ACP 엔진 (moltis/codex/claude)" },
];

type LiveState = "idle" | "connecting" | "open" | "closed" | "error";

export function RustBackendSettings() {
  const [probes, setProbes] = useState<Record<string, Probe>>({});
  const [busy, setBusy] = useState(false);
  const [live, setLive] = useState<LiveState>("idle");
  const [liveEvents, setLiveEvents] = useState<string[]>([]);
  const [checkedAt, setCheckedAt] = useState<string>("");

  const check = useCallback(async () => {
    setBusy(true);
    const next: Record<string, Probe> = {};
    await Promise.all(
      ENDPOINTS.map(async (e) => {
        const t0 = performance.now();
        try {
          const r = await fetch(BASE + e.path, { cache: "no-store" });
          const text = await r.text();
          let body: unknown = text;
          try { body = JSON.parse(text); } catch { /* not json */ }
          next[e.id] = { ok: r.ok, status: r.status, body, ms: Math.round(performance.now() - t0) };
        } catch (err) {
          next[e.id] = { ok: false, status: 0, error: String(err), ms: Math.round(performance.now() - t0) };
        }
      }),
    );
    setProbes(next);
    setCheckedAt(new Date().toLocaleTimeString());
    setBusy(false);
  }, []);

  useEffect(() => { void check(); }, [check]);

  const testLive = useCallback(() => {
    setLive("connecting");
    setLiveEvents([]);
    const proto = location.protocol === "https:" ? "wss:" : "ws:";
    let ws: WebSocket;
    try {
      ws = new WebSocket(`${proto}//${location.host}${BASE}/live`);
    } catch (err) {
      setLive("error");
      setLiveEvents([String(err)]);
      return;
    }
    const done = (s: LiveState, note: string) => {
      setLive(s);
      setLiveEvents((prev) => [...prev, note]);
      try { ws.close(); } catch { /* already closed */ }
    };
    ws.onopen = () => done("open", "101 Switching Protocols - ol-live 프로토콜 수립");
    ws.onerror = () => done("error", "연결 실패 (Origin 거부이거나 서버 미기동)");
    ws.onclose = (ev) => {
      setLive((prev) => (prev === "open" ? "closed" : prev));
      setLiveEvents((prev) => [...prev, `close ${ev.code}${ev.reason ? " " + ev.reason : ""}`]);
    };
    setTimeout(() => { if (ws.readyState === WebSocket.CONNECTING) done("error", "타임아웃"); }, 6000);
  }, []);

  const okCount = Object.values(probes).filter((p) => p.ok).length;
  const total = ENDPOINTS.length;
  const allOk = okCount === total && total > 0;

  return (
    <>
      <Section id="rust-status" title="Rust 백엔드 상태" desc="이 앱 뒤에서 응답하는 것은 openlive-rs 의 Rust 서버입니다. 아래는 /rust/* 를 직접 찔러 본 결과입니다.">
        <div className="flex flex-wrap items-center gap-2 py-1">
          <span className={`inline-block h-2 w-2 rounded-full ${allOk ? "bg-emerald-500" : okCount ? "bg-amber-500" : "bg-red-500"}`} />
          <span className="text-sm">
            {allOk ? "모든 엔드포인트 정상" : `${okCount}/${total} 응답`}
            {checkedAt && <span className="text-muted-foreground"> · {checkedAt}</span>}
          </span>
          <button
            className="ml-auto rounded-md border border-border px-3 py-1 text-sm disabled:opacity-50"
            onClick={check}
            disabled={busy}
          >
            {busy ? "확인 중…" : "다시 확인"}
          </button>
        </div>
        <ul className="mt-2 divide-y divide-border">
          {ENDPOINTS.map((e) => {
            const p = probes[e.id];
            return (
              <li key={e.id} className="flex flex-wrap items-center gap-2 py-2 text-sm">
                <span className={`h-1.5 w-1.5 shrink-0 rounded-full ${!p ? "bg-muted-foreground/40" : p.ok ? "bg-emerald-500" : "bg-red-500"}`} />
                <code className="font-mono text-xs text-muted-foreground">{BASE}{e.path}</code>
                <span className="text-xs text-muted-foreground">{e.crate}</span>
                <span className="min-w-0 flex-1 truncate text-xs">{e.what}</span>
                <span className="font-mono text-xs tabular-nums">
                  {p ? (p.status || "ERR") : "—"}{p ? ` · ${p.ms}ms` : ""}
                </span>
              </li>
            );
          })}
        </ul>
        {!allOk && okCount === 0 && (
          <p className="mt-2 text-xs text-muted-foreground">
            아무 것도 응답하지 않는다면 ol-server 가 꺼져 있을 수 있습니다:
            <code className="ml-1 font-mono">launchctl kickstart -k gui/$(id -u)/com.user.openjavis.olserver</code>
          </p>
        )}
      </Section>

      <Section id="rust-live" title="라이브 프로토콜" desc="ol-live 의 /live WebSocket 입니다. 연결이 열리면 프로토콜 수립까지 확인된 것입니다.">
        <div className="flex flex-wrap items-center gap-2 py-1">
          <span className="text-sm">상태</span>
          <span className={`rounded-full border px-2 py-0.5 text-xs ${
            live === "open" ? "border-emerald-500/40 text-emerald-600" :
            live === "error" ? "border-red-500/40 text-red-600" :
            live === "connecting" ? "border-amber-500/40 text-amber-600" :
            "border-border text-muted-foreground"
          }`}>
            {live === "idle" ? "미확인" : live === "connecting" ? "연결 중" : live === "open" ? "열림" : live === "closed" ? "닫힘" : "오류"}
          </span>
          <button className="ml-auto rounded-md border border-border px-3 py-1 text-sm" onClick={testLive} disabled={live === "connecting"}>
            연결 테스트
          </button>
        </div>
        {liveEvents.length > 0 && (
          <pre className="mt-2 overflow-x-auto rounded-md bg-muted/40 p-2 font-mono text-xs">{liveEvents.join("\n")}</pre>
        )}
        <p className="mt-2 text-xs text-muted-foreground">
          Origin 이 <code className="font-mono">OPENLIVE_PUBLIC_ORIGINS</code> 에 없으면 403 입니다.
        </p>
      </Section>

      <AcpEngines />

      <Section id="rust-crates" title="포팅된 크레이트" desc="이 앱이 기대는 Rust 표면. 각 항목은 openlive-rs 저장소의 크레이트 하나에 대응합니다.">
        <ul className="divide-y divide-border text-sm">
          {[
            ["ol-server", "axum HTTP/WS 서버 · 이 화면이 부르는 /rust/* 를 제공", "MIT"],
            ["ol-live", "/live WebSocket 프로토콜 (Node live/session.ts 계약의 이식)", "MIT"],
            ["ol-remote", "Slipstream 원격 지원 — 프로세스 관리만, 링크하지 않음", "MIT"],
            ["ol-acp", "ACP(JSON-RPC 2.0) 클라이언트 — moltis/codex/claude", "MIT"],
            ["ol-core", "응답 스키마 (golden/*.json 실응답에서 추출)", "MIT"],
            ["ol-input", "키보드 · OCR · 클립보드 · 화면 캡처 (napi cdylib)", "Apache-2.0"],
            ["openlive-cu", "컴퓨터 제어 헬퍼 — 화면 읽기 / 클릭 / 입력", "Apache-2.0"],
          ].map(([name, what, lic]) => (
            <li key={name} className="flex flex-wrap items-baseline gap-2 py-2">
              <code className="w-28 shrink-0 font-mono text-xs">{name}</code>
              <span className="min-w-0 flex-1 text-xs">{what}</span>
              <span className="text-[10px] uppercase tracking-wide text-muted-foreground">{lic}</span>
            </li>
          ))}
        </ul>
      </Section>
    </>
  );
}

/** ACP 엔진 — moltis / codex / claude 는 모두 같은 ACP(JSON-RPC 2.0 over stdio)를 말한다.
 *  설정 › Rust backend 에서 엔진이 설치돼 있는지, 실제로 핸드셰이크가 되는지 확인한다.
 *  프로브는 initialize + session/new 만 하고 프롬프트를 보내지 않으므로 과금이 없다. */
type Engine = { id: string; name: string; program: string; installed: boolean };
type ProbeResult = { ok: boolean; engine: string; name: string; sessionId?: string; ms?: number; error?: string };

function AcpEngines() {
  const [engines, setEngines] = useState<Engine[] | null>(null);
  const [results, setResults] = useState<Record<string, ProbeResult | "running">>({});
  const [err, setErr] = useState<string | null>(null);

  useEffect(() => {
    let alive = true;
    fetch(`${BASE}/api/acp/engines`, { cache: "no-store" })
      .then((r) => (r.ok ? r.json() : Promise.reject(new Error(`HTTP ${r.status}`))))
      .then((d) => { if (alive) setEngines(d.engines ?? []); })
      .catch((e) => { if (alive) setErr(String(e)); });
    return () => { alive = false; };
  }, []);

  const probe = useCallback(async (id: string) => {
    setResults((r) => ({ ...r, [id]: "running" }));
    try {
      const res = await fetch(`${BASE}/api/acp/probe`, {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({ engine: id }),
      });
      const data: ProbeResult = await res.json().catch(() => ({}) as ProbeResult);
      setResults((r) => ({ ...r, [id]: data }));
    } catch (e) {
      setResults((r) => ({ ...r, [id]: { ok: false, engine: id, name: id, error: String(e) } }));
    }
  }, []);

  return (
    <Section
      id="rust-acp"
      title="ACP 에이전트"
      desc="moltis / codex / claude 는 모두 같은 ACP(JSON-RPC over stdio)를 말합니다. 연결 테스트는 initialize + session/new 만 하고 프롬프트를 보내지 않습니다(과금 없음)."
    >
      {err && <p className="text-xs text-red-600">엔진 목록을 못 읽었다: {err}</p>}
      {!engines && !err && <p className="text-xs text-muted-foreground">불러오는 중…</p>}
      <ul className="divide-y divide-border">
        {(engines ?? []).map((e) => {
          const r = results[e.id];
          return (
            <li key={e.id} className="flex flex-wrap items-center gap-2 py-2 text-sm">
              <span className={`h-1.5 w-1.5 shrink-0 rounded-full ${!e.installed ? "bg-muted-foreground/40" : r === "running" ? "bg-amber-500" : r?.ok ? "bg-emerald-500" : r ? "bg-red-500" : "bg-sky-500"}`} />
              <span className="font-medium">{e.name}</span>
              <code className="font-mono text-xs text-muted-foreground">{e.program}</code>
              {!e.installed && <span className="text-xs text-muted-foreground">미설치</span>}
              <span className="min-w-0 flex-1 truncate font-mono text-[11px] text-muted-foreground">
                {r === "running" ? "핸드셰이크 중…" : r ? (r.ok ? `${r.sessionId} · ${r.ms}ms` : r.error) : ""}
              </span>
              <button
                className="rounded-md border border-border px-2 py-0.5 text-xs disabled:opacity-40"
                disabled={!e.installed || r === "running"}
                onClick={() => probe(e.id)}
              >
                연결 테스트
              </button>
            </li>
          );
        })}
      </ul>
    </Section>
  );
}
