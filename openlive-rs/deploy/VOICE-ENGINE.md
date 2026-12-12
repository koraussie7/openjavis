# 음성 엔진 실연동 (WP4.4) — 빌드·환경·검증

`/voice/tts` · `/voice/stt` 가 **501 → 200** 이 되려면 sherpa 백엔드가 필요하다.

## 빌드

```bash
cargo build -p ol-server --release --features ol-voice/sherpa
```

`--features sherpa` 없이 빌드하면 두 라우트는 **항상 501**(`reason=engine_unimplemented`) 이다.
이건 의도된 안전장치다 — 빈 오디오/빈 자막을 200 으로 내보내면 사용자에게
"정상 응답인데 소리가 없다"로 보이는 최악의 실패가 되기 때문이다.

## 런타임 라이브러리 (macOS)

sherpa-rs 는 `libonnxruntime` 을 동적으로 찾는다. 바이너리가 죽으면:

```bash
DYLD_LIBRARY_PATH=$PWD/target/release ./ol-server
```

(빌드 산출물 디렉터리에 `libonnxruntime.*.dylib` 가 있다. 배포 시 `install_name_tool` 또는
`LC_RPATH` 로 고정하는 것이 정석 — WP2.4 에서 launchd 설정과 함께 처리.)

## 환경변수

| 변수 | 필수 | 설명 |
|---|---|---|
| `SHERPA_TTS_MODEL` | TTS 시 | piper/VITS `.onnx` 경로 |
| `SHERPA_TTS_TOKENS` | TTS 시 | 토큰 사전 `tokens.txt` |
| `SHERPA_TTS_DATA_DIR` | espeak 모델 | `espeak-ng-data/` 디렉터리 |
| `SHERPA_STT_ENCODER` | STT 시 | ASR encoder `.onnx` |

### 검증된 조합 (실측)

```
SHERPA_TTS_MODEL=.../piper-en_US-lessac-medium-int8/en_US-lessac-medium.onnx
SHERPA_TTS_TOKENS=.../tokens.txt
SHERPA_TTS_DATA_DIR=.../espeak-ng-data
→ POST /voice/tts {"text":"Hello world"} → 200, 22050Hz mono, 0.78s, RMS 3575
```

### 알려진 비호환

- `melo_web/piper-plus.onnx` (한국어): sherpa 의 VITS 로더가 **메타데이터 부족으로 abort** 한다.
  한국어 TTS 가 필요하면 sherpa 공식 배포 모델을 쓰거나 E4 의 ort 백엔드를 사용해야 한다.
  (`issues/spike-sherpa-vs-ort.md` 참조)

## 응답 계약

| 상황 | 상태 | 본문 |
|---|---|---|
| 합성 성공 | **200** | `audio/wav` + `x-voice-engine: <engine>` |
| 엔진 없음 | 501 | `{error:not_implemented, reason:no_engine, owner:E4}` |
| feature 미빌드 | 501 | `{... reason:engine_unimplemented}` |
| 모델 로드 실패 | 503 | `{error:engine_load_failed, owner:E4, detail}` |

STT 성공 시: `200` + `{"text": "..."}` + `x-voice-engine`.
STT 입력은 **raw PCM(16kHz mono s16le)** 또는 WAV — E4 가 `RIFF` 시그니처로 판별한다.

## 검증 명령

```bash
# TTS (모델 있음 → 200)
curl -s -o out.wav -w '%{http_code} %{content_type}\n' \
  -X POST localhost:8899/voice/tts -d '{"text":"Hello world"}' -H 'content-type: application/json'

# STT (모델 없음 → 501 no_engine)
curl -s -X POST "localhost:8899/voice/stt?engine=nemotron-en-160ms-int8" \
  --data-binary @sample.raw
```

## VAD (Silero) — WP4.5.1

음성 구간 검출을 에너지 임계값 대신 **Silero VAD** 로 할 수 있다. 선택 사항이며,
모델이 없으면 **자동으로 에너지 VAD 로 폴백**한다(기능 정지 없음).

```bash
# 1) 모델 (약 1.2MB, MIT) — 저장소에 커밋하지 않는다
curl -L -o /opt/openlive/silero_vad_16k_op15.onnx \
  https://huggingface.co/istupakov/silero-vad-onnx/resolve/main/silero_vad_16k_op15.onnx

# 2) 빌드 (sherpa 내장 silero_vad 사용 — ort 추가 없음)
cargo build -p ol-server --release --features ol-voice/vad-silero

# 3) 실행
SHERPA_VAD_MODEL=/opt/openlive/silero_vad_16k_op15.onnx \
DYLD_LIBRARY_PATH=$PWD/target/release ./ol-server
```

