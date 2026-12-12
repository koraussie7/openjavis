#!/usr/bin/env python3
"""TTS engine for the voice loop: OpenVoice V2 tone-colour cloning.

    # 1) one-time: extract the Maya speaker embedding from the reference clip
    python3 server/voice/tts_engine.py --extract-se \
        --reference references/reference_maya.wav \
        --out outputs_tts/my_target_se.pth

    # 2) synthesize (WAV on stdout, or --out)
    echo '{"text":"안녕하세요","lang":"ko"}' | python3 server/voice/tts_engine.py --out /tmp/a.wav

    # or as a long-lived HTTP server (what adapters.js already calls)
    python3 server/voice/tts_engine.py --serve --port 9090

Base Korean TTS (TTS_KO_ENGINE=auto|melo|piper, default auto):
  - melo  : MeloTTS-KR ONNX (gnyong/melotts-kr-onnx) — local CPU, no torch, 44.1kHz.
            Uses vendor/melotts-kr-onnx/melotts_kr_fp16_no_bert.onnx.
  - piper : Piper ko_KR-kss-medium (auto-downloaded) — 22.05kHz.
  - auto  : melo when the ONNX model is present, else piper.

OpenVoice V2's own base speaker (MeloTTS EN/ZH) cannot speak Korean, so a Korean
request is synthesized by the selected base engine and then passed through
OpenVoice's ToneColorConverter — language-agnostic timbre transfer toward Maya.
If conversion is unavailable, the base audio is returned unchanged and the result
is marked degraded (maya_timbre=false) rather than failing the turn.

Install:
    pip install -r server/voice/requirements-tts.txt
    # OpenVoice V2 checkpoints: python3 -c "from huggingface_hub import snapshot_download; \
    #   snapshot_download('myshell-ai/OpenVoiceV2', local_dir='checkpoints_v2')"
"""
import argparse
import base64
import io
import json
import os
import sys
import wave
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]          # repo root (server/voice/ -> repo)
CKPT = Path(os.environ.get("OPENVOICE_CKPT", ROOT / "checkpoints_v2"))
SE_DEFAULT = Path(os.environ.get("TARGET_SE", ROOT / "outputs_tts" / "my_target_se.pth"))
REF_DEFAULT = Path(os.environ.get("VOICE_REFERENCE", ROOT / "references" / "reference_maya.wav"))

# Piper Korean voice (rhasspy/piper-voices). Two files: the model and its config.
PIPER_KO_MODEL = os.environ.get(
    "PIPER_KO_MODEL",
    "https://huggingface.co/rhasspy/piper-voices/resolve/main/ko/ko_KR/kss/medium/ko_KR-kss-medium.onnx",
)
PIPER_KO_CONFIG = PIPER_KO_MODEL + ".json"
PIPER_DIR = Path(os.environ.get("PIPER_DIR", ROOT / "outputs_tts" / "piper"))

# Korean base engine: "melo" (MeloTTS-KR ONNX, local/CPU, default when available),
# "piper" (Piper ko_KR-kss-medium), or "auto" (melo -> piper).
TTS_KO_ENGINE = os.environ.get("TTS_KO_ENGINE", "auto").strip().lower()


def log(msg: str) -> None:
    print(f"[tts_engine] {msg}", file=sys.stderr, flush=True)


# 이번 실행에서 Maya 음색이 빠진 이유. 빈 리스트면 변환이 실제로 적용된 것이다.
DEGRADED: list[str] = []


def fail(msg: str, code: int = 2) -> "None":
    print(json.dumps({"error": msg}), file=sys.stderr, flush=True)
    sys.exit(code)


# ---------------------------------------------------------------- OpenVoice ---

def _openvoice_paths():
    """Put the vendored OpenVoice and local shims on sys.path."""
    shims = ROOT / "server" / "voice" / "shims"
    if shims.is_dir() and str(shims) not in sys.path:
        sys.path.insert(0, str(shims))
    vendor = ROOT / "vendor" / "OpenVoice"
    if vendor.is_dir() and str(vendor) not in sys.path:
        sys.path.insert(0, str(vendor))


