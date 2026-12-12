# WP4.5 — Meetily 음성 모듈 차용 (VAD / 리샘플 / 믹싱)

> 작성 2026-12-12 · owner: **E4** (`ol-voice`) · 상태: 제안(문서화 완료, 구현 미착수)
> 대상 저장소: **Zackriya-Solutions/meetily** (`frontend/src-tauri/src/audio/*`, Rust)
> 라이선스: **MIT** (GitHub license API `spdx_id=MIT` 확인) → 복사·수정 가능, 출처 표기 필수
> 근거: `crates/ol-voice` 현재 구현 실측(engine 597 / vad 189 / dictate 161 / chain 172 / catalog 105 / lib 235 = 1,459 LOC)

---

## 0. 한 줄 결론

Meetily에서 **3개 모듈만** 차용 가치가 있다 — **Silero 신경망 VAD**, **16k 리샘플러**, **mic+system 믹서**.
Tauri/whisper-rs 종속부 전체는 이식하지 않는다(엔진 교체·회귀 위험). 모두 `ol-voice` **옵션 feature**로 격리한다.

---

## 1. 왜 차용하는가 (현재 `ol-voice`의 실제 공백)

| 기능 | 현재 `ol-voice` | 파일/근거 | 문제 |
|---|---|---|---|
| VAD | **에너지 임계값** RMS 0.02 (`VadConfig.energy_threshold`) | `vad.rs` | 소음 환경에서 오탐/누락. 신경망 아님 |
| 리샘플 | **없음** (16k 입력 가정) | — | 48k 마이크/시스템 입력 시 파이프라인 부재 |
| 믹싱 | **없음** (마이크만) | — | 시스템 오디오 동시 캡처 불가 |
| 노이즈억제 | **없음** | — | — |
| 라우드니스 | **없음** | — | — |
| STT/TTS | sherpa(0.6.8, feature `sherpa`) | `engine.rs` | 유지(교체 안 함) |

Meetily 대응 실체(직접 확인한 심볼):

| 필요 | Meetily 위치 | 핵심 심볼 |
|---|---|---|
| Silero VAD | `audio/vad.rs` | `ContinuousVadProcessor`, `process_audio`, `flush`, `VadTransition::{SpeechStart,SpeechEnd}`, `SpeechSegment`, `resample_to_16k`, `extract_speech_16k`, `get_speech_chunks_with_progress` |
| 리샘플 | `audio/vad.rs` 내 `resample_to_16k` (LPF+선형보간) | — (또한 `rubato` 의존도 있음) |
| 믹서 | `audio/ffmpeg_mixer.rs` | `FFmpegAudioMixer`, `push_mic`, `push_system`, `pop_mixed`, `AudioMixer`, `BufferStats`, RMS ducking |
| 노이즈억제 | `audio/audio_processing.rs` | `nnnoiseless::DenoiseState` |
| 라우드니스 | `audio/audio_processing.rs` | `LoudnessNormalizer` (EBU R128, `ebur128`), `TruePeakLimiter`, `normalize_v2` |

---

## 2. 차용 범위 (지금 한다 / 나중 / 안 한다)

### 2.1 지금 (이번 WP) — 의존성 부담 낮은 것부터
| 순위 | 모듈 | 이식 대상 | 신규 의존성 | 리스크 |
|---|---|---|---|---|
| **1** | **리샘플러** | `resample_to_16k` 로직을 `ol-voice/src/resample.rs` 로 | **없음**(순수 f32) | 매우 낮음. 48k→16k 즉효 |
| **2** | **Silero VAD** | `ContinuousVadProcessor` 구조를 `ol-voice/src/vad.rs` 백엔드로 | `silero` (git rev 고정) + `ort` | 중(공급망·ONNX 런타임) |
| **3** | **믹서** | `FFmpegAudioMixer` ducking 로직 → `ol-voice/src/mix.rs` | **없음**(ringbuf는 선택) | 낮음~중 |

