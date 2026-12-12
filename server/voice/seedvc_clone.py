#!/usr/bin/env python3
"""Seed-VC 한국어 음성 클론 (Piper TTS → Seed-VC 음성 변환).

OpenVoice와 달리 Seed-VC는 **음색 + 억양/발음**을 동시에 변환하는
zero-shot voice conversion 모델입니다. 참조 음성(3~30초)만 있으면
따로 학습하지 않고도 대상 화자의 목소리로 말하게 할 수 있습니다.

사용:
  P=~/.micromamba/envs/seedvc/bin/python
  cd ~/CodeGPT/openjavis-live

  # 파일 변환 (Piper 출력 → Maya 목소리)
  $P server/voice/seedvc_clone.py \
      --source outputs_tts/piper/_in.wav \
      --reference references/maya_real_from_video.wav \
      --out outputs_tts/maya_clone.wav

  # 텍스트 → Maya 목소리 (Piper 합성까지)
  $P server/voice/seedvc_clone.py --text "안녕하세요, 마야입니다." \
      --reference references/maya_real_from_video.wav --out /tmp/clone.wav

  # HTTP 서버 (POST /clone, form: text | file, reference)
  $P server/voice/seedvc_clone.py --serve --port 9091
"""
from __future__ import annotations
import os, sys, argparse, json, tempfile, io, re, subprocess

# Apple Silicon(MPS) 에서 torch.stft / _fft_r2c 가 미구현 → CPU 로 폴백시킨다.
# torch import 전에 반드시 설정해야 하므로 최상단에서 지정한다.
os.environ.setdefault("PYTORCH_ENABLE_MPS_FALLBACK", "1")

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
SEEDVC_DIR = os.path.join(ROOT, "vendor", "seed-vc")
PY = sys.executable

DEFAULT_REFERENCE = os.path.join(ROOT, "references", "maya_real_from_video.wav")

# Libra-TTS (Ekam/Libra-TTS) — ONNX 백엔드는 Intel Mac(CPU)에서 동작.
# pretrained voice "maya" 를 fuse 해서 학습 없이 Maya 목소리를 바로 쓴다.
LIBRA_PY = os.path.join(ROOT, "vendor", "libra-venv", "bin", "libra-tts")


# ---------------------------------------------------------------- Libra-TTS

def _lang_of(text: str) -> str:
    """문장 단위 언어 감지: 한글 음절이 있으면 ko, 아니면 en."""
    return "ko" if re.search(r"[\uac00-\ud7a3]", text) else "en"


def _shift_semitones(path: str, semitones: float) -> str:
    """resample 기반 피치 이동(스피드/포먼트도 같이 올라감).

    Libra 의 내장 maya 는 실제 Maya 보다 약 6반음 낮다(F0 178 Hz vs 251 Hz).
    Libra CLI 에 pitch 옵션이 없어서 출력 wav 를 읽어 재생 속도를 바꾼다.
    """
    if not semitones:
        return path
    import numpy as np
    import soundfile as sf
    a, sr = sf.read(path, dtype="float32")
    ratio = 2.0 ** (semitones / 12.0)
    n = int(len(a) / ratio)
    idx = np.linspace(0, len(a) - 1, n)
    if a.ndim > 1:
        out = np.stack([np.interp(idx, np.arange(len(a)), a[:, c]) for c in range(a.shape[1])], axis=1)
    else:
        out = np.interp(idx, np.arange(len(a)), a)
    sf.write(path, out.astype("float32"), sr)
    return path


def clone_text_libra(text: str, out: str = "/tmp/maya_libra.wav", *,
                     voice: str = "maya", lang: str | None = None,
                     style: str | None = None, pace: str | None = None,
                     pitch_semitones: float = 0.0) -> str:
    """Libra-TTS 로 텍스트를 지정 voice(기본 maya) 목소리로 합성한다.

    Libra 는 문장별 언어를 auto 로 감지한다(스크립트 기반: 한글=ko,
    라틴=영어). 즉 한 문장 안에 한국어/영어가 섞여도 그대로 처리되고,
    Seed-VC 처럼 길이 때문에 문장을 잘라 이어붙일 필요가 없다.
    """
    if not text.strip():
        return out
    cmd = [LIBRA_PY, text, "-v", voice,
           "-l", lang or "auto", "-o", out, "--backend", "onnx"]
    if style:
        cmd += ["-s", style]
    if pace:
        cmd += ["--pace", pace]
    r = subprocess.run(cmd, capture_output=True)
    if r.returncode != 0:
        raise RuntimeError(f"libra-tts failed: {r.stderr.decode()[-1200:]}")
    if pitch_semitones:
        _shift_semitones(out, pitch_semitones)
    return out


