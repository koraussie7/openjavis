#!/usr/bin/env python3
"""MeloTTS-Korean (ONNX, gnyong/melotts-kr-onnx) — Intel Mac CPU 추론.

torch 불필요. onnxruntime CPU + python-mecab-ko 만으로 동작한다.
(Intel x86_64 macOS: torch>=2.3 휠 없음 → ONNX 경로 채택)

모델 입력 (melotts_kr_fp16_no_bert.onnx):
  x         int64[1,T]     심볼 ID (add_blank 적용)
  x_lengths int64[1]
  sid       int64[1]       화자 ID
  tone      int64[1,T]
  language  int64[1,T]     KR=0
  bert      f32[1,1024,T]  no_bert 모델에서는 미사용
  ja_bert   f32[1,768,T]   bert_kor.onnx (kykim/bert-kor-base) 특징 또는 0(uncond)
  noise_scale f32[], length_scale f32[], noise_scale_w f32[], sdp_ratio f32[]
출력: audio f32[audio_length]  (44.1kHz)

사용:
  P=~/.micromamba/envs/cohere-stt/bin/python
  $P server/voice/melotts_kr.py --text "안녕하세요, 마야입니다." --out /tmp/melo.wav
  $P server/voice/melotts_kr.py --text "..." --speed 0.9 --play
"""
from __future__ import annotations
import os, sys, json, argparse

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
MODEL_DIR = os.environ.get("MELO_DIR", os.path.join(ROOT, "vendor", "melotts-kr-onnx"))
REFS = os.path.join(MODEL_DIR, "refs")
CFG = json.load(open(os.path.join(MODEL_DIR, "melotts_kr_config.json"), encoding="utf-8"))

SAMPLE_RATE = int(CFG["data"]["sampling_rate"])
LANG_ID = {"KR": 0, "JP": 1, "ZH": 2, "EN": 3, "FR": 6, "ES": 7}


def _bootstrap():
    if REFS in sys.path:
        return
    sys.path.insert(0, REFS)


_SYM2ID = None


def _sym2id():
    global _SYM2ID
    if _SYM2ID is None:
        _SYM2ID = {s: i for i, s in enumerate(CFG["symbols"])}
    return _SYM2ID


def text_to_ids(text: str):
    """한국어 텍스트 → (ids, tones, lang_ids, phones, norm, word2ph). add_blank=True 로 확장."""
    _bootstrap()
    from melo.text import korean

    sym2id = _sym2id()
    norm = korean.text_normalize(text)
    phones, tones, word2ph = korean.g2p(norm)

    # g2p() 는 이미 양끝 "_" 를 포함하므로 add_blank 확장만 적용
    ids, tns, lang, kept = [], [], [], []
    for p, t in zip(phones, tones):
        sym = sym2id.get(p)
        if sym is None:
            continue  # 사전에 없는 심볼은 건너뜀
        ids.extend([0, sym, 0])  # blank=_=0 (melo 표준: 0 이 pad)
        tns.extend([0, t + 1, 0])
        lang.extend([0, LANG_ID["KR"], 0])
        kept.append(p)
    if len(ids) < 3:
        raise ValueError(f"too few phonemes for {text!r}: {phones!r}")
    return ids, tns, lang, kept, norm, word2ph, phones


