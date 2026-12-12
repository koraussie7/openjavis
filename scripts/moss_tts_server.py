#!/usr/bin/env python3
"""MOSS-TTS-Nano HTTP 서버 (openlive synth 계약).

  POST /synthesize { text, lang?, voice_ref? } -> { wav_b64, content_type, duration_s, bytes }
  POST /tts        { text }                     -> audio/wav
  GET  /health                                  -> { status, engine, model }

engine.ts 의 `moss-nano` 엔진이 이 엔드포인트를 호출한다 (MOSS_TTS_URL, 기본 9092).
MOSS-TTS-Nano 의 OnnxTtsRuntime 을 프로세스 내에서 1회 로드하고, 요청마다
runtime.synthesize() 로 합성한다(infer_onnx.py 와 동일 경로). PyTorch 불필요(CPU/ONNX).

사전 준비:
  pip install onnxruntime sentencepiece soundfile aiohttp 'numpy<2'
  모델:  hf download OpenMOSS-Team/MOSS-TTS-Nano-100M-ONNX --local-dir /tmp/moss_model
  토크나이저: OpenMOSS-Team/MOSS-Audio-Tokenizer-Nano-ONNX (미설정 시 모델 카드 기본 경로)

Usage:
  python scripts/moss_tts_server.py --port 9092 --model-dir /tmp/moss_model \\
    --repo /tmp/MOSS-TTS-Nano --ref-audio /tmp/maya_ref24k.wav --threads 12
"""
import argparse, asyncio, base64, io, os, sys
import numpy as np
import soundfile as sf

REF_DEFAULT = os.environ.get("MOSS_TTS_REF_AUDIO")
THREADS = int(os.environ.get("MOSS_TTS_THREADS", "6"))   # Intel Mac 실측 최적(4~6). 스레드 많으면 경합으로 느려짐
_runtime = None


def get_runtime(args):
    global _runtime
    if _runtime is None:
        sys.path.insert(0, args.repo)
        from onnx_tts_runtime import OnnxTtsRuntime  # type: ignore
        _runtime = OnnxTtsRuntime(
            model_dir=args.model_dir,
            thread_count=THREADS,
            max_new_frames=int(os.environ.get("MOSS_TTS_MAX_FRAMES", "375")),
            do_sample=False,
            sample_mode="fixed",
            execution_provider="cpu",
        )
        print(f"[moss] runtime ready threads={THREADS}", file=sys.stderr)
    return _runtime


def synth_wav(text: str, ref_audio: str | None, args) -> bytes:
    rt = get_runtime(args)
    ref = ref_audio or REF_DEFAULT
    if not ref:
        raise RuntimeError("MOSS-Nano 클로닝엔 참조 음성 필요: voice_ref 또는 MOSS_TTS_REF_AUDIO")
    out_path = os.path.join(args.tmp_dir, "moss_out.wav")
    res = rt.synthesize(
        text=text,
        voice=None,
        prompt_audio_path=ref,
        output_audio_path=out_path,
        sample_mode="fixed",
        do_sample=False,
        streaming=False,
        max_new_frames=int(os.environ.get("MOSS_TTS_MAX_FRAMES", "375")),
        voice_clone_max_text_tokens=75,
        enable_wetext=False,                       # 한국어엔 중국어용 wetext 불필요
        enable_normalize_tts_text=False,
        seed=int(os.environ.get("MOSS_TTS_SEED", "42")),
    )
    # 결과 파일 → WAV bytes
    with open(res["audio_path"], "rb") as f:
        return f.read()


async def run_server(args):
    from aiohttp import web

    async def handle_synth(request):
        d = await request.json()
        text = d.get("text", "")
        if not text:
            return web.json_response({"error": "text required"}, status=400)
        try:
            wav = await asyncio.to_thread(synth_wav, text, d.get("voice_ref") or d.get("voice"), args)
            with sf.SoundFile(io.BytesIO(wav)) as f:
                dur = float(len(f)) / f.samplerate
            return web.json_response({
                "wav_b64": base64.b64encode(wav).decode("ascii"),
                "content_type": "audio/wav",
                "duration_s": round(dur, 2),
                "bytes": len(wav),
            })
        except Exception as e:
            return web.json_response({"error": str(e)}, status=500)

    async def handle_tts(request):
        d = await request.json()
        wav = await asyncio.to_thread(synth_wav, d.get("text", ""), d.get("voice_ref") or d.get("voice"), args)
        return web.Response(body=wav, content_type="audio/wav")

    async def handle_health(_):
        return web.json_response({"status": "ok", "engine": "moss-nano", "threads": THREADS})

    app = web.Application()
    app.router.add_post("/synthesize", handle_synth)
    app.router.add_post("/tts", handle_tts)
    app.router.add_get("/health", handle_health)
    print(f"[moss] listening http://0.0.0.0:{args.port}", file=sys.stderr)
    runner = web.AppRunner(app)
    await runner.setup()
    await web.TCPSite(runner, "0.0.0.0", args.port).start()
    await asyncio.Event().wait()


def main():
    global THREADS
    p = argparse.ArgumentParser()
    p.add_argument("--port", type=int, default=9092)
    p.add_argument("--model-dir", default="/tmp/moss_model")
    p.add_argument("--repo", default="/tmp/MOSS-TTS-Nano")
    p.add_argument("--tmp-dir", default="/tmp")
    p.add_argument("--ref-audio", default=None)
    p.add_argument("--threads", type=int, default=THREADS)
    args = p.parse_args()
    THREADS = args.threads
    os.makedirs(args.tmp_dir, exist_ok=True)
    asyncio.run(run_server(args))


if __name__ == "__main__":
    main()
