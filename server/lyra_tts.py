#!/usr/bin/env python3
"""
Lyra TTS 서버: OpenVoice V2 + 외부 TTS를 합쳐서
"한국어 텍스트 → base TTS 음성 → Lyra 음색 변환" 전체 파이프라인 실행

사용법 (CLI):
  python3 server/lyra_tts.py "안녕하세요" --output out.wav

사용법 (HTTP 서버):
  python3 server/lyra_tts.py --server --port 9090
  POST /tts  {"text": "...", "lang": "ko"}  -> audio/wav
"""

import argparse
import asyncio
import io
import os
import sys
import tempfile
import warnings
from pathlib import Path

warnings.filterwarnings("ignore")

import numpy as np
import soundfile as sf
import torch

# OpenVoice V2
from openvoice.api import ToneColorConverter

# 설정
# server/lyra_tts.py -> /Users/brianyeon/CodeGPT/jev-interaction-clone/server/
# OpenVoice는 /Users/brianyeon/CodeGPT/openvoice/
OPENVOICE_ROOT = Path(__file__).parent.parent.parent / "openvoice"
V2_CONFIG = str(OPENVOICE_ROOT / "OpenVoice" / "checkpoints_v2" / "converter" / "config.json")
V2_CKPT = str(OPENVOICE_ROOT / "OpenVoice" / "checkpoints_v2" / "converter" / "checkpoint.pth")
LYRA_SE_PATH = str(OPENVOICE_ROOT / "lyra_se.pt")

# 데모 base 음성 (V2에서 source SE 추출용)
DEMO_BASE_WAV = str(OPENVOICE_ROOT / "OpenVoice" / "resources" / "demo_speaker0.mp3")
SRC_SE_CACHE = "/tmp/voice-sample-analysis/se_cache/demo_speaker0_se.pth"


# ========== 모델 로드 (1회) ==========
print(f"[lyra_tts] OpenVoice V2 로드 중...", file=sys.stderr)
_TCC = ToneColorConverter(V2_CONFIG, device="cpu")
_TCC.load_ckpt(V2_CKPT)

print(f"[lyra_tts] Lyra 임베딩 로드: {LYRA_SE_PATH}", file=sys.stderr)
_LYRA_SE = torch.load(LYRA_SE_PATH)

# Source SE 캐시 or 추출
if os.path.exists(SRC_SE_CACHE):
    print(f"[lyra_tts] SRC_SE 캐시 사용: {SRC_SE_CACHE}", file=sys.stderr)
    _SRC_SE = torch.load(SRC_SE_CACHE)
else:
    from openvoice import se_extractor
    print(f"[lyra_tts] SRC_SE 추출 중: {DEMO_BASE_WAV}", file=sys.stderr)
    os.makedirs(os.path.dirname(SRC_SE_CACHE), exist_ok=True)
    _SRC_SE, _ = se_extractor.get_se(
        DEMO_BASE_WAV, _TCC,
        target_dir=os.path.dirname(SRC_SE_CACHE), vad=True
    )

print(f"[lyra_tts] 준비 완료 (LYRA norm={_LYRA_SE.norm():.2f}, SRC norm={_SRC_SE.norm():.2f})", file=sys.stderr)


# ========== Base TTS (외부) ==========
async def base_tts(text: str, lang: str = "ko") -> tuple:
    """
    텍스트를 base TTS 음성으로 변환.
    Edge TTS (Microsoft, 무료) 우선 시도, 실패시 gTTS fallback.
    Returns: (numpy array, sample_rate)
    """
    # 1) Edge TTS (무료, 한국어 지원)
    try:
        import edge_tts
        voice_map = {
            "ko": "ko-KR-SunHiNeural",
            "ko-female": "ko-KR-SunHiNeural",
            "en": "en-US-AriaNeural",
            "en-female": "en-US-AriaNeural",
            "zh": "zh-CN-XiaoxiaoNeural",
            "ja": "ja-JP-NanamiNeural",
        }
        voice = voice_map.get(lang, voice_map["ko"])

        communicate = edge_tts.Communicate(text, voice)
        mp3_buf = io.BytesIO()
        async for chunk in communicate.stream():
            if chunk["type"] == "audio":
                mp3_buf.write(chunk["data"])
        mp3_buf.seek(0)

        if mp3_buf.getbuffer().nbytes > 0:
            tmp_mp3 = tempfile.NamedTemporaryFile(suffix=".mp3", delete=False).name
            with open(tmp_mp3, "wb") as f:
                f.write(mp3_buf.read())
            y, sr = sf.read(tmp_mp3, dtype="float32")
            os.unlink(tmp_mp3)
            return y, sr
    except ImportError:
        pass
    except Exception as e:
        print(f"[lyra_tts] edge-tts 실패: {e}", file=sys.stderr)

    # 2) Fallback: gtts
    try:
        from gtts import gTTS
        g = gTTS(text=text, lang=lang[:2] if lang else "ko")
        tmp_mp3 = tempfile.NamedTemporaryFile(suffix=".mp3", delete=False).name
        g.save(tmp_mp3)
        y, sr = sf.read(tmp_mp3, dtype="float32")
        os.unlink(tmp_mp3)
        return y, sr
    except ImportError:
        pass
    except Exception as e:
        print(f"[lyra_tts] gTTS 실패: {e}", file=sys.stderr)

    raise RuntimeError(f"Base TTS 실패: lang={lang}, text='{text[:30]}...'")


