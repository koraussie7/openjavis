#!/usr/bin/env python3
"""Microsoft Edge TTS 를 OpenLive 계약에 맞춘 HTTP 서버.

계약 (services/agent/src/voice/engine.ts 의 synthesizeHttp 와 동일):
    POST /synthesize { text, lang?, voice?, alias?, speed? } -> { wav_b64, sample_rate }
    GET  /health -> { ok, engine, voices }

왜 Edge TTS 인가: 이 Mac 에서 실측한 TTS 중 유일하게 실시간보다 빠르다(RTF 0.24~0.35).
Maya 음색은 나오지 않는다(고정 화자). Maya 가 필요하면 OpenVoice 변환 단계를 추가해야 하고,
그러면 RTF 1.2 로 올라간다.

주의: Edge TTS 는 Microsoft Edge 브라우저의 읽기 기능을 쓰는 비공식 엔드포인트다.
공식 지원 API 가 아니므로 상업적 사용은 약관상 회색지대이고, 언제든 막힐 수 있다.
"""
import asyncio, base64, io, json, os, wave
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

import edge_tts

PORT = int(os.environ.get("EDGE_TTS_PORT", "9092"))
# ko-KR 기본 화자. ko-KR-SunHiNeural(여성) / ko-KR-InJoonNeural(남성)
DEFAULT_VOICE = os.environ.get("EDGE_TTS_VOICE", "ko-KR-SunHiNeural")
DEFAULT_LANG = os.environ.get("EDGE_TTS_LANG", "ko")
KO_VOICES = {"ko-KR-SunHiNeural", "ko-KR-InJoonNeural", "ko-KR-HyunsuMultilingualNeural"}


def mp3_to_wav_bytes(mp3: bytes, sr: int = 24000) -> bytes:
    """Edge TTS 는 mp3 를 준다. 계약은 WAV(16bit PCM mono) 를 요구하므로 변환한다.

    이 venv 에는 av/numpy/librosa 가 없다(uv 로 만든 venv, pip 없음). 그래서
    시스템 ffmpeg 로 변환한다 — 의존성 추가 없이 같은 결과를 얻는다.
    """
    import subprocess, tempfile
    with tempfile.NamedTemporaryFile(suffix=".mp3", delete=False) as f:
        f.write(mp3)
        src = f.name
    dst = src + ".wav"
    try:
        r = subprocess.run(
            ["/usr/local/bin/ffmpeg", "-v", "error", "-y", "-i", src,
             "-ac", "1", "-ar", str(sr), "-acodec", "pcm_s16le", dst],
            capture_output=True, text=True, timeout=60,
        )
        if r.returncode != 0:
            raise RuntimeError(f"ffmpeg failed: {r.stderr.strip()[:200]}")
        with open(dst, "rb") as g:
            return g.read()
    finally:
        for p in (src, dst):
            try:
                os.unlink(p)
            except OSError:
                pass


async def synthesize(text: str, voice: str) -> bytes:
    buf = bytearray()
    async for ch in edge_tts.Communicate(text, voice).stream():
        if ch["type"] == "audio":
            buf.extend(ch["data"])
    return bytes(buf)


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def _json(self, code: int, obj: dict) -> None:
        body = json.dumps(obj, ensure_ascii=False).encode()
        self.send_response(code)
        self.send_header("Content-Type", "application/json; charset=utf-8")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        if self.path.rstrip("/") in ("/health", ""):
            return self._json(200, {"ok": True, "engine": "edge-tts",
                                    "voices": sorted(KO_VOICES),
                                    "default": DEFAULT_VOICE})
        self._json(404, {"error": "not found"})

    def do_POST(self):
        if self.path.rstrip("/") != "/synthesize":
            return self._json(404, {"error": "not found"})
        try:
            n = int(self.headers.get("Content-Length") or 0)
            req = json.loads(self.rfile.read(n) or b"{}")
            text = (req.get("text") or "").strip()
            if not text:
                return self._json(400, {"error": "text required"})
            voice = req.get("voice") or DEFAULT_VOICE
            if voice not in KO_VOICES:
                # 엔진 매니저가 보내는 alias("moss-nano" 등)나 로컬 경로는 무시하고 기본 화자로
                voice = DEFAULT_VOICE
            mp3 = asyncio.run(synthesize(text, voice))
            wav = mp3_to_wav_bytes(mp3)
            return self._json(200, {
                "wav_b64": base64.b64encode(wav).decode(),
                "sample_rate": 24000,
                "voice": voice,
                "engine": "edge-tts",
            })
        except Exception as e:  # noqa: BLE001
            return self._json(500, {"error": f"{type(e).__name__}: {e}"})

    def log_message(self, fmt, *args):
        print("[edge-tts]", fmt % args, flush=True)


if __name__ == "__main__":
    print(f"[edge-tts] listening on http://127.0.0.1:{PORT} voice={DEFAULT_VOICE}", flush=True)
    ThreadingHTTPServer(("127.0.0.1", PORT), Handler).serve_forever()
