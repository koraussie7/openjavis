#!/usr/bin/env python3
"""On-device Cohere Transcribe 2.0 Nano: 16 kHz mono WAV on stdin -> {"text": "..."} on stdout.

    python3 server/cohere_local.py --lang ko < speech.wav

Why a separate process: the model is 450M parameters (Apache-2.0,
CohereLabs/cohere-transcribe-2.0-nano). Running it in a child keeps the Node
event loop free and lets a crashed model take only the child down.

Install once:
    pip install -U "transformers>=4.56" torch soundfile
    # first run downloads the weights (~1.8 GB)

Env:
    COHERE_LOCAL_MODEL   override the HF model id
    COHERE_LOCAL_DEVICE  override device ("cpu" | "cuda" | "mps")

API follows the model card:
    inputs = processor.apply_transcription_request(audio, language=...).to(model.device, dtype=model.dtype)
    out    = model.generate(**inputs)
    text   = processor.decode(out, skip_special_tokens=True,
                              audio_chunk_index=inputs["audio_chunk_index"])[0]
"""
import argparse
import io
import json
import os
import sys

MODEL_ID = os.environ.get("COHERE_LOCAL_MODEL", "CohereLabs/cohere-transcribe-2.0-nano")


def fail(msg: str) -> "None":
    print(json.dumps({"error": msg}), file=sys.stderr)
    sys.exit(2)


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--lang", default="en",
                    help="ISO-639-1 hint, or 'auto' for language detection")
    args = ap.parse_args()

    try:
        import torch
        import soundfile as sf
        from transformers import AutoModelForSpeechSeq2Seq, AutoProcessor
    except ImportError as e:
        fail(f"missing dependency ({e}); pip install -U 'transformers>=4.56' torch soundfile")

    raw = sys.stdin.buffer.read()
    if not raw:
        fail("empty stdin (expected a WAV)")
    try:
        audio, sr = sf.read(io.BytesIO(raw), dtype="float32", always_2d=True)
        mono = audio.mean(axis=1)  # the model averages channels too
    except Exception as e:
        fail(f"cannot read WAV: {e}")

    device = os.environ.get("COHERE_LOCAL_DEVICE") or (
        "cuda" if torch.cuda.is_available() else "cpu"
    )
    # NOTE: Apple MPS is intentionally NOT auto-selected. On Intel Macs (and many
    # Apple-silicon setups) `torch.backends.mps.is_available()` returns True but the
    # Metal backend aborts the process on this model's long-form ops. Opt in only
    # via COHERE_LOCAL_DEVICE=mps when you have verified it works.
    dtype = torch.float16 if device in ("cuda", "mps") else torch.float32
    try:
        processor = AutoProcessor.from_pretrained(MODEL_ID)
        model = AutoModelForSpeechSeq2Seq.from_pretrained(MODEL_ID, dtype=dtype).to(device)
    except Exception as e:
        fail(f"cannot load {MODEL_ID}: {e}")

    # The card treats an in-memory 16 kHz mono array as valid `audio`; we pass the
    # array (not a temp file) and let language=None mean "detect".
    language = None if args.lang in ("auto", "none") else args.lang
    inputs = processor.apply_transcription_request(mono, language=language).to(model.device, dtype=model.dtype)
    with torch.inference_mode():
        outputs = model.generate(**inputs)
    text = processor.decode(
        outputs, skip_special_tokens=True, audio_chunk_index=inputs["audio_chunk_index"]
    )[0]
    print(json.dumps({"text": text.strip()}))


if __name__ == "__main__":
    main()