def load_converter():
    """OpenVoice V2 ToneColorConverter + its config, or None if unavailable.

    Returns None (not an exception) so the caller can fall back to Piper; a
    missing checkpoint is a normal state on a fresh clone, not a crash.
    """
    _openvoice_paths()
    try:
        import torch
        from openvoice.api import ToneColorConverter
    except Exception as e:  # noqa: BLE001 - any import problem means "not available"
        log(f"openvoice unavailable: {e}")
        return None, None
    # se_extractor pulls in faster-whisper; only import it when it is needed.
    try:
        from openvoice import se_extractor
    except Exception as e:  # noqa: BLE001
        log(f"se_extractor unavailable ({e}); continuing without it")
        se_extractor = None
    cfg = CKPT / "converter" / "config.json"
    if not cfg.is_file():
        log(f"openvoice checkpoints missing at {CKPT} (run the snapshot_download in the docstring)")
        return None, None
    try:
        device = "cuda" if torch.cuda.is_available() else "cpu"
        conv = ToneColorConverter(str(cfg), device=device)
        conv.load_ckpt(str(CKPT / "converter" / "checkpoint.pth"))
        return conv, se_extractor
    except Exception as e:  # noqa: BLE001
        log(f"openvoice load failed: {e}")
        return None, None


def _load_audio(path: str, sr: int):
    """Mono float audio at `sr`; soundfile+soxr, no whisper dependency."""
    import numpy as np
    import soundfile as sf
    a, orig = sf.read(path, dtype="float32", always_2d=True)
    a = a.mean(axis=1)
    if sr and sr != orig:
        import soxr
        a = soxr.resample(a, orig, sr, quality="HQ")
    return np.asarray(a, dtype=np.float32), int(sr or orig)


def extract_se(reference: Path, out: Path) -> dict:
    """Write the reference speaker embedding (target_se) to `out`.

    OpenVoice's own `extract_se` first splits the clip with faster-whisper, then
    embeds each sentence. That is useful for long recordings and useless for one
    short reference line — and faster-whisper needs llvmlite, which will not
    build on this Intel mac. For a clip this short we embed the whole file
    directly with the same encoder the library uses internally.
    """
    _openvoice_paths()
    if not reference.is_file():
        fail(f"reference audio not found: {reference}")
    try:
        import numpy as np
        import wave
        conv, _ = load_converter()
        if conv is None:
            fail("OpenVoice converter could not be loaded")

        # extract_se(ref_wav_list, se_save_path) is the library's own entry point.
        # Its wrapper first splits the clip with faster-whisper / silero VAD so that
        # each sentence is embedded separately, then averages. A single-line
        # reference does not need that (and faster-whisper cannot build here), so
        # the whole clip is handed over as one segment: 16 kHz mono PCM16 WAV.
        audio, _sr = _load_audio(str(reference), 16000)
        seg_dir = out.parent / "_se_segments"
        seg_dir.mkdir(parents=True, exist_ok=True)
        seg = seg_dir / "reference.wav"
        with wave.open(str(seg), "wb") as w:
            w.setnchannels(1)
            w.setsampwidth(2)
            w.setframerate(16000)
            w.writeframes((np.clip(audio, -1.0, 1.0) * 32767).astype("<i2").tobytes())

        out.parent.mkdir(parents=True, exist_ok=True)
        conv.extract_se([str(seg)], se_save_path=str(out))
        # OpenVoice appends ".pth" itself if it is missing; keep the exact name asked for.
        if not out.is_file():
            alt = Path(str(out) + ".pth")
            if alt.is_file():
                alt.replace(out)
    except SystemExit:
        raise
    except Exception as e:  # noqa: BLE001
        fail(f"extract_se failed: {e}")
    if not out.is_file():
        fail(f"extract_se produced no file at {out}")
    return {"ok": True, "target_se": str(out), "bytes": out.stat().st_size}


# -------------------------------------------------------------------- Piper ---