def clone_text_libra_voice(text: str, reference: str = DEFAULT_REFERENCE,
                           out: str = "/tmp/maya_libra_clone.wav", *,
                           voice: str = "maya", lang: str | None = None,
                           style: str | None = None, pace: str | None = None,
                           pitch_semitones: float = 0.0,
                           one_shot: bool = False,
                           wrapper=None, **seedvc_kw) -> str:
    """한 방: Libra 로 내용·억양 합성 → Seed-VC 로 우리 Maya 음색 변환.

    Libra 는 8개 고정 voice 만 있고 참조 음성 입력이 없어서 우리가 만든 Maya
    음색을 직접 넣을 수 없다. 대신 Libra 로 문장(내용/언어/억양)을 만들고,
    그 결과를 Seed-VC 로 우리 참조음성(reference)에 맞춰 음색만 바꾼다.
    Libra 내장 maya 가 실 Maya 보다 낮으면 auto_f0 보정이 어차피 맞춰주지만,
    pitch_semitones 로 먼저 올려두면 변환 품질이 더 안정적이다.

    one_shot=True 이면 문장 분할·이어붙이기 없이 전체 텍스트를 한 번에
    Libra 로 합성하고 한 번만 Seed-VC 를 통과시킨다(억양이 끊기지 않음).
    """
    if not text.strip():
        return out
    tmpdir = tempfile.mkdtemp(prefix="libraclone_")
    src = os.path.join(tmpdir, "libra_src.wav")
    w = wrapper or _load_wrapper(librosa_shim=True)
    if one_shot:
        clone_text_libra(text, src, voice=voice, lang=lang, style=style,
                         pace=pace, pitch_semitones=pitch_semitones)
        convert(src, reference, out, wrapper=w, **seedvc_kw)
        return out
    # 문장 단위 분할 합성(기본): 길이 제한 안정성, 짧은 무음 간격으로 이어붙임
    parts = [p.strip() for p in re.split(r"(?<=[.!?。])\s+|\n+", text) if p.strip()]
    chunks = []
    for i, part in enumerate(parts):
        part_src = os.path.join(tmpdir, f"libra_{i}.wav")
        clone_text_libra(part, part_src, voice=voice, lang=lang, style=style,
                         pace=pace, pitch_semitones=pitch_semitones)
        dst = os.path.join(tmpdir, f"dst_{i}.wav")
        convert(part_src, reference, dst, wrapper=w, **seedvc_kw)
        chunks.append(dst)
    import numpy as np
    import soundfile as sf
    audios, sr = [], None
    for c in chunks:
        arr, sr = sf.read(c, dtype="float32")
        audios.append(arr)
    gap = np.zeros(int(sr * 0.25), dtype="float32")
    merged = np.concatenate([x for a in audios for x in (a, gap)])[:-len(gap)]
    sf.write(out, merged, sr)
    return out


