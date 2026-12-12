"use client";

// Jev — 풀듀플렉스 음성 대화 (사이드카)
//
// 이 화면은 services/jev 의 Python 서버(:8090)를 agent 프록시(/voice/jev)로 제어한다.
//   · 미설치/미기동이면 안내하고 "시작" 버튼을 보여준다
//   · 기동되면 Jev 웹 UI 를 iframe 으로 띄운다 (같은 프로세스의 독립 UI)
//
// 왜 iframe 인가: Jev 의 UI 는 FastAPI 가 내려주는 독립 페이지다. OpenLive 의
// 다시 만드는 대신 그대로 내장하면, 대화/보이스/프로필 변경 같은 Jev 기능이
// 자동으로 함께 온다. 오리진이 달라도 사이드카라서 문제없다.

import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Mic, Play, Square, Loader2, ExternalLink } from "lucide-react";

// agent 의 /voice REST 를 Next 의 /api/voice 프록시(동일 오리진)로 부른다.
const J = async <T,>(path: string, init?: RequestInit): Promise<T> => {
  const r = await fetch(`/api/voice/jev${path}`, init);
  const body = await r.json().catch(() => ({}));
  if (!r.ok) throw new Error(body?.error ?? r.statusText);
  return body as T;
};

type Status = {
  installed: boolean;
  running: boolean;
  base: string;
  language: string;
};

const NO_PROFILE_HINT = "services/jev/.env 의 LLM/ASR 설정을 확인하세요.";

export function VoiceHome() {
  const [status, setStatus] = useState<Status | null>(null);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const poll = useRef<ReturnType<typeof setInterval> | null>(null);

  const refresh = useCallback(async () => {
    try {
      const s = await J<Status>("/status");
      setStatus(s);
      setErr(null);
    } catch (e) {
      setErr(e instanceof Error ? e.message : String(e));
    }
  }, []);

  useEffect(() => {
    void refresh();
    poll.current = setInterval(refresh, 5000);
    return () => {
      if (poll.current) clearInterval(poll.current);
    };
  }, [refresh]);

  const start = useCallback(async () => {
    setBusy(true);
    setErr(null);
    try {
      await J("/start", { method: "POST" });
      await refresh();
    } catch (e) {
      setErr(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  }, [refresh]);

  const stop = useCallback(async () => {
    setBusy(true);
    try {
      await J("/stop", { method: "POST" });
      await refresh();
    } finally {
      setBusy(false);
    }
  }, [refresh]);

  // Jev 프록시 경로 (iframe/src). status.base 는 agent 의 내부 주소라 쓰지 않는다.
  const embedUrl = useMemo(() => "/api/voice/jev/", []);

  if (status && status.running) {
    return (
      <div className="relative flex min-h-dvh flex-col">
        <div className="flex items-center justify-between gap-3 px-4 py-2">
          <p className="text-label text-muted-foreground">
            Jev 음성 대화 · 언어 <b className="font-medium text-foreground">{status.language}</b>
          </p>
          <div className="flex items-center gap-2">
            <a
              className="inline-flex items-center gap-1 rounded-md px-2 py-1 text-label text-muted-foreground hover:text-foreground"
              href={embedUrl}
              target="_blank"
              rel="noreferrer"
            >
              <ExternalLink className="size-3.5" /> 새 창
            </a>
            <button
              onClick={stop}
              disabled={busy}
              className="inline-flex items-center gap-1.5 rounded-md border px-2.5 py-1 text-label"
            >
              {busy ? <Loader2 className="size-3.5 animate-spin" /> : <Square className="size-3.5" />}
              중지
            </button>
          </div>
        </div>
        <iframe
          title="Jev"
          src={embedUrl}
          className="min-h-0 flex-1 w-full border-0 bg-transparent"
          allow="microphone; autoplay; clipboard-write"
        />
      </div>
    );
  }

  return (
    <div className="relative flex min-h-dvh flex-col items-center justify-center px-6 text-center">
      <div className="ol-hero-mark mb-6">
        <Mic className="size-10" />
      </div>
      <h1 className="text-display font-semibold tracking-tight">Jev 음성 대화</h1>
      <p className="mt-3 max-w-sm text-callout leading-relaxed text-muted-foreground">
        끼어들기·겹침이 가능한 양방향 음성 대화입니다.
        {status ? (
          <>
            {" "}
            현재 {status.installed ? "설치됨" : "미설치"} ·{" "}
            {status.running ? "실행 중" : "중지됨"}.
          </>
        ) : null}
      </p>

      {err && <p className="mt-4 text-label text-destructive">{err}</p>}
      {status && !status.installed && (
        <p className="mt-3 text-label text-muted-foreground">
          설치: <code>bash services/jev/install.sh</code>
        </p>
      )}

      <button
        onClick={start}
        disabled={busy || !status?.installed}
        className="mt-7 inline-flex items-center gap-2 rounded-full bg-foreground px-5 py-2.5 text-callout font-medium text-background disabled:opacity-40"
      >
        {busy ? <Loader2 className="size-4 animate-spin" /> : <Play className="size-4" />}
        {busy ? "시작 중…" : "음성 대화 시작"}
      </button>
      {status?.installed && !status.running && !busy && (
        <p className="mt-3 text-label text-muted-foreground">{NO_PROFILE_HINT}</p>
      )}
    </div>
  );
}
