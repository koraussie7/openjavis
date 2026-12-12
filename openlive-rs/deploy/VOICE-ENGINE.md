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