def _mac_say_tts(text: str, out_path: str, voice: str = "Yuna",
                 pitch: int = 0) -> str:
    """macOS `say` 로 한국어 기본 음성을 만든다 (Piper 대체, 외부 의존성 없음).

    `say` 는 `.aiff` 로 저장하고, 그대로 Seed-VC 입력으로 쓸 수 있다.
    사용 가능한 한국어 음성: Yuna, Sandy, Shelley, Flo, Eddy ...

    pitch 는 반음 단위. `[[pbas +N]]` 임베드 명령으로 F0 만 올린다
    (resample 과 달리 포먼트·속도가 그대로라 화자 유사도가 떨어지지 않음).
    """
    spoken = f"[[pbas {pitch:+d}]]{text}" if pitch else text
    # `--data-format=LEF32@44100` 은 일부 macOS 에서 거부됨(fmt?).
    # WAVE + 16-bit 는 모든 버전에서 동작하며 Seed-VC 입력으로 그대로 쓸 수 있다.
    raw = out_path + ".say.wav"
    r = subprocess.run(["say", "-v", voice, "-o", raw,
                        "--file-format=WAVE", "--data-format=LEI16@22050"],
                       input=spoken.encode("utf-8"), capture_output=True)
    if r.returncode != 0 or not os.path.exists(raw) or os.path.getsize(raw) < 1024:
        msg = r.stderr.decode(errors="replace")[-400:]
        raise RuntimeError(f"say failed({voice}): {msg or 'empty output'}")
    import soundfile as sf
    a, sr = sf.read(raw, dtype="float32", always_2d=False)
    if a.ndim > 1:
        a = a.mean(axis=1)
    sf.write(out_path, a, sr)
    os.unlink(raw)
    return out_path


def _play(path: str) -> None:
    """맥 스피커로 재생 (macOS 내장 afplay)."""
    subprocess.run(["afplay", path], check=False)


def _tts_source(text: str, out_path: str, engine: str = "macsay",
                voice: str = "Yuna", pitch: int = 0) -> str:
    """내용(source) 음성 생성. engine: macsay | piper"""
    if engine == "piper":
        return _piper_tts(text, out_path)
    return _mac_say_tts(text, os.path.splitext(out_path)[0] + ".aiff",
                        voice=voice, pitch=pitch)


def _piper_tts(text: str, out_path: str, model_dir: str | None = None) -> str:
    """Piper(ko_KR-kss-medium)로 한국어 기본 음성을 만든다."""
    model_dir = model_dir or os.path.join(ROOT, "outputs_tts", "piper")
    pipe = subprocess.run(
        [PY, "-m", "piper", "--model", os.path.join(model_dir, "ko_KR-kss-medium.onnx"),
         "--output_file", out_path],
        input=text.encode("utf-8"), capture_output=True,
    )
    if pipe.returncode != 0:
        raise RuntimeError(f"piper failed: {pipe.stderr.decode()[-800:]}")
    return out_path


def _load_wrapper(librosa_shim: bool = False):
    # shim 디렉터리는 항상 최우선. dac 가 import 시점에 audiotools 를 요구하는데,
    # 실제 audiotools 는 git 전용 무거운 빌드라 shims/audiotools 로 대체한다.
    # librosa 도 Seed-VC의 campplus/silero 가 요구하므로(Intel Mac 은 pip 빌드 불가)
    # 같은 shims/ 아래에서 해결한다.
    shim = os.path.join(ROOT, "server", "voice", "shims")
    if shim not in sys.path:
        sys.path.insert(0, shim)
    sys.path.insert(0, SEEDVC_DIR)
    from seed_vc_wrapper import SeedVCWrapper
    return SeedVCWrapper()


def convert(source: str, reference: str, out: str, *, f0: bool = True,
            steps: int = 30, cfg: float = 0.7, auto_f0: bool = True,
            pitch_shift: float = 0.0, wrapper=None):
    """source(내용·언어)를 reference(화자)의 목소리로 변환해 out에 저장."""
    import numpy as np
    import soundfile as sf
    w = wrapper or _load_wrapper()
    try:
        audio = next(iter(w.convert_voice(
            source, reference,
            diffusion_steps=steps,
            inference_cfg_rate=cfg,
            f0_condition=f0,
            auto_f0_adjust=auto_f0,
            pitch_shift=pitch_shift,
            stream_output=False,
        )))
    except StopIteration as e:
        # stream_output=False 인 경우 generator 가 값을 return 으로 넘기므로
        # StopIteration.value 에 실제 numpy 배열이 담겨 있다.
        audio = e.value
    audio = np.asarray(audio, dtype="float32")
    sr = 44100 if f0 else 22050
    sf.write(out, audio, sr)
    return out, sr