### 2.2 나중 (선택, 후속 WP)
- **RNNoise**(`nnnoiseless`), **EBU R128**(`ebur128`) — 음질 보강. 현재 음성 품질 요구가 확정되면.
- `get_speech_chunks_with_progress`의 **진행률/취소** — 파일 업로드 STT(장시간)에 유용.

### 2.3 안 함 (이식 금지)
- **Tauri command 계층**(`recording_commands.rs`, `system_audio_commands.rs`, `stream.rs`, `pipeline.rs`): 데스크톱 앱 전용. openjavis는 서버/단일 바이너리.
- **whisper-rs 엔진 교체**(`whisper_engine.rs`, `transcription/*`): `ol-voice`는 sherpa로 확정(영어 TTS 200 검증). 교체는 회귀 위험 → 금지.
- **모델 다운로더 / SQLite 스키마 / 라이선스 게이트 UI**: 데스크톱 제품 기능.
- **Linux PulseAudio/PipeWire 픽스**: 대상 플랫폼(macOS) 아님.

---

## 3. 의존성 분석

| 크레이트 | Meetily 사용 | openjavis 도입 판단 |
|---|---|---|
| `silero` | `git=emotechlab/silero-rs, rev=26a6460` | ⚠️ **git 의존** — 가능하면 **rev 고정 + vendoring** 또는 fork. 공급망 리스크 |
| `ort` | `2.0.0-rc.10` (`load-dynamic`) | ⚠️ `rc` 버전·`load-dynamic`(런타임 ONNX 로드). sherpa와 **이중 ONNX 런타임** → 바이너리 크기/초기화 증가. feature 뒤로 격리 |
| `rubato` | `0.15` | 리샘플 1순위는 순수함수 이식이라 **불필요**. 고품질 필요 시만 |
| `ringbuf` | `0.4.8` | 믹서 링버퍼에 유용. std로 대체 가능하면 생략 |
| `nnnoiseless` | `0.5` | 후속(2.2) |
| `ebur128` | `0.1` | 후속(2.2) |
| `hound` | (주석 처리, 수동 WAV) | 이미 openjavis 사용 중(유지) |
| `whisper-rs` | `0.13.2` | **도입 안 함** |

**핵심 주의**: `silero`+`ort`를 들이면 openjavis에는 결국 **ONNX 런타임이 둘**(sherpa 내장 + ort)이 될 수 있다.
→ **`silero`/`ort`는 `vad-silero` feature로 격리**하고, 기본 빌드(`default=[]`)는 순수함수 리샘플러/믹서만 포함해 기존 36 테스트·무-네이티브 원칙을 유지한다.

---

## 4. 이식 계획 (단계별, 각 단계 끝은 "테스트 초록")

### WP4.5.0 — 리샘플러 (의존성 0, 먼저)
- `crates/ol-voice/src/resample.rs` 신규: `pub fn resample_linear(samples:&[f32], from:u32, to:u32)->Vec<f32>`.
  - Meetily `resample_to_16k`의 LPF(이동평균, size 1..=5) + 선형보간 로직을 **일반화**(16k 하드코딩 제거).
  - f32↔i16 변환 헬퍼(`pcm_i16_to_f32`, `f32_to_pcm_i16`)도 여기.
- 테스트: 비율(48k→16k 길이=1/3), 무음 유지, 단위임펄스 통과, Nyquist 근처 억제.
- **완료기준**: 의존성 추가 없음, `cargo test -p ol-voice` 증가분 통과.

### WP4.5.1 — Silero VAD (`vad-silero` feature)
- `crates/ol-voice/src/vad.rs`에 **백엔드 트레이트** 추가(기존 에너지 VAD 유지):
  ```rust
  pub trait VadBackend { fn push(&mut self, pcm16:&[i16]) -> Vec<SpeechSegment>; fn flush(&mut self)->Vec<SpeechSegment>; }
  ```
  - 기존 `Vad`(에너지)는 `VadBackend` 구현으로 감싼다(인터페이스 유지, 호출측 변경 최소).
  - `#[cfg(feature="vad-silero")]`로 `SileroVad` 구현: Meetily `ContinuousVadProcessor`(30ms=480@16k 청크, SpeechStart/End, pre/post pad, redemption).
