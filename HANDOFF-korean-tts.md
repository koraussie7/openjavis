# HANDOFF — 한국어 TTS / Maya 음성 클론

> 작성일: 2026-12-09 · 대상: `/Users/brianyeon/CodeGPT/openjavis-live`
> 이 문서는 **성공한 것 / 실패한 것 / 남은 선택지**를 구분해서 적습니다.

---

## 1. 요약 (한눈에)

| 항목 | 상태 | 비고 |
|---|---|---|
| Piper 한국어 TTS | ✅ **동작** | `ko_KR-kss-medium`, 22,050 Hz |
| **MeloTTS-KR ONNX (로컬 CPU)** | ✅ **동작** | `gnyong/melotts-kr-onnx` fp16-no-bert, 44.1kHz. torch 불필요(onnxruntime). `tts_engine.py` 기본 ko 베이스(`TTS_KO_ENGINE=auto`) |
| OpenVoice Maya 음색 변환 | ✅ **동작** | `my_target_se.pth` 생성, 스펙트럼 검증 |
| `tts_engine.py` (Melo/Piper + OpenVoice) | ✅ **동작** | `base_engine`/`maya_timbre`/`degraded_reason` 반환. `/synthesize`에 `engine` 필드 지원 |
| **한국어 완전 클론 (GPT-SoVITS)** | ❌ **미완 — mecab ABI 비호환** | §5 참조. **한국어 클론 음성은 한 번도 생성 못 함** |
| **Libra-TTS (`Ekam/Libra-TTS`)** | ✅ **한국어 지원 확인** (`lang="ko"`) | 17개 언어 TTS. **내장 보이스에 `maya` 포함**하지만 **참조음성 클로닝 API는 문서화 안 됨** → Maya 음성은 내장 보이스 사용 가능 |
| **Seed-VC (음성 변환)** | ✅ **동작** | 엔진 바이너리는 설치/실행 가능. 스코어는 낮음(§5.2) |
| OpenLive(`~/openjavis`) 연결 | ⚠️ OpenVoice 경로만 | GPT-SoVITS는 미연결 |

**결론: 지금 나오는 소리는 "한국어 + Maya 음색"이지 "Maya 목소리"가 아닙니다.** (MeloTTS-KR은 Piper를 대체하는 한국어 베이스 TTS일 뿐, Maya 클론이 아님.)

---

## 2. 지금 실제로 되는 것

### 2-1. MeloTTS-KR ONNX (기본 ko 베이스, 로컬 CPU)
```bash
cd ~/CodeGPT/openjavis-live
P=~/.micromamba/envs/cohere-stt/bin/python
# 단독 합성 (torch 불필요, 44.1kHz)
$P server/voice/melotts_kr.py --text "안녕하세요, 마야입니다." --out /tmp/melo.wav
# (선택) BERT prosody 특징 사용: --bert  (kykim/bert-kor-base ONNX, 느리지만 운율 개선)

# tts_engine 경유 (Melo 베이스 + OpenVoice Maya 음색)
echo '{"text":"안녕하세요, 마야입니다.","lang":"ko"}' \
  | TTS_KO_ENGINE=melo $P server/voice/tts_engine.py --engine melo --out /tmp/a.wav
```
- 모델: `vendor/melotts-kr-onnx/melotts_kr_fp16_no_bert.onnx` (+ `bert_kor.onnx`, `melotts_kr_config.json`, `refs/melo/text/*`)
- 출력: 44.1 kHz mono WAV. `tts_engine` 결과에 `base_engine:"melo"`, `maya_timbre`, `degraded_reason` 포함.
- 의존성: `onnxruntime`, `numpy`, `soundfile`, `mecab`(python-mecab-ko), `g2pkk`, `jamo`, `anyascii`, `num2words`, `transformers`(토크나이저/--bert).

### 2-2. Piper 한국어 (대체 베이스)
```bash
echo '{"text":"안녕하세요, 마야입니다.","lang":"ko"}' \
  | PYTHONPATH=server/voice/shims $P server/voice/tts_engine.py --engine piper --out /tmp/a.wav
```
- 모델: `outputs_tts/piper/ko_KR-kss-medium.onnx` (자동 다운로드)
- 출력: 22,050 Hz mono WAV

### 2-3. OpenVoice Maya 음색
```bash
# 1회: Maya 화자 임베딩
PYTHONPATH=server/voice/shims $P server/voice/tts_engine.py \
  --extract-se --reference references/reference_maya.wav \
  --out outputs_tts/my_target_se.pth      # → 2,636 bytes

# 합성 (위 명령과 동일; se 있으면 자동 변환). tts_engine은 shims를 자동으로 sys.path에 넣음.
```
- 체크포인트: `checkpoints_v2/` (125MB, `myshell-ai/OpenVoiceV2`)
- **측정 결과** (4초 한국어):