def clone_text(text: str, reference: str = DEFAULT_REFERENCE, out: str = "/tmp/maya_clone.wav",
               **kw) -> str:
    # 문장 단위로 나눠 길이 제한(Seed-VC는 30초 내외가 안정적)
    parts = [p.strip() for p in re.split(r"(?<=[.!?。])\s+|\n+", text) if p.strip()]
    if not parts:
        return out
    tmpdir = tempfile.mkdtemp(prefix="seedvc_")
    engine = kw.pop("engine", "macsay")
    voice = kw.pop("voice", "Yuna")
    pitch = int(kw.pop("pitch", 0))
    w = _load_wrapper(librosa_shim=True)
    chunks = []
    for i, part in enumerate(parts):
        src = (os.path.join(tmpdir, f"src_{i}.wav"))
        _tts_source(part, src, engine=engine, voice=voice, pitch=pitch)
        dst = os.path.join(tmpdir, f"dst_{i}.wav")
        convert(src, reference, dst, wrapper=w, **kw)
        chunks.append(dst)
    # 이어붙이기 (짧은 무음 간격)
    import numpy as np
    import soundfile as sf
    srs, audios = [], []
    for c in chunks:
        a, sr = sf.read(c, dtype="float32")
        srs.append(sr); audios.append(a)
    sr = srs[0]
    gap = np.zeros(int(sr * 0.25), dtype="float32")
    merged = np.concatenate([x for a in audios for x in (a, gap)])[:-len(gap)]
    sf.write(out, merged, sr)
    return out