def _piper_model() -> "Path | None":
    """The Korean Piper voice, downloaded once into outputs_tts/piper/."""
    model = PIPER_DIR / Path(PIPER_KO_MODEL).name
    cfg = Path(str(model) + ".json")
    if model.is_file() and cfg.is_file():
        return model
    try:
        import urllib.request
        PIPER_DIR.mkdir(parents=True, exist_ok=True)
        for url, dest in ((PIPER_KO_MODEL, model), (PIPER_KO_CONFIG, cfg)):
            log(f"downloading {url}")
            urllib.request.urlretrieve(url, dest)  # noqa: S310 - fixed, pinned URL
    except Exception as e:  # noqa: BLE001
        log(f"piper download failed: {e}")
        return None
    return model if model.is_file() else None


def piper_wav(text: str, lang: str) -> "bytes | None":
    """16-bit mono WAV from Piper, or None when Piper/its Korean voice is absent."""
    model = _piper_model()
    if model is None:
        return None
    try:
        import numpy as np
        # piper-tts >= 1.3 returns AudioChunks instead of writing into a wave
        # handle; each chunk knows its own sample rate and width.
        from piper import PiperVoice
    except Exception as e:  # noqa: BLE001
        log(f"piper unavailable: {e} (pip install piper-tts)")
        return None
    try:
        voice = PiperVoice.load(str(model), config_path=str(model) + ".json")
        chunks = list(voice.synthesize(text))
        if not chunks:
            log("piper returned no audio")
            return None
        sr = chunks[0].sample_rate
        width = chunks[0].sample_width
        pcm = b"".join(ch.audio_int16_bytes for ch in chunks)
        buf = io.BytesIO()
        with wave.open(buf, "wb") as w:
            w.setnchannels(1)
            w.setsampwidth(width)
            w.setframerate(sr)
            w.writeframes(pcm)
        return buf.getvalue()
    except Exception as e:  # noqa: BLE001
        log(f"piper synth failed: {e}")
        return None


_MELO_SESSION = None


def _melo_available() -> bool:
    model = ROOT / "vendor" / "melotts-kr-onnx" / "melotts_kr_fp16_no_bert.onnx"
    return model.is_file()


def melo_wav(text: str, lang: str) -> "bytes | None":
    """16-bit mono WAV from MeloTTS-KR ONNX (local CPU), or None on failure."""
    if (lang or "ko").lower() not in ("ko", "kr", "korean"):
        return None
    if not _melo_available():
        return None
    try:
        global _MELO_SESSION
        # melotts_kr.py lives next to this file
        here = str(Path(__file__).resolve().parent)
        if here not in sys.path:
            sys.path.insert(0, here)
        import melotts_kr as melo
        if _MELO_SESSION is None:
            _MELO_SESSION = melo.get_session()
        tmp = PIPER_DIR / "_melo.wav"
        PIPER_DIR.mkdir(parents=True, exist_ok=True)
        use_bert = os.environ.get("MELO_BERT", "").strip().lower() in ("1", "true", "yes")
        melo.synth(text, str(tmp), session=_MELO_SESSION, use_bert=use_bert)
        return tmp.read_bytes()
    except Exception as e:  # noqa: BLE001
        log(f"melotts-kr synth failed: {e}")
        return None


def base_wav(text: str, lang: str) -> "tuple[bytes | None, str]":
    """Base Korean TTS WAV + engine name. Respects TTS_KO_ENGINE."""
    lang_n = (lang or "ko").lower()
    is_ko = lang_n in ("ko", "kr", "korean")
    engine = TTS_KO_ENGINE
    if not is_ko:
        wav = piper_wav(text, lang)
        return wav, "piper" if wav else "none"
    if engine == "piper":
        wav = piper_wav(text, lang)
        return wav, "piper" if wav else "none"
    if engine == "melo":
        wav = melo_wav(text, lang)
        return wav, "melo" if wav else "none"
    # auto: prefer MeloTTS-KR (local, no download) then Piper
    wav = melo_wav(text, lang)
    if wav is not None:
        return wav, "melo"
    wav = piper_wav(text, lang)
    return wav, "piper" if wav else "none"


# --------------------------------------------------------------- synthesis ---

