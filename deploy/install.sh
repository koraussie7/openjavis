#!/usr/bin/env bash
# openlive-rust 배포: 헬퍼 + 브리지 + Caddy vhost. Linux(origin 185.55.240.110) 에서 실행.
set -euo pipefail

APP_DIR="${APP_DIR:-/opt/openjavis-rust}"
RUN_DIR="/run/openjavis-cu"
SOCK="$RUN_DIR/cu.sock"
TOKEN_FILE="$RUN_DIR/token"
BRIDGE_ENV="/etc/openjavis/bridge.env"

say() { printf '\n\033[1m== %s ==\033[0m\n' "$*"; }
need_root() { [ "$(id -u)" -eq 0 ] || { echo "root 로 실행하세요 (sudo)"; exit 1; }; }

need_root

say "1. 디렉터리"
install -d -m 0750 "$RUN_DIR"
install -d -m 0755 /etc/openjavis
install -d -m 0755 "$APP_DIR"

say "2. 바이너리 확인 (cargo build --release 로 만든 것)"
HELPER="$APP_DIR/openlive-cu"
[ -x "$HELPER" ] || { echo "먼저 빌드하세요: cargo build --release --manifest-path native/openlive-cu/Cargo.toml -p openlive-cu-helper && cp .../release/openlive-cu $HELPER"; exit 1; }

say "3. 헬퍼 토큰 생성 (0600, 없으면)"
[ -s "$TOKEN_FILE" ] || { umask 177; head -c 32 /dev/urandom | base64 > "$TOKEN_FILE"; }
chmod 600 "$TOKEN_FILE"

say "4. 브리지 environment (외부 Bearer 토큰)"
if [ ! -s "$BRIDGE_ENV" ]; then
  BRIDGE_TOKEN="$(head -c 32 /dev/urandom | base64 | tr -d '/+=' )"
  cat > "$BRIDGE_ENV" <<ENV
BRIDGE_PORT=8787
BRIDGE_HOST=127.0.0.1
CU_SOCKET=$SOCK
CU_TOKEN_FILE=$TOKEN_FILE
BRIDGE_TOKEN=$BRIDGE_TOKEN
ENV
  chmod 600 "$BRIDGE_ENV"
fi
# 브리지는 토큰 파일에서 헬퍼 토큰을 읽는다(CU_TOKEN_FILE). 정의되어 있어야 한다.
grep -q '^CU_TOKEN_FILE=' "$BRIDGE_ENV" && sed -i "s|^CU_TOKEN_FILE=.*|CU_TOKEN_FILE=$TOKEN_FILE|" "$BRIDGE_ENV" || echo "CU_TOKEN_FILE=$TOKEN_FILE" >> "$BRIDGE_ENV"

say "5. systemd 유닛"
cat > /etc/systemd/system/openlive-cu.service <<UNIT
[Unit]
Description=openlive-cu computer-use helper
After=network.target
[Service]
Type=simple
RuntimeDirectory=openjavis-cu
RuntimeDirectoryMode=0750
ExecStart=$HELPER --socket $SOCK --token-file $TOKEN_FILE
Restart=on-failure
NoNewPrivileges=true
[Install]
WantedBy=multi-user.target
UNIT

cat > /etc/systemd/system/openlive-bridge.service <<UNIT
[Unit]
Description=openlive-cu HTTPS bridge
After=openlive-cu.service
Requires=openlive-cu.service
[Service]
Type=simple
EnvironmentFile=$BRIDGE_ENV
ExecStart=/usr/bin/env node $APP_DIR/deploy/openlive-bridge.mjs
Restart=on-failure
NoNewPrivileges=true
[Install]
WantedBy=multi-user.target
UNIT

systemctl daemon-reload
systemctl enable --now openlive-cu.service openlive-bridge.service

say "6. Caddy vhost"
if command -v caddy >/dev/null; then
  install -m 0644 "$APP_DIR/deploy/Caddyfile" /etc/caddy/openjavis.caddy
  grep -q 'openjavis.caddy' /etc/caddy/Caddyfile 2>/dev/null || echo "import openjavis.caddy" >> /etc/caddy/Caddyfile
  caddy validate --config /etc/caddy/Caddyfile
  systemctl reload caddy
else
  echo "caddy 미설치 — deploy/Caddyfile 을 직접 반영하세요"
fi

say "7. 검증"
sleep 2
echo "--- helper ---"; systemctl --no-pager --lines=3 status openlive-cu.service || true
echo "--- bridge ---"; systemctl --no-pager --lines=3 status openlive-bridge.service || true
echo "--- local health ---"; curl -sS http://127.0.0.1:8787/health || true; echo
echo "--- public health (인증서 발급까지 수 초~수십 초) ---"; curl -sS -m 20 https://openjavis.privseai.com/health || true; echo

say "외부 Bearer 토큰 (클라이언트에 넣을 값)"
grep '^BRIDGE_TOKEN=' "$BRIDGE_ENV"
