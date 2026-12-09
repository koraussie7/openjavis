# openjavis.golive.wiki 장애 진단 · 수정 (2026-12-09)

## 증상
- 채팅 "New" 로 대화를 시작하면 `RECONNECTING…` / "Lost the connection to OpenLive. Still trying to reconnect." 가 무한 반복.
- 텍스트 한 턴이 가끔 응답(타이핑 경로)하지만 실시간(voice/live) 연결은 절대 안 됨.

## 소스 위치 (이 사이트의 실제 소스는 jev-interaction-clone-2 가 아님)
| 구성요소 | 경로 |
|---|---|
| 웹(Next.js standalone) | `~/openjavis` (빌드: `~/openjavis/apps/web/.next/standalone/apps/web`) |
| 에이전트(Hono + WS `/live`) | `~/openjavis/services/agent/src/server.ts`, `.../live/ws.ts` |
| 프론트 WS 클라이언트 | `~/openjavis/apps/web/src/lib/live/liveClient.ts` (`liveWsBase()`) |
| HF 모델 프록시 | `~/openjavis/apps/web/src/app/hf/[...path]/route.ts` |
| 터널 앞단 TCP 프록시 | `~/openjavis/deploy/ws-proxy.py` (8008) |
| launchd 등록 | `~/Library/LaunchAgents/com.user.openjavis.{agent,web,wsproxy}.plist` |
| 로그 | `~/Library/Logs/openjavis/{agent,web,wsproxy}.{out,err}.log` |
| Cloudflare Tunnel | `~/.cloudflared/config.yml` : `openjavis.golive.wiki → http://127.0.0.1:8008` |

## 근본 원인
- 에이전트는 `OPENJAVIS_AGENT_SECRET` 이 설정된 상태로 기동(launchd plist).
- `/live` WebSocket 업그레이드는 `services/agent/src/live/ws.ts` 에서
  `x-openjavis-secret` 헤더 **또는** `?token=` 쿼리가 없으면 `401` 로 거절.
- 원래 설계는 Next 가 프록시해서 시크릿을 붙이는 것이었으나, 이 배포는 `deploy/ws-proxy.py`(순수 TCP 프록시)가
  `/live` 를 **시크릿 없이** 그대로 에이전트로 넘기고, `origin` 만 `http://localhost` 로 바꿔버린다.
- 로그 증거: `agent.out.log` → `[agent] /live upgrade rejected — bad or missing secret/token` 무한 반복.
- 부수적으로: 시크릿이 설정돼 있으면 에이전트의 `foreignRequest` 게이트가 적용되지 않으므로 HTTP 쪽은 정상,
  WS 만 실패 → UI 는 "연결됨"처럼 보이다가 끊김.

## 수정
`~/openjavis/deploy/ws-proxy.py` 에서 **WebSocket 업그레이드 요청일 때만** `x-openjavis-secret` 을 주입한다.
시크릿은 plist 에 하드코딩하지 않고 `com.user.openjavis.agent.plist` 의 `EnvironmentVariables` 에서 읽는다
(`OPENLIVE_AGENT_SECRET` 환경변수로 오버라이드 가능).

## 재시작 / 검증
```sh
# 수정 반영
launchctl kickstart -k gui/$(id -u)/com.user.openjavis.wsproxy
# 검증 (200/101 이면 정상)
curl -s -o /dev/null -w '%{http_code}\n' https://openjavis.golive.wiki/api/settings
tail -5 ~/Library/Logs/openjavis/agent.out.log   # 'upgrade accepted' 가 보여야 함
```