| | centroid | 저역 0-1k | 2-3k |
|---|---|---|---|
| Maya 참조 | 2037 Hz | 29% | 23% |
| Piper | 1180 Hz | **67%** | 10% |
| 변환 후 | **1843 Hz** | **43%** | **21%** |

→ 음색은 실제로 Maya 쪽으로 이동. **억양·말버릇은 따라오지 않음**(OpenVoice는 음색 변환기).

---

## 3. 이번 세션에서 고친 버그 (재발 방지용 기록)

### 3-1. shim `librosa.load` 가 2D 반환 (근본 버그)
`server/voice/shims/librosa/__init__.py` 의 `load()` 가 `(n, 1)` 을 반환해
OpenVoice가 채널축을 시간으로 오인 → **원본과 무관한 소리**(corr 0.004).
```python
# 잘못: 모노 1채널이면 shape[1] > 1 이 거짓이라 squeeze 안 됨
if mono and audio.shape[1] > 1: audio = audio.mean(axis=1)
# 수정
if mono: audio = audio.mean(axis=1)      # 항상 (n,)
```

### 3-2. `src_se` 를 잘못 넣음
`kr.pth`(OpenVoice 기본 화자)를 넣었으나, **입력 음성(Piper)의 임베딩**이어야 함.
`conv.model.ref_enc(spec.transpose(1,2))` 로 Piper 출력에서 직접 추출하도록 수정.

### 3-3. torch 2.15 vs OpenVoice(torch 2.1 기준) 패딩/STFT 차이
- `commons.convert_pad_shape` → tuple 반환 + `pad_dims()` 헬퍼 추가
- `mel_processing.spectrogram_torch` → `squeeze(-1)` 로 1D 정규화, reflect pad 를 1D에 적용

### 3-4. 잘못된 Piper URL
`ko_KR/kss/low/...` → 실제는 **`medium`**. (API로 확인)

---

## 4. 환경 (재현용)

| 환경 | 용도 | 구성 |
|---|---|---|
| `~/.micromamba/envs/cohere-stt` | **Piper+OpenVoice (동작)** | py3.12, torch 2.15, numpy 1.26.4, librosa(shim), piper-tts |
| `~/.micromamba/envs/gsv` | GPT-SoVITS (실패) | py3.13, torch 2.15, numpy 1.26.4, librosa 0.10.2, numba |

> **Intel Mac 제약**: PyTorch 공식 휠이 x86_64 macOS를 **2.2.2에서 중단**.
> conda-forge `pytorch`(2.15)로 우회함. 이 때문에 numpy/BLAS 조합이 깨지기 쉬움.
> `librosa`는 pip 빌드 실패(llvmlite) → `server/voice/shims/` 로 대체.

---

## 5. ❌ 해결하지 못한 부분 (정확히)

### 5-1. **한국어 클론 합성 미완료** — 차단 지점: `mecab` ABI

GPT-SoVITS의 한국어 경로는 `GPT_SoVITS/text/korean.py` → `g2pk2` → **`mecab`(C 확장)** 필수.

**실패 원문:**
```
ImportError: dlopen(.../_mecab.cpython-313-darwin.so):
  Symbol not found: __ZNKSt3__120__vector_base_commonILb1EE20__throw_length_errorEv
  Referenced from: .../envs/gsv/lib/libmecab.2.dylib
  Expected in:     .../envs/gsv/lib/libc++.1.0.dylib
```

**원인 (측정으로 확인):**
- 이 심볼(`__throw_length_error`)이 **conda libc++(0), conda libc++abi(0), 시스템 libc++.1.dylib(0)** 어디에도 없음
- conda-forge의 `libmecab`이 **현재 macOS SDK의 libc++ ABI와 비호환**
- pip `python-mecab-ko` 휠은 소스 빌드가 필요한데, 이 환경에서 빌드 실패(헤더 없음)

**시도했고 실패한 우회로:**
| 시도 | 결과 |
|---|---|
| `DYLD_LIBRARY_PATH` 로 conda lib 우선 | numpy BLAS 깨짐 / 심볼 여전히 없음 |
| `python-mecab-ko` pip 재설치 | 소스 빌드 실패 |
| `eunjeon` (mecab-ko 번들) | 빌드 실패 |
| `g2pk2(use_konlpy=True)` | 내부적으로 **`konlpy.tag.Mecab`** 요구 → 같은 ABI 문제 |
| `mecab` 심볼릭/복사 alias | 패키지 탐색 실패, `rm -rf` 사고로 `MeCab` 삭제(복구함) |
| `numpy==1.26.4` 재고정 | conda mecab 설치 시 numpy가 2.x로 덮어써짐 (반복 발생) |

