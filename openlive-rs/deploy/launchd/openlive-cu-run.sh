#!/bin/bash
# openlive-cu 헬퍼를 매 기동마다 새 토큰으로 실행한다.
# 이유: 헬퍼는 시작 시 --token-file 을 읽고 **삭제**하므로, 고정 파일을 재사용할 수 없다.
# 이 래퍼가 토큰을 만들고, 브리지가 읽을 수 있게 별도 파일(.bridge-token)에 둔다.
set -euo pipefail
APP_DIR="${APP_DIR:-$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)}"
RUNTIME="${RUNTIME:-$HOME/.openlive-runtime}"
BIN="$APP_DIR/native/openlive-cu/target/debug/openlive-cu"
SOCK="$RUNTIME/cu.sock"
TOKEN="$RUNTIME/token"
BRIDGE_TOKEN="$RUNTIME/helper-token"

mkdir -p "$RUNTIME"; chmod 700 "$RUNTIME"
umask 077
NEW="$(head -c 24 /dev/urandom | base64 | tr -d '\n')"
printf '%s' "$NEW" > "$BRIDGE_TOKEN"; chmod 600 "$BRIDGE_TOKEN"
printf '%s' "$NEW" > "$TOKEN"; chmod 600 "$TOKEN"

rm -f "$SOCK"
exec "$BIN" --socket "$SOCK" --token-file "$TOKEN"
