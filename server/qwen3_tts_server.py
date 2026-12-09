#!/usr/bin/env python3
"""
Qwen3-TTS (Qwen/Qwen3-TTS-12Hz-1.7B-CustomVoice) TTS 서버.

openlive(real app mode)의 TTS 파이프라인과 **동일한 HTTP 계약**을 그대로 구현한다:
  POST /synthesize  { text, lang?, voice?/speaker? }
      -> { wav_b64, content_type, duration_s, bytes }
  POST /tts         { text, lang? }
      -> audio/wav (raw)
  GET  /health      -> { status: "ok", ... }

그래서 앱 코드는 바꿀 필요 없이 .env 의 OPENVOICE_TTS_URL 을 이 서버로 가리키기만 하면 된다.
  OPENVOICE_TTS_URL=http://localhost:9090
  OPENVOICE_TTS_VOICE=Chelsie        # CustomVoice speaker id (아래 get_supported_speakers)
  OPENVOICE_TTS_LANG=ko

주의: Qwen3-TTS 는 PyTorch 모델이라 이 Intel Mac 에서는 CPU 로 돈다(빠르지 않음).
      GPU(CUDA/Metal)가 없으면 실시간 대화용으론 느릴 수 있다.

사용:
  python server/qwen3_tts_server.py --server --port 9090
  python server/qwen3_tts_server.py "안녕하세요" -o out.wav      # CLI 1회
  python server/qwen3_tts_server.py --list-speakers              # 지원 화자 출력

필요 패키지:
  pip install qwen-tts soundfile aiohttp numpy
"""

import argparse
import asyncio
import base64
import io
import os
import sys

DEFAULT_LANG = os.environ.get("OPENVOICE_TTS_LANG", "ko")

import numpy as np
import soundfile as sf

_model = None

# .env 를 읽는다. 이 파일이 없으면 QWEN3_TTS_MODE=clone 같은 설정이
# 조용히 무시되어 항상 custom(내장 화자) 모드로 떠 버린다.
try:
    from pathlib import Path as _P
    _env = _P(__file__).resolve().parent.parent / ".env"
    if _env.exists():
        for _line in _env.read_text(encoding="utf-8").splitlines():
            _line = _line.strip()
            if not _line or _line.startswith("#") or "=" not in _line:
                continue
            _k, _, _v = _line.partition("=")
            _k = _k.strip()
            _v = _v.strip().strip('"').strip("'")
            if _k.startswith("export "):
                _k = _k[7:].strip()
            os.environ.setdefault(_k, _v)
except Exception as _e:
    print(f"[qwen3-tts] .env 로드 실패(무시): {_e}", file=sys.stderr)

# 두 모드 지원:
#   custom : Qwen3-TTS-CustomVoice (고정 화자 aiden/vivian/sohee…)
#   clone  : Qwen3-TTS-Base + 내 음성 샘플로 음성 복제(voice clone)
# MODE 미지정 시: QWEN3_TTS_REF_AUDIO 가 있으면 clone, 없으면 custom.
MODE = (os.environ.get("QWEN3_TTS_MODE") or "").lower()
REF_AUDIO = os.environ.get("QWEN3_TTS_REF_AUDIO") or None
REF_TEXT = os.environ.get("QWEN3_TTS_REF_TEXT") or None
# x_vector_only: True 면 ref_text 없이 화자 임베딩만으로 복제(대본 불필요)
X_VECTOR_ONLY = (os.environ.get("QWEN3_TTS_X_VECTOR_ONLY", "1").lower() not in ("0", "false", "no"))
if not MODE:
    MODE = "clone" if REF_AUDIO else "custom"

_DEFAULT_MODEL = (
    "Qwen/Qwen3-TTS-12Hz-1.7B-Base" if MODE == "clone"
    else "Qwen/Qwen3-TTS-12Hz-1.7B-CustomVoice"
)
MODEL_ID = os.environ.get("QWEN3_TTS_MODEL", _DEFAULT_MODEL)

# 언어 코드 정규화: 애플리케이션이 'ko', 'en' 등 약어를 보내면
# 모델이 기대하는 full name('korean', 'english') 등으로 변환한다.
_LANG_ALIASES = {
    'ko': 'korean',
    'en': 'english',
    'zh': 'chinese',
    'chinese': 'chinese',
    'ja': 'japanese',
    'japanese': 'japanese',
    'de': 'german',
    'german': 'german',
    'fr': 'french',
    'french': 'french',
    'it': 'italian',
    'italian': 'italian',
    'pt': 'portuguese',
    'portuguese': 'portuguese',
    'ru': 'russian',
    'russian': 'russian',
    'auto': 'auto',
}