| 변수 | 기본 | 설명 |
|---|---|---|
| `SHERPA_VAD_MODEL` | (없음) | 없으면 에너지 VAD 폴백 |
| `SHERPA_VAD_THRESHOLD` | 0.5 | 음성 확률 임계값 |

**모델 선택 주의:** 반드시 **opset 15** 변형을 써야 한다. sherpa-rs 는
`input/state/sr → output/stateN` 형태를 하드코딩하며, HuggingFace 의 최신 배포본
(opset 17/19, v5 컨텍스트)은 로드되지 않는다.

## system audio 캡처 (WP4.5.2 선행)

마이크는 내 목소리만 잡는다. 회의 상대방 목소리를 받으려면 system audio 가 필요하다.

```bash
# 1) Swift 헬퍼 빌드 (macOS 13+ 전용)
cd crates/ol-voice/src/capture && swiftc -O sck_capture.swift -o sck_capture
cp sck_capture /opt/openlive/bin/

# 2) 권한: 시스템 설정 > 개인정보 보호 > 화면 기록 에 추가

# 3) 실행
OPENLIVE_SCK_HELPER=/opt/openlive/bin/sck_capture ./ol-server
```

| OS | 상태 |
|---|---|
| macOS 13+ | **실측 검증** (peak 0.1749) |
| Linux (PipeWire) | 미구현 — `Unsupported` |
| Windows (WASAPI) | 미구현 — `Unsupported` |

자세한 내용: `crates/ol-voice/src/capture/README.md`

## 한국어 TTS (piper-plus, ort) — WP4.5.x

한국어 모델 `piper-plus.onnx` 는 **sherpa 로 로드할 수 없다**(5입력: input/input_lengths/
scales/**sid**/**res**, 출력에 durations 추가). sherpa 의 VitsTts 는 3입력 표준만 넣고
`sid` 를 feed 에 포함하지 않아 C++ 레벨 abort 가 난다. → `ort` 백엔드를 쓴다.

```bash
# 1) 모델 (이미 있으면 생략) — 설정 json 이 모델 옆에 있어야 한다
#    ~/openjavis/melo_web/piper-plus.onnx
#    ~/openjavis/melo_web/piper-plus.onnx.json

# 2) 빌드
cargo build -p ol-server --release --features ol-voice/ort-tts

# 3) 실행 — ORT 는 sherpa 가 쓰는 dylib 을 공유한다
PIPER_KO_MODEL=/opt/openlive/piper-plus.onnx \
DYLD_LIBRARY_PATH=$PWD/target/release ./ol-server
```

| 변수 | 기본 | 설명 |
|---|---|---|
| `PIPER_KO_MODEL` | (없음) | 한국어 모델 경로. 없으면 비활성 |
| `PIPER_KO_CONFIG` | `<model>.json` | 설정 파일 |
| `ORT_DYLIB_PATH` | 자동 탐색 | `libonnxruntime` 경로. sherpa 산출물과 공유 |

### 주의: ORT Environment 는 프로세스당 하나

`ort` 는 `"only one environment is allowed per process"` 다. `VoiceEngine` 은 요청마다
생성되므로 매번 세션을 만들면 **두 번째 요청부터 초기화가 실패**한다(실측).
그래서 세션을 `OnceLock` 으로 전역 캐시한다 — 이 코드는 그렇게 되어 있다.

### 실측 (2026-12-12)

```
POST /voice/tts {"text":"안녕하세요"}             -> 200, 22050Hz, 50432 bytes (0.57s)
POST /voice/tts {"text":"안녕하세요 반갑습니다"}   -> 200, 22050Hz, 81152 bytes (0.92s)
POST /voice/tts {"text":"오늘 날씨가 정말 좋네요"} -> 200, 22050Hz, 80128 bytes (0.91s)
```

텍스트 길이에 비례해 오디오가 길어진다 = 실제 합성.

### 전처리 (espeak 불필요)

`sid`=0, `res`=0벡터(34), `scales`=[noise,length,noise_w].
한글은 **NFD 분해**로 자모(U+1100 대)로 만든 뒤 `phoneme_id_map` 으로 id 화한다.
맵 키가 자모이기 때문이다. 예: `안녕하세요` → [1,15,23,47,6,29,63,22,23,13,28,15,35,2]
(원본 `piper_ko_server.mjs` 와 동일 — 테스트로 고정)

## sherpa-onnx 버전과 dylib 캐시 (중요)

