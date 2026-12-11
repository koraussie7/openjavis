# OpenLive Rust 교체 현황과 Node(:8787) 의존성 분석

> 검증일 2026-12-10 · 실제 빌드/실행/테스트 기반

## 1. Rust 로 구현된 범위 (검증됨)

| 항목 | 근거 |
|---|---|
| Tauri 백엔드 `openlive-desktop` v0.3.0 | `cargo build` ✅ 3.5s, 35MB 바이너리 |
| **18 IPC 커맨드** | `main.rs` `generate_handler!` 실측 (문서 "11"은 오기 → 수정됨) |
| 컴퓨터 제어 | `input.rs` → `openlive_cu_core::Backend` 위임 (스텁 아님) |
| 화면/창 캡처 | `capture.rs` `capture_screen` / `list_windows` |
| 창 제어/앱 | `window.rs` focus / list_apps |
| 셸 유틸 | `shell.rs` win_close/min/zoom/fullscreen, get_environment, notify |
| 실행 검증 | 앱이 **GUI 프로세스 `OpenLive` 로 등록**, 로그 오류 0 |
| 테스트 | `cargo test --lib` ✅ **7 passed** (2026-12-10 추가) |

## 2. Node(:8787) 의존 지점 — 정확히 1개 계약

Rust 는 **AI 두뇌를 직접 구현하지 않는다.** `bridge/agent.rs` 가 :

```
ws://127.0.0.1:8787/live?device=1&chat=<id>&token=<secret>
   보냄: {t:"user_text", text, frames, lang, turn, ...}
   받음: say / text / text_delta / turn_end
```

Node 쪽 대응(`services/agent/src/live/ws.ts`) 과 **일치 확인**:

| 계약 | Rust | Node |
|---|---|---|
| 경로 | `/live` | `url.pathname === "/live"` ✅ |
| 인증 | `?token=` | `?token=` 또는 `x-openlive-secret` ✅ (secretMatch) |
| 데스크톱 표시 | `device=1` | `device=1` → ol-input 사용 ✅ |
| 오리진 게이트 | 로컬 | `loopbackOrigin` / 403 ✅ |
| 메시지 | `user_text` | `case "user_text"` ✅ |

## 3. Rust 로 옮기려면 실제로 필요한 것 (규모)

| 영역 | 파일 | 줄 수 | 난이도 |
|---|---|---|---|
| 라이브 세션 프로토콜 | `live/session.ts` | ~330+ | 중 |
| 턴 실행/이벤트 | `turn.ts` | 88 | 중 |
| **ACP 에이전트**(codex/claude 프로세스) | `agents/acp-agent.ts` | 1,039 | **높음** |
| 에이전트 슈퍼바이저 | `agents/supervisor.ts` | — | 높음 |
| 음성 엔진(VAD/STT/TTS) | `voice/*` | **~2,900** | **매우 높음** |
| 플로우 런타임 | `live/flow-ws.ts` | — | 중 |
| 전체 | `services/agent/src` | **~7,954+** | — |

**결론**: 채팅/음성까지 Rust 로 옮기면 **약 8,000줄 규모 포팅** + ACP 에이전트 프로세스 관리 + 오디오 파이프라인 재구현이 필요하다.
현재의 **"Rust 셸 + Node 지능"** 조합은 성능 이득이 제한적이지만, **위험 없이 동작**한다.

## 4. 권고 선택지

| 안 | 내용 | 비용 |
|---|---|---|
| **A. 현 구조 유지** (권장) | Rust 셸/제어 + Node 지능. Node 를 `sidecar` 로 번들 | 낮음 |
| B. 점진 이식 | 음성 → Rust(이미 `openlive-cu` 인프라 활용), ACP 는 마지막 | 중 |
| C. 완전 이식 | 위 전체 포팅 | 높음, 수주 |

**A 를 먼저 안정화**(Node sidecar 자동 기동·종료, 포트 고정)하는 것을 권한다.
