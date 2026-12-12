# system audio 캡처 (macOS)

스피커로 나가는 소리를 마이크 없이 받는다. 회의·영상의 **상대방 목소리**를 잡는 용도.

## 왜 별도 프로세스인가

macOS 13+ 는 **ScreenCaptureKit** 만 루프백을 허용한다. `avfoundation`(ffmpeg)도
PortAudio/CoreAudio 도 **입력 장치로 스피커를 노출하지 않는다**(실측 확인).

Rust 바인딩(`objc2`, `screencapturekit-rs`) 대신 얇은 Swift 헬퍼를 쓰는 이유:

1. macOS 버전별 API 차이가 커서 Rust 바인딩 유지보수가 어렵다
2. **TCC(화면 기록) 권한이 헬퍼에만** 걸린다 — 서버 본체는 권한을 요구하지 않아
   launchd 헤드리스 운영이 가능하다

## 빌드

```bash
cd crates/ol-voice/src/capture
swiftc -O sck_capture.swift -o sck_capture
# 결과 바이너리를 ol-server 옆에 두거나 OPENLIVE_SCK_HELPER 로 지정
```

## 권한 (필수)

시스템 설정 → 개인정보 보호 및 보안 → **화면 기록** 에 헬퍼(또는 터미널)를 추가한다.
권한이 없으면 `SCShareableContent` 가 `no_display` 로 실패한다.

## 프로토콜

| 방향 | 내용 |
|---|---|
| stdout | **raw PCM f32 LE**, 계속 흐름 |
| stderr | 한 줄 JSON 상태: `{"event":"started","sampleRate":16000,"channels":1}` |

## 실측 (2026-12-12)

```
afplay 로 소리 재생 중 3초 캡처:
  samples=47365  rms=0.0212  peak=0.1749  → REAL AUDIO
```

`excludesCurrentProcessAudio = true` 이므로 **우리가 재생한 TTS 는 캡처되지 않는다**
(자기 목소리를 다시 먹는 피드백 방지).

## 실패 모드 (조용한 무음 금지)

| 상황 | 결과 |
|---|---|
| 화면 기록 권한 없음 | `Failed("no_display…")` — 첫 stderr 줄에서 감지 |
| 헬퍼 없음 | `HelperMissing` |
| 다른 OS | `Unsupported` |
| 시작됐으나 소리 없음 | 호출측이 `rms` 로 판단(모듈은 0 프레임을 정상으로 보지 않음) |
