"use client";

// 원격 지원(Slipstream) — "원격 지원 받기"(내 ID/1회용 비번) + "원격 접속하기"(상대 ID).
// 엔진은 Rust ol-server(/api/remote/*)가 담당하고, 이 화면은 상태만 다룬다.
import { useCallback, useEffect, useRef, useState } from "react";
import { Section } from "./Section";

type RemoteState = {
  running: boolean;
  endpoint?: string;
  password?: string;
  server?: string;
  pid?: number;
  error?: string;
  /** 접속(technician) 측 — Rust ol-remote 가 보고한다. */
  connecting?: boolean;
  target?: string;
  /** "gui" = 화면이 보이는 원격 제어, "headless" = 통계만 */
  mode?: string;
};

const post = (path: string) => fetch(`/api/remote/${path}`, { method: "POST" }).then((r) => r.json());
const get = (path: string) => fetch(`/api/remote/${path}`).then((r) => r.json());

export function RemoteSettings() {
  const [state, setState] = useState<RemoteState>({ running: false });
  const [info, setInfo] = useState<RemoteState | null>(null);
  const [busy, setBusy] = useState(false);
  const [msg, setMsg] = useState("");
  const timer = useRef<ReturnType<typeof setInterval> | null>(null);

  const refresh = useCallback(async () => {
    try { setState(await get("state")); } catch { /* 엔진 미기동 */ }
  }, []);

  useEffect(() => {
    get("info").then(setInfo).catch(() => {});
    refresh();
    timer.current = setInterval(refresh, 2000);
    return () => { if (timer.current) clearInterval(timer.current); };
  }, [refresh]);

  async function start() {
    setBusy(true); setMsg("");
    try {
      const r = await post("start");
      if (r.error) setMsg(r.error);
      else setState(r);
    } finally { setBusy(false); }
  }
  async function stop() {
    setBusy(true);
    try { setState(await post("stop")); } finally { setBusy(false); }
  }

  const id = state.endpoint ?? info?.endpoint;
  const copy = (text?: string) => text && navigator.clipboard?.writeText(text);

  return (
    <>
      <Section id="remote-help" title="원격 지원 받기" desc="다른 사람이 내 Mac 화면을 보며 도와줄 수 있게 ID와 1회용 비밀번호를 발급합니다.">
        <Row label="내 접속 ID">
          <code className="font-mono text-sm break-all">{id || "—"}</code>
          {id && <button onClick={() => copy(id)} className="rounded-md border border-border px-2 py-0.5 text-xs">복사</button>}
        </Row>
        <Row label="1회용 비밀번호">
          <code className="font-mono text-sm">{state.password || "—"}</code>
          {state.password && <button onClick={() => copy(state.password)} className="rounded-md border border-border px-2 py-0.5 text-xs">복사</button>}
        </Row>
        <Row label="상태">
          <span>{state.running ? "실행 중" : "중지됨"}</span>
          {state.error && <span className="text-xs text-red-500"> · {state.error}</span>}
        </Row>
        <div className="mt-2 flex gap-2">
          <button className="rounded-md bg-primary px-3 py-1.5 text-sm text-primary-foreground disabled:opacity-50" onClick={start} disabled={busy || state.running}>시작</button>
          <button className="rounded-md border border-border px-3 py-1.5 text-sm disabled:opacity-50" onClick={stop} disabled={busy || !state.running}>중지</button>
        </div>
        <p className="mt-2 text-xs text-muted-foreground">
          상대에게 <b>ID와 비밀번호</b>를 알려주세요. 비밀번호는 세션마다 새로 발급됩니다.
          macOS 는 <b>화면 기록</b>과 <b>손쉬운 사용</b> 권한이 필요합니다.
        </p>
        {msg && <p className="text-xs text-red-500">{msg}</p>}
      </Section>

      <Section id="remote-connect" title="원격 접속하기" desc="상대의 ID와 비밀번호로 그 사람의 Mac 화면에 접속합니다.">
        <p className="text-xs text-muted-foreground">
          상대의 ID와 비밀번호를 입력해 접속합니다. (엔진: slipstream connect)
        </p>
        <ConnectForm engine={state} />
      </Section>
    </>
  );
}

function Row({ label, children }: { label: string; children: React.ReactNode }) {
  return (
    <div className="flex flex-wrap items-center gap-2 py-1.5">
      <span className="w-32 shrink-0 text-label text-muted-foreground">{label}</span>
      <div className="flex min-w-0 flex-1 flex-wrap items-center gap-2">{children}</div>
    </div>
  );
}

function ConnectForm({ engine }: { engine: RemoteState }) {
  const [targetId, setTargetId] = useState("");
  const [pw, setPw] = useState("");
  const [note, setNote] = useState("");
  const [busy, setBusy] = useState(false);
  const [joined, setJoined] = useState(false);

  // ID 는 "123 456 789" 처럼 띄어 써도 받는다 — 엔진은 숫자 9자리만 원한다.
  const id = targetId.replace(/\D/g, "");

  async function connect() {
    setBusy(true); setNote("");
    try {
      const res = await fetch("/api/remote/join", {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({ id, password: pw || undefined, seconds: 180, mode: "gui" }),
      });
      const data = await res.json();
      if (!res.ok) { setNote(data.error || "접속에 실패했습니다"); return; }
      setJoined(true);
      setNote(`접속 중 · 대상 ${data.target ?? id} · ${data.mode === "gui" ? "화면 창 열림" : "연결됨"}`);
    } catch (e) { setNote(String(e)); }
    finally { setBusy(false); }
  }

  // 엔진이 접속 종료(실패 포함)를 보고하면 폼을 원래대로 돌려놓는다.
  useEffect(() => {
    if (joined && !engine.connecting) {
      setJoined(false);
      setNote(engine.error ? `접속 실패: ${engine.error}` : "접속이 종료되었습니다");
    }
  }, [engine.connecting, engine.error, joined]);

  async function leave() {
    setBusy(true);
    try {
      await fetch("/api/remote/leave", { method: "POST" });
      setJoined(false); setNote("접속을 종료했습니다");
    } catch (e) { setNote(String(e)); }
    finally { setBusy(false); }
  }

  return (
    <>
      <Row label="상대 ID">
        <input className="rounded-md border border-border bg-background px-2 py-1 text-sm" value={targetId} onChange={(e) => setTargetId(e.target.value)} placeholder="예: 123 456 789" disabled={joined} />
        {id.length > 0 && id.length !== 9 && <span className="text-xs text-destructive">9자리 숫자</span>}
      </Row>
      <Row label="비밀번호">
        <input className="rounded-md border border-border bg-background px-2 py-1 text-sm" value={pw} onChange={(e) => setPw(e.target.value)} placeholder="1회용 비밀번호" disabled={joined} />
      </Row>
      {!joined ? (
        <button
          onClick={() => void connect()}
          disabled={id.length !== 9 || !pw || busy}
          className="rounded-md bg-primary px-3 py-1.5 text-sm text-primary-foreground disabled:opacity-50"
        >
          {busy ? "접속 중…" : "접속"}
        </button>
      ) : (
        <button
          onClick={() => void leave()}
          disabled={busy}
          className="rounded-md border border-border px-3 py-1.5 text-sm disabled:opacity-50"
        >
          {busy ? "종료 중…" : "접속 종료"}
        </button>
      )}
      {note && <p className="mt-2 text-xs text-muted-foreground">{note}</p>}
    </>
  );
}