def _normalize_lang(lang: str) -> str:
    """언어 코드를 모델이 기대하는 형태로 정규화."""
    return _LANG_ALIASES.get(lang.lower(), lang)


def get_model():
    global _model
    if _model is None:
        from qwen_tts import Qwen3TTSModel
        print(f"[qwen3-tts] loading {MODEL_ID} ...", file=sys.stderr)
        kwargs = {}
        _dev = os.environ.get("QWEN3_TTS_DEVICE")
        if _dev:
            kwargs["device_map"] = _dev
        # dtype: 기본은 float32 라 Intel CPU 에서 느리다. float16 은 CPU 에서
        # 느릴 수 있어 bfloat16 을 기본으로 두되, 환경변수로 바꿀 수 있게 한다.
        import torch
        _dt = (os.environ.get("QWEN3_TTS_DTYPE") or "float32").lower()
        _dtype = {"float16": torch.float16, "half": torch.float16,
                  "bfloat16": torch.bfloat16, "bf16": torch.bfloat16,
                  "float32": torch.float32}.get(_dt, torch.float32)
        kwargs["dtype"] = _dtype
        # 스레드: interop 은 보통 1~2 면 충분하다. 16 으로 두면 경쟁만 늘어난다.
        _th = int(os.environ.get("QWEN3_TTS_THREADS") or os.cpu_count() or 4)
        torch.set_num_threads(_th)
        torch.set_num_interop_threads(int(os.environ.get("QWEN3_TTS_INTEROP") or 1))
        print(f"[qwen3-tts] dtype={_dt} threads={_th} interop={torch.get_num_interop_threads()}", file=sys.stderr)
        _model = Qwen3TTSModel.from_pretrained(MODEL_ID, **kwargs)
        if MODE == "clone":
            print(f"[qwen3-tts] ready (CLONE). ref_audio={REF_AUDIO} x_vector_only={X_VECTOR_ONLY}", file=sys.stderr)
        else:
            print(f"[qwen3-tts] ready (CUSTOM). speakers={_speakers()}", file=sys.stderr)
    return _model


def _speakers():
    try:
        return get_model().get_supported_speakers()
    except Exception:
        return []


def _pick_speaker(voice):
    """요청 voice 가 지원 화자면 사용, 아니면 기본값/첫 화자."""
    spk = _speakers()
    if voice and voice in spk:
        return voice
    if voice:
        # 대소문자 무시 매칭
        for s in spk:
            if s.lower() == str(voice).lower():
                return s
    if DEFAULT_SPEAKER and DEFAULT_SPEAKER in spk:
        return DEFAULT_SPEAKER
    return spk[0] if spk else DEFAULT_SPEAKER


def _to_wav_bytes(wavs, sr: int) -> bytes:
    """모델 출력(List[np.ndarray], sr) -> WAV bytes."""
    arr = wavs[0] if isinstance(wavs, (list, tuple)) else wavs
    arr = np.asarray(arr)
    buf = io.BytesIO()
    if arr.dtype.kind == "f":
        peak = float(np.max(np.abs(arr))) or 1.0
        if peak > 1.0:
            arr = arr / peak
        arr = (arr * 32767.0).astype(np.int16)
    sf.write(buf, arr, sr, format="WAV", subtype="PCM_16")
    return buf.getvalue()


