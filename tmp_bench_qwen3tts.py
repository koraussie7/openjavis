#!/usr/bin/env python3
"""Qwen3-TTS 최적화 벤치 (같은 문장, 여러 dtype/스레드/양자화/컴파일 조합).

사용: .venv-qwen-tts/bin/python tmp_bench_qwen3tts.py [--only 0,1]
환경: .env 의 QWEN3_TTS_MODE/REF_AUDIO 를 그대로 쓴다.
      QWEN3_TTS_DEVICE=mps 를 주면 MPS 로 비교.

지표: load_s(로드), quant_s(양자화), gen_s(생성, 3회 중앙값), audio_s, rtf(생성/오디오 길이).
      rtf < 1 이면 실시간보다 빠름. 출력 오디오는 tmp_bench_<label>.wav 로 저장.
"""
import gc, os, sys, json, time, statistics
from pathlib import Path

ROOT = Path(__file__).resolve().parent
for line in (ROOT / ".env").read_text(encoding="utf-8").splitlines():
    line = line.strip()
    if not line or line.startswith("#") or "=" not in line:
        continue
    k, _, v = line.partition("=")
    os.environ.setdefault(k.strip(), v.strip().strip('"').strip("'"))

import torch

MODE = (os.environ.get("QWEN3_TTS_MODE") or "custom").lower()
REF = os.environ.get("QWEN3_TTS_REF_AUDIO")
DEVICE = (os.environ.get("QWEN3_TTS_DEVICE") or "cpu").lower()
MODEL_ID = os.environ.get("QWEN3_TTS_MODEL") or (
    "Qwen/Qwen3-TTS-12Hz-1.7B-Base" if MODE == "clone" else "Qwen/Qwen3-TTS-12Hz-1.7B-CustomVoice")
TEXT = "안녕하세요. 오늘은 날씨가 정말 좋네요."
MAX_NEW_TOKENS = int(os.environ.get("QWEN3_TTS_MAX_TOKENS") or "256")
LANG = "korean"
REPEAT = 3

CPU_CONFIGS = [
    ("fp32 t4",   torch.float32, 4, None),
    ("fp32 t8",   torch.float32, 8, None),
    ("fp32 t12",  torch.float32, 12, None),
    ("fp32 t16",  torch.float32, 16, None),
    ("bf16 t4",   torch.bfloat16, 4, None),
    ("bf16 t8",   torch.bfloat16, 8, None),
    ("bf16 t12",  torch.bfloat16, 12, None),
    ("bf16 t16",  torch.bfloat16, 16, None),
    ("fp32 int8dyn t8",  torch.float32, 8, "int8dyn"),
    ("fp32 int8dyn t12", torch.float32, 12, "int8dyn"),
    ("bf16 int8dyn t8",  torch.bfloat16, 8, "int8dyn"),
    ("fp32 int8dyn+compile t12", torch.float32, 12, "int8dyn+compile"),
    ("fp32 compile t12", torch.float32, 12, "compile"),
]
MPS_CONFIGS = [
    ("mps fp16", torch.float16, 4, None),
    ("mps fp32", torch.float32, 4, None),
]
# 스레드/양자화 확정 비교용 (기본: 현재 운영 설정 fp32 t8 vs t12, 1.7B·0.6B 둘 다)
FINAL_CONFIGS = [
    ("1.7B fp32 t8",  torch.float32, 8, None),
    ("1.7B fp32 t12", torch.float32, 12, None),
    ("0.6B fp32 t8",  torch.float32, 8, None),
    ("0.6B fp32 t12", torch.float32, 12, None),
    ("0.6B bf16 t12", torch.bfloat16, 12, None),
]
MODEL_0_6B = "Qwen/Qwen3-TTS-12Hz-0.6B-Base"
CONFIGS = MPS_CONFIGS if DEVICE == "mps" else CPU_CONFIGS

only = None
if "--final" in sys.argv:
    CONFIGS = FINAL_CONFIGS
