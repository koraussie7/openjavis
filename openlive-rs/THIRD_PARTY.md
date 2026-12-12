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
| (예정) `crates/ol-voice/src/vad_silero.rs` | 동일 파일의 Silero VAD 통합 | WP4.5.1 |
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