# ========== 변환 ==========
def convert_to_lyra(input_wav_path: str, output_wav_path: str, message: str = "@MyShell") -> float:
    """base 음성 -> Lyra 음색으로 변환"""
    import time
    t0 = time.time()
    _TCC.convert(
        audio_src_path=input_wav_path,
        src_se=_SRC_SE,
        tgt_se=_LYRA_SE,
        output_path=output_wav_path,
        message=message,
    )
    return time.time() - t0


async def synthesize(text: str, lang: str = "ko", output_path: str = None) -> bytes:
    """End-to-end: 텍스트 -> Lyra 음성 (WAV bytes)"""
    # 1) base TTS
    y, sr = await base_tts(text, lang)
    tmp_base = tempfile.NamedTemporaryFile(suffix=".wav", delete=False).name
    sf.write(tmp_base, y, sr, subtype="PCM_16")

    # 2) Lyra 변환
    if output_path is None:
        output_path = tempfile.NamedTemporaryFile(suffix=".wav", delete=False).name
    elapsed = convert_to_lyra(tmp_base, output_path)

    # 3) 결과 반환
    with open(output_path, "rb") as f:
        wav_bytes = f.read()

    os.unlink(tmp_base)
    if output_path.startswith("/tmp"):
        os.unlink(output_path)

    print(f"[lyra_tts] '{text[:30]}...' -> {len(wav_bytes)/1024:.1f}KB ({elapsed:.1f}초)", file=sys.stderr)
    return wav_bytes


# ========== CLI ==========
async def main_cli():
    parser = argparse.ArgumentParser()
    parser.add_argument("text", nargs="?", default=None)
    parser.add_argument("--lang", default="ko")
    parser.add_argument("--output", "-o", default="out_lyra.wav")
    parser.add_argument("--server", action="store_true")
    parser.add_argument("--port", type=int, default=9090)
    args = parser.parse_args()

    if args.server:
        from aiohttp import web
        async def handle_tts(request):
            data = await request.json()
            text = data.get("text", "")
            lang = data.get("lang", "ko")
            try:
                wav = await synthesize(text, lang)
                return web.Response(body=wav, content_type="audio/wav")
            except Exception as e:
                return web.json_response({"error": str(e)}, status=500)

        async def handle_synthesize(request):
            """Node 어댑터가 호출하는 표준 endpoint.
            요청:  { text, lang?, voice? }
            응답:  { wav_b64, content_type, duration_s, bytes }
            """
            data = await request.json()
            text = data.get("text", "")
            lang = data.get("lang", "ko")
            if not text:
                return web.json_response({"error": "text required"}, status=400)
            try:
                wav = await synthesize(text, lang)
                import base64 as _b64
                # duration 계산 (numpy 기반)
                import io as _io
                import soundfile as _sf
                with _sf.SoundFile(_io.BytesIO(wav)) as f:
                    duration_s = float(len(f)) / float(f.samplerate)
                return web.json_response({
                    "wav_b64": _b64.b64encode(wav).decode("ascii"),
                    "content_type": "audio/wav",
                    "duration_s": round(duration_s, 2),
                    "bytes": len(wav),
                })
            except Exception as e:
                return web.json_response({"error": str(e)}, status=500)

        async def handle_health(request):
            return web.json_response({
                "status": "ok",
                "lyra_se_norm": float(_LYRA_SE.norm()),
                "src_se_norm": float(_SRC_SE.norm()),
            })

        app = web.Application()
        app.router.add_post("/tts", handle_tts)
        app.router.add_post("/synthesize", handle_synthesize)
        app.router.add_get("/health", handle_health)

        print(f"[lyra_tts] HTTP 서버 시작: http://0.0.0.0:{args.port}", file=sys.stderr)
        runner = web.AppRunner(app)
        await runner.setup()
        site = web.TCPSite(runner, "0.0.0.0", args.port)
        await site.start()
        while True:
            await asyncio.sleep(3600)
    else:
        if not args.text:
            parser.print_help()
            return
        wav = await synthesize(args.text, args.lang, args.output)
        with open(args.output, "wb") as f:
            f.write(wav)
        print(f"✓ 저장: {args.output} ({len(wav)/1024:.1f}KB)")


if __name__ == "__main__":
    asyncio.run(main_cli())
