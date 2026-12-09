# 도메인 연결 — Cloudflare Tunnel (권장)

`openlive-cu` 는 macOS 접근성 API 를 쓰는 **데스크톱 헬퍼**다. 서버(185.55.240.110)에는
GUI 세션도 Rust 툴체인도 없어서 **서버에서 실행할 수 없다.** 따라서 헬퍼는 Mac 에서 돌리고,
Cloudflare Tunnel 로 `*.privseai.com` 뒤에 노출한다.

## 검증된 경로 (2026-12-09, 실제 공인 HTTPS)

```
GET https://openlive.golive.wiki/health
  -> {"ok":true,"helper":{"platform":"macos","protocol":1,"ready":true}}
POST /cu (no token) -> 401
POST /cu (Bearer)   -> {"ok":true,"result":{"windows":[{"appName":"Code",...}]}}
```

```
브라우저 --HTTPS--> Cloudflare --tunnel--> Mac:8789 openlive-bridge --unix socket--> openlive-cu
```

## 구성

| 구성 | 값 |
|---|---|
| Tunnel | `gig-marketplace` `41356255-4b71-4cb0-89f2-789964b95374` |
| 설정 | `~/.cloudflared/config.yml`, 서비스 `com.user.cloudflared` (launchd) |
| Bridge | `127.0.0.1:8789` — **8787 은 Maya 백엔드가 사용하므로 쓰지 않는다** |
| 헬퍼 바이너리 | `native/openlive-cu/target/debug/openlive-cu` |

### config.yml ingress (추가분)

```yaml
  - hostname: openlive.golive.wiki      # 검증용
    service: http://127.0.0.1:8789
  - hostname: openjavis.privseai.com    # 목표
    service: http://127.0.0.1:8789
```

## 시작 / 중지 (Mac)

```bash
# 브리지 (헬퍼 토큰은 환경변수로 — 헬퍼는 토큰 파일을 읽고 삭제한다)
CU=$(head -c 24 /dev/urandom | base64 | tr -d '\n'); printf '%s' "$CU" > /tmp/cu-token; chmod 600 /tmp/cu-token
native/openlive-cu/target/debug/openlive-cu --socket /tmp/cu.sock --token-file /tmp/cu-token &
BRIDGE_PORT=8789 CU_SOCKET=/tmp/cu.sock CU_TOKEN="$CU" BRIDGE_TOKEN=<token> node deploy/openlive-bridge.mjs &

# 터널은 launchd 서비스가 관리한다 (직접 띄우지 말 것 — 설정을 선점해 충돌한다)
launchctl kickstart -k gui/$(id -u)/com.user.cloudflared   # 이름은 launchctl list 로 확인
```

> ⚠️ `cloudflared tunnel --config ~/.cloudflared/config.yml run <id>` 를 **수동으로 띄우면**
> launchd 서비스와 같은 터널을 선점해서 다른 hostname 이 **530** 이 된다. 수동 실행 금지.

## `openjavis.privseai.com` 을 켜는 마지막 단계

이 도메인은 **다른 zone(`privseai.com`)** 이고, 현재 DNS 가 프록시 A레코드(185.55.240.110)라
Cloudflare 가 origin Caddy 로 TLS 핸드셰이크하려다 **525**. 이 토큰은 `golive.wiki` zone 권한만
있어서 제가 바꿀 수 없다. Cloudflare 대시보드에서 **1분**:

1. DNS → `privseai.com` → `openjavis` 레코드 **편집**
2. 타입 `CNAME`, 대상 `41356255-4b71-4cb0-89f2-789964b95374.cfargotunnel.com`, 프록시 **ON**
3. `node deploy/verify.mjs https://openjavis.privseai.com <BRIDGE_TOKEN>` → 7/7 이면 완료

## 네트워크 기준선 (2026-12-09 실측)

