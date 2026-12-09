#!/usr/bin/env python3
"""Qwen3-TTS single-config benchmark — ONE config per process.

Why: torch.set_num_interop_threads() raises once parallel work has started
("cannot set number of interop threads after parallel work has started"), and
re-loading a second model in the same process on a memory-starved box is
unreliable. So the sweep runner (tmp_bench_sweep.sh) spawns this script once
per config.

Usage:
  .venv-qwen-tts/bin/python tmp_bench_one.py --label "0.6B fp32 t8" \
      --model Qwen/Qwen3-TTS-12Hz-0.6B-Base --dtype fp32 --threads 8 [--repeat 3]
"""
import gc, os, sys, json, time, statistics, argparse
from pathlib import Path

ROOT = Path(__file__).resolve().parent
for line in (ROOT / ".env").read_text(encoding="utf-8").splitlines():
    line = line.strip()
    if not line or line.startswith("#") or "=" not in line:
        continue
    k, _, v = line.partition("=")
    os.environ.setdefault(k.strip(), v.strip().strip('"').strip("'"))

import torch

DTYPES = {"fp32": torch.float32, "bf16": torch.bfloat16, "fp16": torch.float16}
MODE = (os.environ.get("QWEN3_TTS_MODE") or "custom").lower()
REF = os.environ.get("QWEN3_TTS_REF_AUDIO")
DEVICE = (os.environ.get("QWEN3_TTS_DEVICE") or "cpu").lower()
TEXT = "안녕하세요. 오늘은 날씨가 정말 좋네요."
MAX_NEW_TOKENS = int(os.environ.get("QWEN3_TTS_MAX_TOKENS") or "256")
LANG = "korean"


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--label", required=True)
    ap.add_argument("--model", default="Qwen/Qwen3-TTS-12Hz-1.7B-CustomVoice")
    ap.add_argument("--dtype", default="fp32", choices=list(DTYPES))
    ap.add_argument("--threads", type=int, default=8)
    ap.add_argument("--repeat", type=int, default=3)
    ap.add_argument("--quant", default=None, choices=["int8dyn", "compile", "int8dyn+compile"])
    args = ap.parse_args()

    dtype = DTYPES[args.dtype]
    torch.set_num_threads(args.threads)
    # Must be set before ANY torch parallel work — this is a fresh process.
    try:
        torch.set_num_interop_threads(1)
    except RuntimeError as e:
        print(json.dumps({"label": args.label, "error": f"interop: {e}"}), flush=True)
        sys.exit(1)

    from qwen_tts import Qwen3TTSModel

    print(json.dumps({"label": args.label, "model": args.model.rsplit("/", 1)[-1],
                      "device": DEVICE, "dtype": args.dtype, "threads": args.threads,
                      "quant": args.quant, "torch": torch.__version__,
                      "cpus": os.cpu_count()}, ensure_ascii=False), flush=True)

    t0 = time.time()
    kwargs = dict(dtype=dtype)
    if DEVICE != "cpu":
        kwargs["device_map"] = DEVICE
    m = Qwen3TTSModel.from_pretrained(args.model, **kwargs)
    load_s = time.time() - t0

    q_s = 0.0
    if args.quant and "int8dyn" in args.quant:
        t0 = time.time()
        m.model = torch.ao.quantization.quantize_dynamic(m.model, {torch.nn.Linear}, dtype=torch.qint8)
        q_s = time.time() - t0
    if args.quant and "compile" in args.quant:
        m.model = torch.compile(m.model, mode="reduce-overhead", dynamic=False)

    kw = dict(text=TEXT, language=LANG, max_new_tokens=MAX_NEW_TOKENS, do_sample=False)

    def run():
        if MODE == "clone":
            return m.generate_voice_clone(ref_audio=REF, x_vector_only_mode=True, **kw)
        return m.generate_custom_voice(speaker=m.get_supported_speakers()[0], **kw)

    t0 = time.time()
    run()  # warmup (compile recompile happens here)
    warm_s = time.time() - t0

    times, dur, arr, sr = [], 0.0, None, 24000
    for _ in range(args.repeat):
        t0 = time.time()
        wavs, sr = run()
        times.append(time.time() - t0)
        arr = wavs[0]
        dur = len(arr) / sr

    med = statistics.median(times)
    print(json.dumps({
        "label": args.label, "model": args.model.rsplit("/", 1)[-1],
        "device": DEVICE, "dtype": args.dtype, "threads": args.threads, "quant": args.quant,
        "load_s": round(load_s, 2), "quant_s": round(q_s, 2), "warm_s": round(warm_s, 2),
        "gen_s": [round(t, 2) for t in times], "gen_s_med": round(med, 2),
        "audio_s": round(dur, 2), "rtf": round(med / dur, 3),
    }, ensure_ascii=False), flush=True)

    import soundfile as sf
    sf.write(str(ROOT / f"tmp_bench_{args.label.replace(' ', '_').replace('+', 'p')}.wav"),
             arr if arr.dtype.kind == "f" else arr.astype("float32") / 32768.0, sr)

    del m
    gc.collect()


if __name__ == "__main__":
    main()
