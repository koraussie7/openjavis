# openjavis.privseai.com — 현재 서비스 구성 (2026-12-09)

## 결론
`https://openjavis.privseai.com` 은 **OpenLive 원래 UI**(`~/openjavis/apps/web`)를 서빙한다.

| 항목 | 값 |
|---|---|
| DNS | `openjavis` CNAME → `41356255-....cfargotunnel.com` (Proxied) |
| Tunnel | `gig-marketplace` (launchd `com.user.cloudflared.golive`) |
| Route | `openjavis.privseai.com → 127.0.0.1:3000` |
| App | `apps/web` Next.js dev 서버 — launchd `com.openlive.web` |
| 공개 상태 | **GET / → 200** (브라우저로 채팅/플로우/받아쓰기/보이스 탭 확인) |

## 화면 구성 (원래 UI)
- **채팅** — AI 음성 통화, 기록
- **플로우** — 자동화
- **받아쓰기** — 받아쓰기 정리
- **보이스** — 음성 엔진(VAD/STT/TTS)
- 설정: 일반 · 모드 · 플로우 · 받아쓰기 · 모델 · 에이전트 · 기능 · 메모리 · 음성

## 은퇴시킨 것
- `service/` (로그인·기기 등록·버튼 제어 관리자 도구, `com.openlive.service`, :8791)
  → **제품이 아니라 개발용 도구**였음. 앱 UI 는 원래 OpenLive UI 를 쓴다.
  코드는 `service/` 에 남겨두되 **launchd 에서 내리고 터널에서 제거**했다.

## Rust 모듈의 위치
`native/openlive-cu` 는 **컴퓨터 제어 에이전트**(사용자 Mac 로컬). 웹 UI 서빙 대상이 아니다.
OpenLive 설정의 "에이전트 설치/로그인" 흐름에서 사용한다.

## launchd
| Label | 역할 |
|---|---|
| `com.openlive.web` | Next.js 앱(:3000) |
| `com.user.cloudflared.golive` | Cloudflare Tunnel |
| `com.openlive.cu` / `com.openlive.bridge` | Rust 헬퍼/브리지(로컬, 터널 라우트 없음) |

## 알아둘 점
- 터널 `config.yml` 변경은 **실행 중 터널 재시작** 후에만 반영된다.
- launchd 에는 `PATH` 가 없다 → node 절대경로 + node 디렉터리를 PATH 에 넣어야 `next` 가 동작.
- 첫 요청은 Next 컴파일로 30~60초 걸릴 수 있다(일시 502 가능).
- OpenLive UI 는 **에이전트 백엔드 `ws://localhost:8787`** 을 기대한다(현재 미실행 → 채팅 기능은 제한).