def _extract_se_from_wav(conv, wav_bytes: bytes):
    """Speaker embedding of a WAV byte string, via the converter's own encoder."""
    try:
        import numpy as np
        import torch
        from openvoice.mel_processing import spectrogram_torch
        a, sr = _wav_bytes_to_float(wav_bytes)
        if sr != conv.hps.data.sampling_rate:
            import soxr
            a = soxr.resample(a, sr, conv.hps.data.sampling_rate, quality="HQ")
        wav = torch.FloatTensor(np.asarray(a, dtype=np.float32)).reshape(1, -1)
        with torch.no_grad():
            spec = spectrogram_torch(
                wav, conv.hps.data.filter_length, conv.hps.data.sampling_rate,
                conv.hps.data.hop_length, conv.hps.data.win_length, center=False,
            )
            # api.ToneColorConverter.extract_se() uses exactly this call:
            # the reference encoder over the transposed spectrogram.
            return conv.model.ref_enc(spec.transpose(1, 2)).unsqueeze(-1).detach().cpu()
    except Exception as e:  # noqa: BLE001
        log(f"source embedding failed: {e}")
        return None


def _wav_bytes_to_float(wav_bytes: bytes):
    import numpy as np
    with wave.open(io.BytesIO(wav_bytes)) as w:
        sr = w.getframerate()
        n = w.getnframes()
        raw = w.readframes(n)
        ch = w.getnchannels()
    a = np.frombuffer(raw, dtype=np.int16).astype("float32") / 32768.0
    if ch > 1:
        a = a.reshape(-1, ch).mean(axis=1)
    return a, sr