def synth(text: str, out: str, *, sid: int = 0, speed: float = 1.0,
          model: str | None = None, length_scale: float | None = None,
          sdp_ratio: float = 0.2, noise_scale: float = 0.667,
          noise_scale_w: float = 0.8, session=None, use_bert: bool = False):
    import numpy as np
    import soundfile as sf

    ids, tones, langs, kept_phones, norm, word2ph, all_phones = text_to_ids(text)
    t = len(ids)

    if session is None:
        import onnxruntime as ort
        model = model or os.path.join(MODEL_DIR, "melotts_kr_fp16_no_bert.onnx")
        so = ort.SessionOptions()
        so.log_severity_level = 3
        session = ort.InferenceSession(model, so, providers=["CPUExecutionProvider"])

    lscale = float(length_scale if length_scale is not None else 1.0 / max(speed, 0.1))

    feat = None
    if use_bert:
        try:
            try:
                from melotts_bert import get_bert_feature
            except ImportError:
                sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
                from melotts_bert import get_bert_feature
            # word2ph 는 토큰→폰 매핑(sum==len(all_phones)). phone-level 특징을 만든 뒤
            # add_blank([0,sym,0]) 확장과 같은 3배로 늘려 T 축을 맞춘다.
            phone_feat = get_bert_feature(norm, word2ph)  # (1,768,len(all_phones))
            if phone_feat.shape[-1] == len(all_phones):
                import numpy as np
                # 심볼 사전에 없는 폰은 건너뛰었으므로 동일 마스크 적용
                sym2id = _sym2id()
                mask = [p in sym2id for p in all_phones]
                pf = phone_feat if all(mask) else phone_feat[:, :, mask]
                if pf.shape[-1] == len(kept_phones):
                    feat = np.repeat(pf, 3, axis=-1)  # (1,768,3*len(kept_phones)) == (1,768,T)
            # 길이 불일치 시 uncond(zeros)로 폴백
        except Exception as e:
            print(f"[melotts_kr] bert feature failed, falling back to zeros: {e}", file=sys.stderr)
            feat = None
    feed = {
        "x": np.array([ids], dtype=np.int64),
        "x_lengths": np.array([t], dtype=np.int64),
        "sid": np.array([sid], dtype=np.int64),
        "tone": np.array([tones], dtype=np.int64),
        "language": np.array([langs], dtype=np.int64),
        "bert": np.zeros((1, 1024, t), dtype=np.float32),
        "ja_bert": (feat if feat is not None
                    else np.zeros((1, 768, t), dtype=np.float32)),
        "noise_scale": np.array(noise_scale, dtype=np.float32),
        "length_scale": np.array(lscale, dtype=np.float32),
        "noise_scale_w": np.array(noise_scale_w, dtype=np.float32),
        "sdp_ratio": np.array(sdp_ratio, dtype=np.float32),
    }
    names = {i.name for i in session.get_inputs()}
    feed = {k: v for k, v in feed.items() if k in names}

    audio = np.asarray(session.run(None, feed)[0], dtype=np.float32).reshape(-1)
    # 안전 클리핑 (fp16 경로에서 간혹 1.0 초과)
    peak = float(np.abs(audio).max() or 1.0)
    if peak > 1.0:
        audio = audio / peak * 0.98
    sf.write(out, audio, SAMPLE_RATE)
    return {"out": out, "duration": len(audio) / SAMPLE_RATE, "sr": SAMPLE_RATE,
            "phonemes": kept_phones, "normalized": norm}


def get_session(model: str | None = None):
    """서버/배치용 세션 재사용 헬퍼."""
    import onnxruntime as ort
    model = model or os.path.join(MODEL_DIR, "melotts_kr_fp16_no_bert.onnx")
    so = ort.SessionOptions()
    so.log_severity_level = 3
    return ort.InferenceSession(model, so, providers=["CPUExecutionProvider"])


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--text", required=True)
    ap.add_argument("--out", default="/tmp/melotts_kr.wav")
    ap.add_argument("--speed", type=float, default=1.0)
    ap.add_argument("--length-scale", type=float, default=None)
    ap.add_argument("--sid", type=int, default=0, help="화자 ID (KR 단일화자=0)")
    ap.add_argument("--model", default=None, help="onnx 파일 경로")
    ap.add_argument("--bert", action="store_true",
                    help="bert_kor.onnx 특징 사용 (운율·발음 개선, CPU 부담 증가)")
    ap.add_argument("--play", action="store_true")
    a = ap.parse_args()
    r = synth(a.text, a.out, sid=a.sid, speed=a.speed,
              model=a.model, length_scale=a.length_scale, use_bert=a.bert)
    print(f"{r['out']}  {r['duration']:.2f}s  sr={r['sr']}")
    print(f"phones: {' '.join(r['phonemes'])}")
    if a.play:
        import subprocess
        subprocess.run(["afplay", r["out"]])


if __name__ == "__main__":
    main()