if "--only" in sys.argv:
    only = {int(x) for x in sys.argv[sys.argv.index("--only") + 1].split(",")}


def quantize_dynamic(model):
    """Linear 만 int8 dynamic(weight+activation) 양자화. Embedding/LayerNorm/Conv 은 유지."""
    return torch.ao.quantization.quantize_dynamic(model, {torch.nn.Linear}, dtype=torch.qint8)


def maybe_compile(model):
    """torch.compile: CPU(k) / MPS 에서 FFN+attention 커널을 fuse. 워밍업에서 recompile 비용 발생."""
    fn = getattr(model, "model", None)
    if fn is None:
        raise RuntimeError("model.model 가 없어 compile 대상이 없습니다")
    model.model = torch.compile(fn, mode="reduce-overhead", dynamic=False)
    return model


_interop_set = False


def bench(label, dtype, threads, quant, model_id=None):
    global _interop_set
    torch.set_num_threads(threads)
    if not _interop_set:
        try:
            torch.set_num_interop_threads(1)
            _interop_set = True
        except RuntimeError:
            pass
    from qwen_tts import Qwen3TTSModel
    t0 = time.time()
    kwargs = dict(dtype=dtype)
    if DEVICE != "cpu":
        kwargs["device_map"] = DEVICE
    m = Qwen3TTSModel.from_pretrained(model_id or MODEL_ID, **kwargs)
    load_s = time.time() - t0
    q_s = 0.0
    try:
        if quant and "int8dyn" in quant:
            t0 = time.time()
            m.model = quantize_dynamic(m.model)
            q_s = time.time() - t0
        if quant and "compile" in quant:
            m = maybe_compile(m)
        kw = dict(text=TEXT, language=LANG, max_new_tokens=MAX_NEW_TOKENS, do_sample=False)
        def run():
            if MODE == "clone":
                return m.generate_voice_clone(ref_audio=REF, x_vector_only_mode=True, **kw)
            return m.generate_custom_voice(speaker=m.get_supported_speakers()[0], **kw)
        # 워밍업 (compile 이면 여기서 recompile)
        t0 = time.time()
        run()
        warm_s = time.time() - t0
        times, dur = [], 0.0
        for _ in range(REPEAT):
            t0 = time.time()
            wavs, sr = run()
            times.append(time.time() - t0)
            arr = wavs[0]
            dur = len(arr) / sr
        print(json.dumps({
            "label": label, "model": (model_id or MODEL_ID).rsplit("/", 1)[-1],
            "device": DEVICE, "dtype": str(dtype).replace("torch.", ""),
            "threads": threads, "quant": quant,
            "load_s": round(load_s, 2), "quant_s": round(q_s, 2), "warm_s": round(warm_s, 2),
            "gen_s": [round(t, 2) for t in times], "gen_s_med": round(statistics.median(times), 2),
            "audio_s": round(dur, 2), "rtf": round(statistics.median(times) / dur, 3),
        }, ensure_ascii=False), flush=True)
        import soundfile as sf
        sf.write(str(ROOT / f"tmp_bench_{label.replace(' ', '_').replace('+', 'p')}.wav"),
                 arr if arr.dtype.kind == "f" else arr.astype("float32") / 32768.0, sr)
    except Exception as e:
        print(json.dumps({"label": label, "error": f"{type(e).__name__}: {e}"}, ensure_ascii=False), flush=True)
    finally:
        del m
        gc.collect()


if __name__ == "__main__":
    print(json.dumps({"mode": MODE, "device": DEVICE, "model": MODEL_ID, "torch": torch.__version__,
                      "cpus": os.cpu_count(), "mps": torch.backends.mps.is_available()}), flush=True)
    for i, cfg in enumerate(CONFIGS):
        if only is not None and i not in only:
            continue
        cfg = tuple(cfg)
        if not cfg[-1] and "0.6B" in cfg[0] and len(cfg) == 4:
            cfg = cfg + (MODEL_0_6B,)
        bench(*cfg)