def _float_to_wav(a, sr: int) -> bytes:
    import numpy as np
    buf = io.BytesIO()
    with wave.open(buf, "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(sr)
        w.writeframes((np.clip(a, -1, 1) * 32767).astype("<i2").tobytes())
    return buf.getvalue()


def synthesize(text: str, lang: str = "ko", se_path: Path = SE_DEFAULT) -> bytes:
    """WAV bytes for `text`.

    Korean: MeloTTS-KR (default, local ONNX) or Piper speaks it, then OpenVoice
    moves the timbre toward Maya. The tone conversion is the part that carries Maya.
    """
    DEGRADED.clear()
    base, engine = base_wav(text, lang)
    if base is None:
        fail("no TTS voice available: install Piper or place MeloTTS-KR ONNX under vendor/melotts-kr-onnx/", 3)
    log(f"base_tts={engine} lang={lang} bytes={len(base)}")
    synthesize.last_engine = engine  # type: ignore[attr-defined]

    conv, _ = load_converter()
    if conv is None or not se_path.is_file():
        # Honest degradation: real Korean audio, just not yet Maya's timbre.
        # This MUST be visible in the result — a silent fallback used to report
        # ok:true while the voice was plain Piper (see HANDOFF §9).
        why = "openvoice 로드 실패(torch/libcxx?)" if conv is None else f"target_se 없음({se_path})"
        DEGRADED.append(why)
        log(f"returning {engine} audio unchanged: {why}")
        return base

    try:
        import torch
        audio, sr = _wav_bytes_to_float(base)
        target_se = torch.load(str(se_path), map_location="cpu")
        # src_se MUST describe the audio being converted (the base voice), not
        # OpenVoice's own base speaker: voice_conversion moves the timbre
        # from src_se to tgt_se, so a mismatched source distorts instead of
        # recolouring. Extract it from the base output itself.
        source_se = _extract_se_from_wav(conv, base)
        if source_se is None:
            DEGRADED.append(f"{engine} 음성 임베딩 추출 실패")
            log(f"could not embed the {engine} audio; returning {engine} audio unchanged")
            return base
        tmp_in = PIPER_DIR / "_in.wav"
        tmp_out = PIPER_DIR / "_out.wav"
        PIPER_DIR.mkdir(parents=True, exist_ok=True)
        tmp_in.write_bytes(base)
        # tau is the tone-conversion strength: smaller moves the timbre closer to
        # tgt_se. The library default (0.3) already lifts the spectral centroid
        # from ~1180 Hz (Piper) to ~1840 Hz toward Maya's ~2040 Hz on a measured
        # 4 s Korean clip; it is exposed so a caller can push harder if needed.
        conv.convert(
            audio_src_path=str(tmp_in),
            src_se=source_se,
            tgt_se=target_se,
            output_path=str(tmp_out),
            tau=float(os.environ.get("OPENVOICE_TAU", "0.3")),
            message="@OpenVoice",
        )
        return tmp_out.read_bytes()
    except Exception as e:  # noqa: BLE001
        DEGRADED.append(f"tone 변환 실패: {e}")
        log(f"tone conversion failed ({e}); returning {engine} audio unchanged")
        return base


# --------------------------------------------------------------------- main ---

def _serve(port: int) -> None:
    """HTTP /synthesize for adapters.js: {text, lang, voice_ref?} -> {wav_b64,...}."""
    from http.server import BaseHTTPRequestHandler, HTTPServer

    class H(BaseHTTPRequestHandler):
        def do_POST(self):  # noqa: N802
            if self.path.rstrip("/") != "/synthesize":
                self.send_error(404)
                return
            n = int(self.headers.get("content-length", 0) or 0)
            try:
                req = json.loads(self.rfile.read(n) or b"{}")
            except Exception:  # noqa: BLE001
                self.send_error(400, "invalid json")
                return
            text = str(req.get("text") or "").strip()
            if not text:
                self.send_error(400, "text is required")
                return
            lang = str(req.get("lang") or ("ko" if any("\uac00" <= c <= "\ud7af" for c in text) else "en"))
            engine_req = str(req.get("engine") or "").strip().lower()
            prev_engine = TTS_KO_ENGINE
            if engine_req:
                globals()["TTS_KO_ENGINE"] = engine_req
            try:
                wav = synthesize(text, lang)
            except SystemExit:  # fail() already wrote JSON to stderr
                if engine_req:
                    globals()["TTS_KO_ENGINE"] = prev_engine
                self.send_error(500, "synthesis failed")
                return
            base_engine = getattr(synthesize, "last_engine", None)
            if engine_req:
                globals()["TTS_KO_ENGINE"] = prev_engine
            body = json.dumps({
                "wav_b64": base64.b64encode(wav).decode(),
                "bytes": len(wav),
                "lang": lang,
                "base_engine": base_engine,
                "maya_timbre": not DEGRADED,
                "degraded_reason": DEGRADED or None,
            }).encode()
            self.send_response(200)
            self.send_header("content-type", "application/json")
            self.send_header("content-length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)

        def log_message(self, *a):  # keep the console clean
            pass

    log(f"serving on http://127.0.0.1:{port}/synthesize")
    HTTPServer(("127.0.0.1", port), H).serve_forever()


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--extract-se", action="store_true", help="write target_se from --reference")
    ap.add_argument("--reference", type=Path, default=REF_DEFAULT)
    ap.add_argument("--out", type=Path, default=None)
    ap.add_argument("--se", type=Path, default=SE_DEFAULT)
    ap.add_argument("--lang", default=None)
    ap.add_argument("--engine", default=None, help="ko base engine: auto|melo|piper (env TTS_KO_ENGINE)")
    ap.add_argument("--serve", action="store_true")
    ap.add_argument("--port", type=int, default=9090)
    args = ap.parse_args()
    if args.engine:
        global TTS_KO_ENGINE
        TTS_KO_ENGINE = args.engine.strip().lower()

    if args.extract_se:
        print(json.dumps(extract_se(args.reference, args.out or SE_DEFAULT), ensure_ascii=False))
        return
    if args.serve:
        _serve(args.port)
        return

    payload = sys.stdin.read().strip()
    text = ""
    lang = args.lang
    if payload.startswith("{"):
        req = json.loads(payload)
        text = str(req.get("text") or "")
        lang = lang or req.get("lang")
    else:
        text = payload
    if not text:
        fail("no text on stdin")
    lang = lang or ("ko" if any("\uac00" <= c <= "\ud7af" for c in text) else "en")

    wav = synthesize(text, lang, args.se)
    if args.out:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_bytes(wav)
        print(json.dumps({
            "ok": True, "out": str(args.out), "bytes": len(wav), "lang": lang,
            "base_engine": getattr(synthesize, "last_engine", None),
            # 비어 있으면 Maya 음색이 실제로 들어갔다. 값이 있으면 Piper 원본이다.
            "maya_timbre": not DEGRADED,
            "degraded_reason": DEGRADED or None,
        }, ensure_ascii=False))
    else:
        sys.stdout.buffer.write(wav)


if __name__ == "__main__":
    main()