`chobits-sherpa-rs-sys` 는 `download-binaries` 로 플랫폼별 dylib 을
`~/Library/Caches/sherpa-rs/<target>/<hash>/` 에 받는다. **버전이 다르면 디렉터리가 다르다.**

### 함정

빌드 도구는 링커가 원하는 이름(`libsherpa-onnx-c-api.dylib`)을 `target/debug/` 에서 찾는다.
그런데 캐시 버전을 올려도 **이전 dylib 이 `target/debug/` 에 남아 있으면** 그것이 먼저 로드된다.

증상: SIGSEGV (exit 139), 또는 C++ abort, 혹은 "지원하지 않는 model_type" 오류.
0.6.8 -> 0.7.0 전환 시 실제로 이 문제로 한참 막혔다.

### 해결

```bash
# 1) 원하는 버전의 dylib 경로 찾기
ls -d ~/Library/Caches/sherpa-rs/*/*/sherpa-onnx-v1.11.5-*/lib

# 2) target 디렉터리로 복사(덮어쓰기)
cp <위 경로>/libsherpa-onnx-c-api.dylib target/debug/
cp <위 경로>/libonnxruntime*.dylib      target/debug/

# 3) 확인 — 지원 모델 문자열이 보여야 한다
strings target/debug/libsherpa-onnx-c-api.dylib | grep -c nemo_transducer
```

CI/배포 이미지에서는 **`cargo clean` 후 빌드**하는 편이 안전하다.

## 한국어 STT (zipformer-korean) — 실측 검증

whisper-tiny 는 한국어를 거의 인식하지 못했다(실측). 한국어 전용 모델로 교체:

**모델:** `sherpa-onnx-zipformer-korean-2024-06-24` (105MB)

```bash
curl -L -o ko.tar.bz2 \
  https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-zipformer-korean-2024-06-24.tar.bz2
tar xjf ko.tar.bz2
```

```bash
D=/opt/openlive/sherpa-onnx-zipformer-korean-2024-06-24
SHERPA_STT_ENCODER=$D/encoder-epoch-99-avg-1.int8.onnx \
SHERPA_STT_DECODER=$D/decoder-epoch-99-avg-1.int8.onnx \
SHERPA_STT_JOINER=$D/joiner-epoch-99-avg-1.onnx \
SHERPA_STT_TOKENS=$D/tokens.txt \
SHERPA_STT_BPE_VOCAB=$D/bpe.model \
DYLD_LIBRARY_PATH=$PWD/target/release ./ol-server
```

| 변수 | 설명 |
|---|---|
| `SHERPA_STT_JOINER` | **있으면 Transducer 모드** (한국어 zipformer) |
| `SHERPA_STT_ENCODER/DECODER/TOKENS` | 필수 |
| `SHERPA_STT_BPE_VOCAB` | `bpe.model` — 모델링 단위가 bpe 일 때 |
| `SHERPA_STT_MODELING_UNIT` | 기본 `bpe` |

Joiner 가 없으면 whisper 로 폴백한다(다국어).

### 실측 (2026-12-12, 서버 경유)

| 입력 | 정답 | Rust |
|---|---|---|
| 0.wav | 그는 괜찮은 척하려고 애쓰는 것 같았다. | **일치** |
| 1.wav | 지하철에서 다리를 벌리고 앉지 마라. | **일치** |
| 2.wav | …자기 아이를 다른 집 아이와 비교하는 것이다. | "다른 지 아이" (1자 오차) |
| 3.wav | 주민등록증을 보여 주시겠어요? | "보여주시겠어요?" (띄어쓰기) |

4문장 중 3개 완벽, 1개 1글자 오차 — 실용 수준.

### 하지 않은 것: Nemotron 3.5

`Nemotron 3.5 Streaming`(28개 언어)은 sherpa-onnx 1.11.5 에서도 구동 불가
(`bpe_vocab` 요구, 배포본에 파일 없음). 자세한 기록은 `issues/spike-nemotron-35.md`.
한국어는 위 zipformer 가 더 확실하다.

## 원격 TTS 백엔드 (GPU 서버) — 한국어 음성 복제

한국어 복제 모델(CosyVoice3, Chatterbox, MOSS)은 **CUDA 전제**다. 이 Mac(Intel x86_64)은
PyTorch 2.3+ 가 wheel 을 제공하지 않아 로컬 실행이 불가능하다.
→ GPU 머신(Windows RTX 3060)을 사이드카로 두고 HTTP 로 호출한다.

### 설정