- `Cargo.toml`: `vad-silero = ["dep:silero","dep:ort"]`, 기본엔 미포함.
- 테스트: 합성 음성/무음 오디오에서 세그먼트 분리(Meetily `generate_test_audio_with_speech` 방식 차용).
- **완료기준**: feature on/off 둘 다 초록. `dictate.rs`가 `VadBackend`로 세그먼트 수신.

### WP4.5.2 — 믹서 (의존성 0/최소)
- `crates/ol-voice/src/mix.rs`: `AudioMixer{ mic_ducking, system_ducking, adaptive_ducking }`, `push_mic/push_system/pop_mixed`(Meetily `FFmpegAudioMixer` 로직).
- 시스템 오디오 캡처 자체(CPAL loopback)는 **E2/플랫폼 별도 WP** — 여기선 **믹싱 수학**만.
- 테스트: mic 활성 시 system ducking(0.6) 확인, 무음 시 패스스루, 클리핑 방지.
- **완료기준**: 순수 함수 테스트, 의존성 최소.

### WP4.5.3 (후속, 선택) — RNNoise / EBU R128
- `audio-processing` feature 뒤로. `nnnoiseless`, `ebur128`. 품질 요구 확정 시.

---

## 5. 라이선스 / 저작권 준수

- Meetily = **MIT**. 파일 복사 시 각 이식 파일 상단에:
  ```rust
  // Portions derived from Meetily (https://github.com/Zackriya-Solutions/meetily),
  // Copyright (c) Zackriya Solutions, licensed under MIT.
  ```
- `NOTICE`(또는 `crates/ol-voice/THIRD_PARTY.md`)에 전체 MIT 고지문 + 원본 커밋 해시 기록.
- **차용은 "로직 참고 + 재작성" 우선**, 통파일 복사는 최소화(불필요한 로그/의존성 제거).

---

## 6. 검증 / 게이트

- 기본 빌드(`default`): `cargo test -p ol-voice` 기존 **36 유지**(+리샘플/믹서 증가분).
- feature 빌드: `cargo test -p ol-voice --features vad-silero` 초록(모델 경로 주입 시).
- `cargo check --workspace` exit 0 유지.
- **게이트 무관**: VAD/리샘플/믹서는 오디오 전처리라 `/voice/*` 501 게이트(PENDING_ALLOWED)와 독립.
- 오리진(`~/openjavis`) **읽기 전용**. WORK ROOT `/Users/brianyeon/openjavis_rust/openlive-rs`만 수정.

---

## 7. 리스크

| 리스크 | 영향 | 대응 |
|---|---|---|
| `silero` git 의존 공급망 | 빌드 재현성 | rev `26a6460` 고정 + vendor/fork |
| `ort` rc + `load-dynamic` | 런타임 ONNX 로드 실패 | feature 격리, 부팅 시 명시적 에러 |
| sherpa + ort 이중 ONNX | 바이너리 크기↑ | 기본 빌드 미포함(둘 다 feature) |
| 에너지 VAD와 동작 차이 | 기존 `dictate` 회귀 | 트레이트로 병존, 기본은 기존 유지 |
| 시스템 오디오 캡처 부재 | 믹서 입력 없음 | 믹서는 수학만; 캡처는 별도 WP |

---

## 8. 인계 형식 (E4 보고)

1. `pwd` + 오리진 무수정 확인
2. 변경 파일 + 커밋 해시(자기 소유 `ol-voice`만)
3. `cargo test -p ol-voice`(default) 및 `--features vad-silero` 결과, `cargo check --workspace` exit
4. 차용 파일별 출처 주석·`THIRD_PARTY.md` 반영 확인