> 참고: 이 과정에서 제가 `rm -rf`로 `MeCab` 디렉터리를 삭제하는 실수를 했고, conda로 복구했습니다. 파일 삭제는 하지 말 것.

### 5-2. **GPT-SoVITS 추론 미실행**
- 코드/모델은 준비됨: `vendor/GPT-SoVITS/` (4.6GB), `gsv-v2final-pretrained/`(s1 ckpt + s2G/s2D) 확인
- 실행 스크립트 `~/.gsv-run/ko_clone.py` 작성됨
- **`text/korean.py` import 단계에서 mecab 때문에 중단** → `TTS.run()` 까지 도달 못 함
- 부수 문제: `GPT_SoVITS/text/` 디렉터리가 `numpy.text`를 가려서, numpy를 **먼저 import**해야 함(스크립트에 반영됨)

### 5-3. **OpenLive(`~/openjavis`) 미연결**
- `~/openjavis`의 TTS는 **Piper(ko)만** 연결된 상태
- 이 저장소의 `tts_engine.py`(Piper+OpenVoice)는 아직 이식 안 됨

### 5-4. 음질 한계
- OpenVoice는 **음색 변환기**. Maya의 억양·속도·호흡은 재현 불가
- "Maya와 같은 목소리"를 원하면 **한국어 지원 클론 모델 필수**

---

## 6. 다음 사람이 할 일 (우선순위)

### A. mecab 없이 한국어 클론 (권장, 가장 빠름)
GPT-SoVITS 대신 **한국어를 정식 지원하는 클론 모델**로 교체:

| 모델 | 한국어 | Intel Mac CPU | 비고 |
|---|---|---|---|
| **Libra-TTS** (Ekam) | ✅ `lang="ko"` | ⚠️ 미검증 | 24 kHz, 307M(bfloat16). **내장 보이스 `maya` 있음**. 참조음성 클로닝은 문서 없음 |
| **XTTS-v2** (Coqui) | ✅ 17개 언어 | ⚠️ 시도 필요 | CPML 라이선스(비상업) |
| CosyVoice2 | ✅ | ❌ CUDA 권장 | |
| Fish-Speech | △ | ❌ 느림 | |

> GPT-SoVITS는 **Apple Silicon/Linux에서는 정상 동작**합니다. 이 실패는 **Intel Mac + conda mecab ABI** 조합의 문제입니다.

### B. mecab ABI를 정면 돌파
1. **Apple Silicon 머신**에서 실행 (가장 확실)
2. `mecab-ko` 를 **소스에서 직접 빌드** (Xcode CLI + mecab-ko-dic)
   - conda `libmecab` 대신 `--prefix=$HOME/.local` 로 시스템 libc++에 맞춰 빌드
3. Docker(Linux) 컨테이너에서 GPT-SoVITS 실행 후 HTTP로 호출

### C. 지금 상태로 마무리
- Piper+OpenVoice 결과를 OpenLive에 이식하고, "음색 근사"로 문서화
- 억양까지 원하면 **Piper 화자 fine-tune** (한국어 데이터로 Maya 음성 학습) — 별도 학습 파이프라인 필요

---

## 7. 파일 지도

```
server/voice/tts_engine.py            Piper + OpenVoice (+ /synthesize HTTP)
server/voice/requirements-tts.txt     의존성 (OpenVoice는 PyPI에 없음 → vendor)
server/voice/shims/librosa/           librosa 대체 (load/filters.mel/util)
server/cohere_local.py                (별건) Cohere 로컬 STT
vendor/OpenVoice/                     OpenVoice V2 소스 (torch 2.15 패치 포함)
vendor/GPT-SoVITS/                    GPT-SoVITS 4.6GB (모델 포함, 미실행)
checkpoints_v2/                       OpenVoice V2 체크포인트 125MB
outputs_tts/my_target_se.pth          Maya 화자 임베딩 (2,636 bytes) ✅
outputs_tts/piper/ko_KR-kss-medium.*  Piper 한국어 음성 (63MB)
references/reference_maya.wav         참조 음성 640KB (10초, 32kHz)
~/.gsv-run/ko_clone.py                GPT-SoVITS 실행 스크립트 (mecab에서 중단)
```

