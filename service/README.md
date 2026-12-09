# openjavis 서비스 (B안) — 다중 사용자 구조

여러 사용자가 각자 자기 Mac 을 제어할 수 있는 **서비스 구조**. 개인용 단일 터널 방식을 대체한다.

## 구조

```
브라우저 ──(세션 쿠키)──> service/server.js  ──(WS)──> 사용자 각자의 Mac
                                                          service/agent.mjs
                                                             └─ openlive-cu
```

- 사용자마다 **자기 Mac** 에 `agent.mjs` 를 실행한다.
- 에이전트는 서비스로 **아웃바운드 WebSocket** 을 열어둔다 → **NAT/방화벽/터널 불필요**.
- 사용자 격리: 로그인 세션의 `userId` → 기기 `ownerId` 를 **모든 요청에서 검증**. 남의 기기 ID 로 호출하면 **404**.

## 실행

```bash
cd service
npm install                 # ws
PORT=8791 node server.js    # 서비스(웹 UI + API)
```

브라우저: `http://127.0.0.1:8791/`

## 기기 등록 (사용자 Mac)

1. UI 에서 **"새 기기 등록 코드"** → 8자리 코드(10분 유효)
2. 그 Mac 에서:
```bash
node service/agent.mjs --pair ABCD1234 --name "Brian's Mac" --service http://<서버>:8791
```
3. 이후 재연결:
```bash
node service/agent.mjs --service http://<서버>:8791
```
기기 토큰은 `~/.openjavis/device.json` (0600) 에만 저장된다.

## 계정·기기·토큰

| 항목 | 저장 | 비고 |
|---|---|---|
| 사용자 | `service/data.json` (0600) | scrypt 해시, 평문 비밀번호 없음 |
| 세션 | 서버 메모리+파일 | HttpOnly 쿠키 `oj_session`, 30일 |
| 페어링 코드 | 10분·1회용 | 8 hex |
| **기기 토큰** | 기기마다 별도 | **공유 토큰 없음** (기존 단일 `BRIDGE_TOKEN` 문제 해결) |

## API

| Method | Path | 인증 |
|---|---|---|
| POST | `/api/signup` · `/api/login` | — |
| POST | `/api/logout` | 세션 |
| GET | `/api/me` | 세션 |
| POST | `/api/pair-code` | 세션 |
| GET | `/api/devices` | 세션 (자기 기기만) |
| DELETE | `/api/devices/{id}` | 세션 |
| POST | `/api/devices/{id}/cu` | 세션 + **소유권 검증** |
| POST | `/api/agent/pair` | 페어링 코드 |
| GET | `/api/agent/me` | 기기 토큰 |
| WS | `/agent?token=…` | 기기 토큰 |

## 검증 결과 (2026-12-09)

| 검사 | 결과 |
|---|---|
| 가입 → 세션 → `/api/me` | ✅ |
| 페어링 코드 → 기기 등록 → WS 온라인 | ✅ |
| UI 로그인 → 기기 선택 → **앱 목록 조회** | ✅ 실제 데이터(`OpenLive`, `Code`, …) |
| **다른 계정이 남의 기기 호출** | ✅ **404** (격리 확인) |
| 웹 UI 렌더(로그인/기기/제어) | ✅ 브라우저 확인 |

## 구현 중 발견한 함정

1. **8790 포트 선점** — 다른 앱이 이미 사용 중 → 8791 로 회피
2. **`/api/me` 401 이 HTML 을 가림** — 401 을 API 경로에만 적용하고 정적 UI 는 항상 제공
3. **헬퍼 소켓 충돌** — launchd 브리지와 같은 `cu.sock` 를 쓰면 응답이 뒤바뀜 → 에이전트는 `~/.openjavis/runtime` **자기 전용**
4. **헬퍼 토큰 소비** — 파일을 읽고 삭제하므로 에이전트가 **메모리에 보관**

## 운영으로 가려면 남은 것

- TLS/도메인(현재 로컬 HTTP), HTTPS 반영 시 쿠키 `Secure` 자동
- 기기 토큰 **회전/폐기** UI, 감사 로그
- 비밀번호 재설정·이메일 인증
- rate limiting, CSRF 토큰
- 대규모 시 SQLite/Postgres 로 교체(`store.js` 인터페이스 유지)