def serve(port: int):
    from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
    wrapper = _load_wrapper(librosa_shim=True)

    class H(BaseHTTPRequestHandler):
        def do_POST(self):
            n = int(self.headers.get("Content-Length", 0))
            body = self.rfile.read(n)
            try:
                data = json.loads(body or b"{}")
                ref = data.get("reference") or DEFAULT_REFERENCE
                out = "/tmp/seedvc_web.wav"
                if data.get("backend") == "libra" or data.get("libra"):
                    if data.get("clone"):
                        # Libra 합성 → Seed-VC 음색 변환 (우리 Maya 목소리)
                        clone_text_libra_voice(
                            data["text"], ref, out,
                            voice=data.get("voice", "maya"),
                            lang=data.get("lang"),
                            style=data.get("style"),
                            pace=data.get("pace"),
                            pitch_semitones=float(data.get("pitch", 0)),
                            wrapper=wrapper,
                            steps=int(data.get("steps", 30)),
                            cfg=float(data.get("cfg", 0.7)))
                    else:
                        # Libra-TTS: 참조 음성 없이 pretrained voice("maya")로 합성
                        clone_text_libra(data["text"], out,
                                         voice=data.get("voice", "maya"),
                                         lang=data.get("lang"),
                                         pitch_semitones=float(data.get("pitch", 0)),
                                         style=data.get("style"),
                                         pace=data.get("pace"))
                elif data.get("text"):
                    clone_text(data["text"], ref, out,
                               steps=int(data.get("steps", 30)),
                               cfg=float(data.get("cfg", 0.7)),
                               engine=data.get("engine", "macsay"),
                               voice=data.get("say_voice", "Yuna"),
                               pitch=int(data.get("say_pitch", 0)))
                else:
                    convert(data["source"], ref, out, wrapper=wrapper,
                            steps=int(data.get("steps", 30)),
                            cfg=float(data.get("cfg", 0.7)))
                if data.get("play"):
                    _play(out)
                with open(out, "rb") as f:
                    wav = f.read()
                self.send_response(200)
                self.send_header("Content-Type", "audio/wav")
                self.send_header("Content-Length", str(len(wav)))
                self.end_headers()
                self.wfile.write(wav)
            except Exception as e:  # noqa: BLE001
                self.send_response(500)
                self.end_headers()
                self.wfile.write(str(e).encode())

        def log_message(self, *a):
            pass

    srv = ThreadingHTTPServer(("127.0.0.1", port), H)
    print(f"Seed-VC clone server on http://127.0.0.1:{port}/  (POST JSON)", flush=True)
    srv.serve_forever()


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--source", help="변환할 음성 파일 (내용 제공)")
    ap.add_argument("--text", help="Piper로 합성할 텍스트")
    ap.add_argument("--reference", default=DEFAULT_REFERENCE, help="대상 화자 참조 음성")
    ap.add_argument("--out", default="/tmp/maya_clone.wav")
    ap.add_argument("--steps", type=int, default=30, help="diffusion steps (10~50)")
    ap.add_argument("--cfg", type=float, default=0.7, help="inference CFG rate")
    ap.add_argument("--no-f0", action="store_true", help="f0 조건 비활성(22k 모델)")
    ap.add_argument("--no-auto-f0", action="store_true", help="자동 f0 보정 끔")
    ap.add_argument("--pitch-shift", type=float, default=0.0, help="반음 단위 피치 이동")
    ap.add_argument("--serve", action="store_true")
    ap.add_argument("--port", type=int, default=9091)
    ap.add_argument("--libra", action="store_true",
                    help="Seed-VC 대신 Libra-TTS로 합성 (pretrained voice 사용)")
    ap.add_argument("--libra-clone", action="store_true",
                    help="한 방: Libra 로 내용·억양 합성 → Seed-VC 로 우리 Maya 음색 변환")
    ap.add_argument("--one-shot", action="store_true",
                    help="문장 분할/이어붙이기 없이 전체 텍스트를 한 번에 합성(자연스러운 억양, 긴 텍스트 주의)")
    ap.add_argument("--voice", default="maya", help="Libra pretrained voice (기본 maya)")
    ap.add_argument("--lang", help="언어 강제(ko/en/...). 생략 시 auto")
    ap.add_argument("--style", help="Libra 스타일 (warm, cheerful, ...)")
    ap.add_argument("--pace", choices=["slow", "fast"], help="스타일 속도")
    ap.add_argument("--pitch", type=float, default=0.0,
                    help="반음 단위 피치 이동(내장 maya는 실 Maya보다 약 6반음 낮음 → 6 권장)")
    ap.add_argument("--engine", choices=["macsay", "piper"], default="macsay",
                    help="--text 의 기본 음성 생성기 (기본 macsay: macOS say, 외부 설치 불필요)")
    ap.add_argument("--say-voice", default="Yuna", help="macOS say 한국어 음성 (Yuna 등)")
    ap.add_argument("--say-pitch", type=int, default=0,
                    help="say 음색용 피치(반음). 실 Maya 대비 어조만 올릴 때 사용")
    ap.add_argument("--play", action="store_true", help="생성 후 맥 스피커로 재생(afplay)")
    a = ap.parse_args()

    if a.serve:
        serve(a.port); return
    if a.libra_clone:
        if not a.text:
            ap.error("--libra-clone 에는 --text 가 필요합니다")
        out = clone_text_libra_voice(
            a.text, a.reference, a.out, voice=a.voice, lang=a.lang,
            style=a.style, pace=a.pace, pitch_semitones=a.pitch,
            one_shot=a.one_shot,
            f0=not a.no_f0, steps=a.steps, cfg=a.cfg,
            auto_f0=not a.no_auto_f0, pitch_shift=a.pitch_shift)
        print(out)
        if a.play:
            _play(out)
        return
    if a.libra:
        if not a.text:
            ap.error("--libra 에는 --text 가 필요합니다")
        out = clone_text_libra(a.text, a.out, voice=a.voice, lang=a.lang,
                               style=a.style, pace=a.pace,
                               pitch_semitones=a.pitch)
        print(out)
        if a.play:
            _play(out)
        return
    kw = dict(f0=not a.no_f0, steps=a.steps, cfg=a.cfg,
              auto_f0=not a.no_auto_f0, pitch_shift=a.pitch_shift,
              engine=a.engine, voice=a.say_voice, pitch=a.say_pitch)
    if a.text:
        out = clone_text(a.text, a.reference, a.out, **kw)
    elif a.source:
        kw.pop("engine", None); kw.pop("voice", None)
        out, _ = convert(a.source, a.reference, a.out, **kw)
    else:
        ap.error("--text 또는 --source 중 하나가 필요합니다")
    print(out)
    if a.play:
        _play(out)


if __name__ == "__main__":
    main()
