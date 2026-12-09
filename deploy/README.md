# openjavis.privseai.com 에 openlive-cu 연결

## 왜 이 구조인가

`openlive-cu` 는 **로컬 유닉스 소켓 + NDJSON + 0600 토큰**만 말하는 데스크톱 헬퍼다.
HTTP 가 없고, **한 번에 owner 하나**만 받으며 owner 가 끊기면 종료한다.
그래서 도메인에 바로 붙일 수 없고, 얇은 **브리지**가 필요하다.

```
클라이언트 --HTTPS--> Caddy(185.55.240.110) --HTTP 127.0.0.1:8787--> openlive-bridge
                                                                        |
                                                              Unix socket(NDJSON)
                                                                        v
                                                                 openlive-cu
```

## 2026-12-09 실측 상태

| 확인 | 결과 |
|---|---|
| `https://openjavis.privseai.com` | **525** (Cloudflare SSL handshake failed) |
| origin `http://185.55.240.110/` (Host 헤더) | 200, `Server: Caddy`, 본문 **"Site Not Configured"** |
| origin `:443` | TLS 인증서 없음 (`SSL alert 80`) |
| 형제 도메인 `maya.privseai.com` | 200 (정상) |

→ **origin Caddy 에 이 vhost/인증서가 없어서** 525. `deploy/Caddyfile` 을 넣으면 Caddy 가 인증서를 자동 발급한다.

## 구성 파일

| 파일 | 역할 |
|---|---|
| `openlive-bridge.mjs` | 헬퍼 단일 연결을 유지하며 `/health`, `POST /cu` 를 제공. Bearer 토큰 검증 |
| `Caddyfile` | `openjavis.privseai.com` → `/health`,`/cu`=브리지, 나머지=웹앱(:8433) |
| `install.sh` | 헬퍼·브리지 systemd 등록, 토큰 생성, Caddy 반영, 검증 |

## 설치 (origin 서버에서)

```bash
# 1) 릴리스 빌드
cargo build --release --manifest-path native/openlive-cu/Cargo.toml -p openlive-cu-helper
sudo install -m 0755 native/openlive-cu/target/release/openlive-cu /opt/openjavis-rust/openlive-cu

# 2) 배포 파일 배치 후 설치
sudo APP_DIR=/opt/openjavis-rust bash deploy/install.sh
```

`install.sh` 가 출력하는 `BRIDGE_TOKEN` 값을 클라이언트에 넣는다.

## API

```bash
# 상태 (인증 불필요)
curl -s https://openjavis.privseai.com/health

# 컴퓨터 제어 (Bearer)
curl -s -X POST https://openjavis.privseai.com/cu \
  -H "Authorization: Bearer $BRIDGE_TOKEN" \
  -H 'content-type: application/json' \
  -d '{"method":"listWindows","params":{}}'
```

허용 메서드: `handshake permissions requestPermission listApps listWindows getAppState
click performSecondaryAction setValue typeText pasteText pressKey hotkey scroll move mouseDown mouseUp drag`

## 로컬 검증 (2026-12-09, macOS)

실제 바이너리로 브리지 경유 호출 성공:

```
GET /health        -> {"ok":true,"helper":{"pid":...,"platform":"macos","protocol":1,"ready":true,"version":"0.1.0"}}
POST /cu (무토큰)   -> 401
POST /cu listWindows -> {"ok":true,"result":{"windows":[{"appName":"Code",...}]}}
POST /cu listApps    -> {"ok":true,"result":{"apps":[{"name":"Code",...},...]}}
POST /cu nope        -> {"error":"unknown_method"}
helper alive        -> true   (연결 재사용 시 헬퍼가 죽지 않음)
```

## 보안

- 브리지는 **127.0.0.1 에만** 바인딩. 외부 직접 노출 금지.
- `BRIDGE_TOKEN` 없으면 **로컬 전용 모드**(인증 생략). 운영에서는 반드시 설정.
- 헬퍼 토큰은 브리지가 파일에서 읽거나(수동) systemd 가 `CU_TOKEN` 으로 주입. **응답에 절대 싣지 않음**.
- macOS 헬퍼는 접근성/화면기록 권한이 필요하다(`permissions` 로 확인).
