# 서드파티 코드 출처

이 저장소는 MIT 라이선스다. 아래는 외부 프로젝트에서 **로직을 이식**한 부분이며,
해당 파일 상단에 출처 주석을 남긴다. 의존성(크레이트)은 `Cargo.toml` 로 관리하므로 여기 적지 않는다.

## Meetily — MIT

- 업스트림: https://github.com/Zackriya-Solutions/meetily
- 라이선스: MIT (GitHub API `spdx_id: MIT` 확인, 2026-12-12)
- Copyright (c) Zackriya Solutions

| 우리 파일 | 원본 | 성격 |
|---|---|---|
| `crates/ol-voice/src/resample.rs` | `frontend/src-tauri/src/audio/vad.rs` 의 `resample_to_16k` | **로직 이식 + 일반화**(16k 하드코딩 제거, 업샘플 경로 분리, 길이 반올림 보정, 경계 클램프) |
| `crates/ol-voice/src/vad_silero.rs` | 동일 파일의 Silero VAD 통합 | WP4.5.1 — **`ort` 대신 sherpa 내장 `silero_vad` 사용** |

### Silero VAD 모델

- 저장소: https://huggingface.co/istupakov/silero-vad-onnx
- 파일: `silero_vad_16k_op15.onnx` (약 1.2MB, MIT)
- **저장소에 커밋하지 않는다.** 운영자가 내려받아 `SHERPA_VAD_MODEL` 로 경로를 준다.

채택 근거(sherpa-rs 0.6.8 `silero_vad.rs` 가 요구하는 입출력과 실측 일치):

```
opset 15
input   [batch, sequence=512]
state   [2, batch, 128]
sr      []
output  [batch, 1]        (음성 확률)
stateN  [2, batch, 128]
```

HuggingFace 의 다른 silero 배포본은 대개 **opset 17/19** 이거나 **v5(512+64 컨텍스트)** 형식이라
sherpa-rs 와 맞지 않는다. `*_op15` 변형이 유일하게 호환된다.

실측 검증(2026-12-12): 실제 음성(WAV) 프레임 25개 중 14개 검출, 무음 0/31, 440Hz 사인파 대부분 거부.
| (예정) `crates/ol-voice/src/mixer.rs` | `frontend/src-tauri/src/audio/*` 의 mic+system 믹서(ducking) | WP4.5.2 |

### 이식 규칙

1. 파일 최상단에 위 출처 헤더를 **반드시** 남긴다(삭제 금지).
2. 원본과 동작이 달라진 곳은 헤더에 **왜** 그렇게 했는지 적는다.
   (예: 업샘플에 저역통과를 걸지 않는 이유)
3. 원본의 버그처럼 보이는 것은 **테스트로 고정**한다. 조용히 고치지 않는다.
4. 의존성은 **feature 로 격리**한다. 기본 빌드(`default = []`)는 순수 함수만 포함해야 하며,
   네이티브 라이브러리(`onnxruntime`, `silero`)를 요구하지 않는다.

## 금지 (PLAN § adopt-meetily)

- Tauri 계층(Rust↔WebView IPC, 커맨드 등록) 이식 — 우리는 HTTP/WebSocket 서버다.
- `whisper-rs` 엔진 교체 — STT 는 sherpa/ort 경로를 유지한다(별도 스파이크 결론).