def synth_wav_bytes(text: str, lang: str = None, voice: str = None) -> bytes:
    """텍스트 -> WAV(bytes).
    MODE=clone 이면 내 음성(REF_AUDIO)으로 음성 복제, 아니면 고정 화자 합성."""
    model = get_model()
    language = _normalize_lang(lang) if lang else DEFAULT_LANG

    if MODE == "clone":
        ref_audio = voice if (voice and os.path.exists(str(voice))) else REF_AUDIO
        if not ref_audio:
            raise RuntimeError("clone 모드인데 QWEN3_TTS_REF_AUDIO(내 음성 wav) 가 없습니다")
        kwargs = dict(text=text, language=language, ref_audio=ref_audio)
        if not X_VECTOR_ONLY:
            kwargs["ref_text"] = REF_TEXT
            kwargs["x_vector_only_mode"] = False
        else:
            kwargs["x_vector_only_mode"] = True
        # 생성 길이를 문장 길이에 맞춰 제한(2048 은 과도), greedy 로 속도/안정성 확보
        kwargs.setdefault("max_new_tokens", int(os.environ.get("QWEN3_TTS_MAX_TOKENS") or 512))
        kwargs.setdefault("do_sample", False)
        wavs, sr = model.generate_voice_clone(**kwargs)
        return _to_wav_bytes(wavs, sr)

    speaker = _pick_speaker(voice)
    wavs, sr = model.generate_custom_voice(
        text=text,
        speaker=speaker,
        language=language,
        max_new_tokens=int(os.environ.get("QWEN3_TTS_MAX_TOKENS") or 512),
        do_sample=False,
    )
    # wavs: List[np.ndarray] (float or int16). 첫 결과를 사용.
    arr = wavs[0] if isinstance(wavs, (list, tuple)) else wavs
    arr = np.asarray(arr)
    buf = io.BytesIO()
    # float32/-1..1 또는 int16 모두 soundfile 이 처리. 안전하게 int16 변환.
    if arr.dtype.kind == "f":
        peak = float(np.max(np.abs(arr))) or 1.0
        if peak > 1.0:
            arr = arr / peak
        arr = (arr * 32767.0).astype(np.int16)
    sf.write(buf, arr, sr, format="WAV", subtype="PCM_16")
    return buf.getvalue()


def _wav_duration_s(wav_bytes: bytes) -> float:
    with sf.SoundFile(io.BytesIO(wav_bytes)) as f:
        return float(len(f)) / float(f.samplerate)


async def run_cli(text, lang, voice, out):
    wav = await asyncio.to_thread(synth_wav_bytes, text, lang, voice)
    with open(out, "wb") as f:
        f.write(wav)
    print(f"[qwen3-tts] {len(wav)/1024:.1f}KB -> {out} ({_wav_duration_s(wav):.2f}s)", file=sys.stderr)


async def run_server(port):
    from aiohttp import web

    async def handle_tts(request):
        data = await request.json()
        text = data.get("text", "")
        lang = data.get("lang")
        voice = data.get("voice") or data.get("speaker")
        try:
            wav = await asyncio.to_thread(synth_wav_bytes, text, lang, voice)
            return web.Response(body=wav, content_type="audio/wav")
        except Exception as e:
            return web.json_response({"error": str(e)}, status=500)

    async def handle_synthesize(request):
        """openlive 어댑터가 호출하는 표준 endpoint (OpenVoice 와 동일 계약)."""
        data = await request.json()
        text = data.get("text", "")
        lang = data.get("lang")
        voice = data.get("voice") or data.get("speaker") or data.get("voice_ref")
        if not text:
            return web.json_response({"error": "text required"}, status=400)
        try:
            wav = await asyncio.to_thread(synth_wav_bytes, text, lang, voice)
            return web.json_response({
                "wav_b64": base64.b64encode(wav).decode("ascii"),
                "content_type": "audio/wav",
                "duration_s": round(_wav_duration_s(wav), 2),
                "bytes": len(wav),
            })
        except Exception as e:
            return web.json_response({"error": str(e)}, status=500)

    async def handle_health(request):
        return web.json_response({"status": "ok", "model": MODEL_ID, "speakers": _speakers()})

    app = web.Application()
    app.router.add_post("/tts", handle_tts)
    app.router.add_post("/synthesize", handle_synthesize)
    app.router.add_get("/health", handle_health)

    print(f"[qwen3-tts] HTTP 서버 시작: http://0.0.0.0:{port}", file=sys.stderr)
    runner = web.AppRunner(app)
    await runner.setup()
    site = web.TCPSite(runner, "0.0.0.0", port)
    await site.start()
    await asyncio.Event().wait()


def main():
    p = argparse.ArgumentParser()
    p.add_argument("text", nargs="?", help="CLI 모드 텍스트")
    p.add_argument("--lang", default=DEFAULT_LANG)
    p.add_argument("--voice", default=None, help="CustomVoice speaker id")
    p.add_argument("--output", "-o", default="out_qwen3_tts.wav")
    p.add_argument("--server", action="store_true")
    p.add_argument("--port", type=int, default=9090)
    p.add_argument("--list-speakers", action="store_true")
    args = p.parse_args()

    if args.list_speakers:
        get_model()
        print("\n".join(_speakers()))
        return
    if args.server:
        asyncio.run(run_server(args.port))
    elif args.text:
        asyncio.run(run_cli(args.text, args.lang, args.voice, args.output))
    else:
        p.print_help()


if __name__ == "__main__":
    main()
