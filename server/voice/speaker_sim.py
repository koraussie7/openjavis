#!/usr/bin/env python3
"""화자 유사도 측정 (CAM++ 192d 임베딩, Seed-VC 번들 모델 재사용).

librosa 없이 soundfile + numpy(FFT)로 80-dim log-mel 을 직접 계산합니다.

사용:
  ~/.micromamba/envs/seedvc/bin/python server/voice/speaker_sim.py \
      --ref references/maya_real_from_video.wav \
      outputs_tts/libra/maya_ko.wav outputs_tts/libra/maya_en.wav
"""
from __future__ import annotations
import os, sys, argparse

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
SEEDVC = os.path.join(ROOT, "vendor", "seed-vc")
CKPT = os.path.join(SEEDVC, "campplus_cn_common.bin")
SR = 16000

_MEL_FB = None


def _load_wav(path: str):
    """16k mono float32 로드 (resample 은 선형 보간)."""
    import numpy as np
    import soundfile as sf
    wav, sr = sf.read(path, dtype="float32", always_2d=True)
    wav = wav.mean(axis=1)
    if sr != SR:
        n = int(round(len(wav) * SR / sr))
        wav = np.interp(np.linspace(0, len(wav) - 1, n), np.arange(len(wav)), wav).astype("float32")
    return wav


def _mel_filterbank(fmin=20.0, fmax=7600.0, n_mels=80, n_fft=400):
    """HTK 스타일 삼각 멜 필터뱅크 (n_fft//2+1, n_mels)."""
    global _MEL_FB
    if _MEL_FB is not None:
        return _MEL_FB
    import numpy as np
    hz2mel = lambda f: 2595.0 * np.log10(1.0 + f / 700.0)
    mel2hz = lambda m: 700.0 * (10.0 ** (m / 2595.0) - 1.0)
    mels = np.linspace(hz2mel(fmin), hz2mel(fmax), n_mels + 2)
    freqs = mel2hz(mels)
    bins = np.floor((n_fft + 1) * freqs / SR).astype(int)
    fb = np.zeros((n_mels, n_fft // 2 + 1), dtype="float32")
    for i in range(n_mels):
        l, c, r = bins[i], bins[i + 1], bins[i + 2]
        if c == l:
            c = l + 1
        if r == c:
            r = c + 1
        for k in range(l, c):
            fb[i, k] = (k - l) / (c - l)
        for k in range(c, r):
            fb[i, k] = (r - k) / (r - c)
    _MEL_FB = fb
    return fb


def log_mel(wav):
    """(T,80) log-mel (frame=25ms, hop=10ms)."""
    import numpy as np
    n_fft, hop = 400, 160
    if len(wav) < n_fft:
        wav = np.pad(wav, (0, n_fft - len(wav)))
    n_frames = 1 + (len(wav) - n_fft) // hop
    idx = np.arange(n_fft)[None, :] + hop * np.arange(n_frames)[:, None]
    frames = wav[idx] * np.hamming(n_fft)[None, :]
    spec = np.abs(np.fft.rfft(frames, n=n_fft)) ** 2
    mel = spec @ _mel_filterbank().T
    return np.log(mel + 1e-6).astype("float32")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--ref", required=True)
    ap.add_argument("targets", nargs="+")
    a = ap.parse_args()
    a.ref = os.path.abspath(a.ref)
    a.targets = [os.path.abspath(t) for t in a.targets]

    sys.path.insert(0, SEEDVC)
    os.chdir(SEEDVC)  # Seed-VC 모듈이 패키지 루트 기준으로 import 됨
    import numpy as np
    import torch
    from modules.campplus.DTDNN import CAMPPlus

    model = CAMPPlus(feat_dim=80, embedding_size=192)
    model.load_state_dict(torch.load(CKPT, map_location="cpu"))
    model.eval()

    def emb(path):
        m = log_mel(_load_wav(path))  # (T,80)
        # Kaldi fbank 스케일(16bit 정수Range)로 맞춰줌
        f = torch.from_numpy(m * 32768.0).unsqueeze(0)  # (1,T,80)
        f = f - f.mean(dim=1, keepdim=True)
        with torch.no_grad():
            return model(f).squeeze(0)

    ref = emb(a.ref)
    print(f"ref: {a.ref}")
    for t in a.targets:
        cos = torch.nn.functional.cosine_similarity(ref, emb(t), dim=0).item()
        verdict = "SAME" if cos >= 0.70 else ("GRAY" if cos >= 0.55 else "DIFF")
        print(f"  {cos:+.3f}  {verdict}  {t}")


if __name__ == "__main__":
    main()
