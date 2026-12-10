// 원격 지원(Slipstream) 프록시 — Rust `ol-server` 의 /api/remote/* 로 넘긴다.
// OpenJavis: 현재 클론의 원격 제어 엔진은 Rust(or-borne) 서버가 담당한다.
import { NextResponse } from "next/server";
import { refusal } from "@/proxy";

export const runtime = "nodejs";
export const dynamic = "force-dynamic";

const REMOTE_BASE = process.env.OPENLIVE_REMOTE_BASE || "http://127.0.0.1:8899";

export async function forward(req: Request, path: string, method: string) {
  const bad = refusal({ method, headers: req.headers });
  if (bad) return NextResponse.json({ error: bad.error }, { status: bad.status });
  // join 은 {id, password, seconds} 를 본문으로 보낸다 — 지난 버전은 이 body 를 버려서
  // 엔진이 항상 400 을 냈다. 본문이 있는 POST 는 그대로 전달한다.
  let body: string | undefined;
  if (method !== "GET") {
    const text = await req.text().catch(() => "");
    if (text) body = text;
  }
  try {
    const res = await fetch(`${REMOTE_BASE}/api/remote/${path}`, {
      method,
      signal: AbortSignal.timeout(25_000),
      headers: body ? { "content-type": "application/json" } : undefined,
      body,
    });
    const data = await res.json().catch(() => ({ error: "invalid response" }));
    return NextResponse.json(data, { status: res.status });
  } catch (e) {
    return NextResponse.json(
      { error: "원격 지원 엔진에 연결할 수 없습니다", detail: String(e) },
      { status: 503 },
    );
  }
}