| 구간 | 값 |
|---|---|
| 110 서버 회선 | down 631 Mbps / up 210 Mbps / TTFB 84 ms |
| Mac↔110 경로 | RTT 276–356 ms, 처리량 **~9.4 Mbps** (물리 경로 문제, Tailscale 탓 아님) |

→ 명령·`/health` 는 충분, **화면 스크린샷 스트리밍은 부적합**(축소/저품질 필요).

---

# ✅ 완료 상태 (2026-12-09)

**`https://openjavis.privseai.com` 실제 동작 확인** — 7/7 검증 통과.

```
PASS  TLS ok + /health reachable            — 200
PASS  /health reports helper ready          — protocol=1, ready=true, platform=macos
PASS  no-token request rejected (401)       — 401
PASS  listWindows returns data              — windows=1
PASS  listApps returns data                 — apps=10
PASS  unknown method rejected               — 400
PASS  second call works (connection reuse)  — 200
```

재현: `node deploy/verify.mjs https://openjavis.privseai.com "$(cat ~/.openlive-runtime/bridge-token)"`

## 실제 연결 경로

```
https://openjavis.privseai.com
  → Cloudflare (프록시)
  → Tunnel "gig-marketplace" (41356255-4b71-4cb0-89f2-789964b95374)
  → Mac 127.0.0.1:8789 openlive-bridge (Bearer)
  → unix socket ~/.openlive-runtime/cu.sock
  → openlive-cu (Rust, macOS)
```

DNS: `openjavis` A레코드 삭제 → `CNAME 41356255-....cfargotunnel.com` (Proxied).
`~/.cloudflared/config.yml` 에 `openjavis.privseai.com → 127.0.0.1:8789` 라우트.

## 상시 구동 (launchd) — 등록됨

| Label | 실행 | 로그 |
|---|---|---|
| `com.openlive.cu` | `deploy/launchd/openlive-cu-run.sh` | `~/.openlive-runtime/cu.out.log` / `.err.log` |
| `com.openlive.bridge` | `deploy/launchd/openlive-bridge-run.sh` | `~/.openlive-runtime/bridge.out.log` / `.err.log` |

```bash
launchctl list | grep com.openlive          # 상태
launchctl kickstart -k gui/$(id -u)/com.openlive.bridge   # 재시작
launchctl unload ~/Library/LaunchAgents/com.openlive.bridge.plist  # 중지
```

**설계 포인트**
- 헬퍼는 시작 시 `--token-file` 을 읽고 **삭제**한다 → 래퍼가 **매 기동마다 새 토큰 생성**.
- 브리지는 `~/.openlive-runtime/helper-token`(0600)을 읽어 헬퍼 인증에 사용.
- launchd 환경에는 `PATH` 가 없어 `env node` 가 **exit 127** → 래퍼가 **node 절대경로** 사용.

## 토큰

| 토큰 | 위치 | 권한 |
|---|---|---|
| 외부 Bearer (`BRIDGE_TOKEN`) | `~/.openlive-runtime/bridge-token` | 0600 |
| 헬퍼 내부 토큰 | `~/.openlive-runtime/helper-token` (매 기동 재생성) | 0600 |

- 테스트 토큰 `ojtest123` 은 **폐기됨**(구 토큰 요청 → 401 확인).
- 로그·plist·git 에 토큰을 넣지 않는다.
- 재발급: `head -c 32 /dev/urandom | base64 | tr -d '\n/+=' | cut -c1-40 > ~/.openlive-runtime/bridge-token && chmod 600 ~/.openlive-runtime/bridge-token && launchctl kickstart -k gui/$(id -u)/com.openlive.bridge`

## 운영 제약

- 브리지·헬퍼는 **Mac 프로세스**다 → Mac 잠자기/종료 시 502/503.
- macOS **접근성/화면 기록 권한** 필요(`{"method":"permissions"}` 로 확인).
- 네트워크: Mac↔서버 ~9.4 Mbps → 명령엔 충분, **화면 스트리밍은 부적합**.