```bash
REMOTE_TTS_URL=http://192.168.0.10:8004 \
REMOTE_TTS_TOKEN=<서버와 동일한 토큰> \
DYLD_LIBRARY_PATH=$PWD/target/release ./ol-server
```

| 변수 | 필수 | 설명 |
|---|---|---|
| `REMOTE_TTS_URL` | ✅ | 없으면 원격 비활성(로컬만) |
| `REMOTE_TTS_TOKEN` | 권장 | `Authorization: Bearer` |
| `REMOTE_TTS_TIMEOUT_MS` | | 기본 30000 |

### 계약 (Windows 서버가 구현할 것)

```
GET  /health                  -> {"ok":true,"sample_rate":24000,"cuda":true}
POST /v1/audio/speech         multipart/form-data
        text, prompt_text?, prompt_audio?(wav), language?
     -> 200 audio/wav  또는  raw f32 + x-sample-rate
```

### 폴백 정책 (중요)

| 원격 결과 | 동작 |
|---|---|
| 200 | 그대로 사용 (`x-voice-engine: remote-gpu`) |
| 연결 실패 / 5xx / 타임아웃 | **로컬 엔진으로 폴백**, stderr 로그 |
| 401/403 | **502 반환** — 토큰 오류를 숨기지 않는다 |
| 잘못된 응답 | **502 반환** — 형식 문제는 재시도 무의미 |

폴백은 **대화가 멈추지 않게** 하기 위한 것이며, 조용히 다른 목소리로 대체하지 않는다.

### 사용

```bash
curl -X POST localhost:8899/voice/tts \
  -H 'content-type: application/json' \
  -d '{"text":"안녕하세요","promptText":"등록된 샘플 문장","language":"ko"}' \
  -o out.f32
# 응답: octet-stream, x-sample-rate, x-encoding: float32
```

음성 **프로필 등록**(`POST /voice/profile`)은 후속 작업이다. 지금은 서버 기본 화자 또는
`promptText` 만 전달한다.

## ngrok 으로 원격 GPU 연결 (Tailscale 없이)

AnyDesk 등으로 Tailscale 설치가 막힌 환경에서, ngrok 무료 터널로 GPU 서버에 붙는 방법.

### 1. Windows: 서버 실행 + 터널

```powershell
conda activate cosyvoice
$env:COSY_TOKEN="<긴 임의 문자열>"
python server.py                     # :8004

# 다른 창
ngrok http 8004
#  Forwarding  https://abcd-1234.ngrok-free.app -> http://localhost:8004
```

### 2. Mac: 주소만 바꾼다

```bash
REMOTE_TTS_URL=https://abcd-1234.ngrok-free.app \
REMOTE_TTS_TOKEN=<위 COSY_TOKEN> \
DYLD_LIBRARY_PATH=$PWD/target/release ./ol-server
```

**코드 수정 불필요** — `remote_tts` 는 표준 HTTP multipart 를 쓴다.

### 3. interstitial 경고 (구현 완료)

ngrok 무료 터널은 브라우저에 경고 페이지를 띄운다. API 클라이언트가 이걸 받으면
**HTML 을 오디오로 파싱**하려다 실패한다. `remote_client` 는 다음 헤더를 **항상** 보낸다:

```
ngrok-skip-browser-warning: true
```

일반 서버는 무시하므로 무해하다. 실측: 헤더 없으면 HTML, 있으면 정상 오디오.

### 무료 플랜 한계 (실측 계산)

| 항목 | 무료 |
|---|---|
| 대역폭 | **1 GB/월** |
| HTTP 요청 | 20,000/월 |
| 도메인 | 재시작마다 **변경** |
| 1초 오디오(24kHz 16-bit) | 48 KB |
| **대화 1회(왕복 10초+10초)** | **~1 MB** |
| → 월 가능 대화 | **약 1,000회** |

개발·테스트에는 충분하다. 실사용은 도메인 변경과 대역폭 때문에 불편하다.

### 주의

- **공개 터널이다.** `COSY_TOKEN` 없이 열지 마라(사용자 목소리가 오간다).
- ngrok 계정에 **Basic Auth** 를 추가로 걸면 이중 보호가 된다.
- 도메인이 바뀌면 `REMOTE_TTS_URL` 을 수정하고 서버를 재시작해야 한다.
- 더 안정적인 대안: **SSH 포트포워딩**(`ssh -N -L 8004:localhost:8004 <host>`).
  방화벽·터널·대역폭 제한이 모두 없고, `REMOTE_TTS_URL=http://127.0.0.1:8004` 로 끝난다.