### 재현 명령 (동작하는 쪽)
```bash
P=~/.micromamba/envs/cohere-stt/bin/python
cd ~/CodeGPT/openjavis-live

# Maya 임베딩
PYTHONPATH=server/voice/shims $P server/voice/tts_engine.py \
  --extract-se --reference references/reference_maya.wav --out outputs_tts/my_target_se.pth

# 한국어 + Maya 음색
echo '{"text":"안녕하세요, 마야입니다.","lang":"ko"}' \
  | PYTHONPATH=server/voice/shims $P server/voice/tts_engine.py --out /tmp/out.wav
afplay /tmp/out.wav

# HTTP 서버 (adapters.js 가 :9090 을 호출)
PYTHONPATH=server/voice/shims $P server/voice/tts_engine.py --serve --port 9090
```

---

## 8. 정직한 한 줄

**"한국어로 말하는 Maya"는 아직 없다.** 있는 것은 **"한국어(Piper) + Maya 음색(OpenVoice)"** 이고,
**진짜 클론(GPT-SoVITS)은 Intel Mac의 mecab ABI 문제로 실행 전 단계에서 막혀 있다.**

---

## 9. 문서 검사 중 발견한 함정 (2026-12-09) — **반드시 읽을 것**

### 9-1. `converter=False` 는 **성공처럼 보이지만 실패**다
`tts_engine.py` 는 OpenVoice 를 못 읽으면 **Piper 음성만 반환하고 `ok:true`** 를 낸다.
로그에만 `converter=False` 가 남는다.

```
{"ok": true, "bytes": 92716, "lang": "ko"}     ← Maya 음색이 안 들어갔는데도 성공 표시
```

**검증 방법** — 반드시 `Loaded checkpoint` 가 찍히는지 본다:
```bash
... tts_engine.py --out /tmp/x.wav 2>&1 | grep "Loaded checkpoint"
```

### 9-2. 실제로 깨져 있었던 것: conda `libcxx` ABI
`~/.micromamba/envs/cohere-stt/lib/libc++.1.0.dylib` 가 `_ZNKSt3__120__vector_base_commonILb1EE20__throw_length_errorEv`
심볼을 찾지 못해 **torch import 실패** → OpenVoice 조용히 비활성화.

**복구 (실행 확인됨):**
```bash
G=~/.micromamba/envs/gsv/lib
C=~/.micromamba/envs/cohere-stt/lib
cp $G/libc++.1.0.dylib.orig   $C/     # 1.1MB 실제 libc++
cp $G/libc++abi.1.0.dylib     $C/
cp $G/libcxx_compat.dylib     $C/     # 10KB reexport stub (libc++.1.0.dylib 가 요구)

~/.micromamba/envs/cohere-stt/bin/python -c "import torch;print(torch.__version__)"
# → 2.15.0
```
- `libc++.1.0.dylib` 자체는 4,168 bytes **stub** 이 정상이다. `.orig` 와 `libcxx_compat.dylib` 가 **짝**이다.
- `gsv` 환경은 `libcxx` 를 건드리지 않았기 때문에 **정상 사본**을 제공한다.
- **conda 로 `libcxx` 를 다시 설치/제거하지 말 것** — 이 환경에서 torch 가 함께 깨진다.

### 9-3. 환경 표 정정
| 환경 | 실제 구성 | 상태 |
|---|---|---|
| `cohere-stt` | py3.12, **torch 2.15**, numpy 1.26.4, librosa(shim), piper-tts | ✅ 복구 후 정상 |
| `gsv` | py3.13, torch 2.15, numba 0.68.1, librosa 0.10.2 | ✅ (mecab ABI 로 GPT-SoVITS 는 여전히 막힘) |

### 9-4. `Session-remote-desktop-oss.md` 와의 관계
- 이 문제는 **TTS 경로**에만 해당한다. Rust 원격 지원(§1–§10)은 **영향 없음**.

### 9-5. 코드로 막음 (2026-12-09)
`tts_engine.py` 가 이제 **음색 적용 여부를 결과에 명시**한다:

| 출력 | 의미 |
|---|---|
| `"maya_timbre": true`, `"degraded_reason": null` | Maya 음색이 **실제로 들어감** (Loaded checkpoint 확인됨) |
| `"maya_timbre": false`, `"degraded_reason": [...]` | Piper 원본만. 사유 포함 |

실측:
```
정상 : {"ok": true, "maya_timbre": true,  "degraded_reason": null}
실패 : {"ok": true, "maya_timbre": false, "degraded_reason": ["target_se 없음(/tmp/none.pth)"]}
```
`--serve` HTTP 응답에도 같은 필드가 들어간다.
백업: `/tmp/tts_engine.py.bak`
