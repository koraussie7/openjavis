#!/bin/bash
# 브리지 실행 래퍼 — 토큰은 파일에서 읽는다(비밀을 plist 에 넣지 않는다).
set -euo pipefail
APP_DIR="${APP_DIR:-$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)}"
RUNTIME="${RUNTIME:-$HOME/.openlive-runtime}"
export BRIDGE_PORT="${BRIDGE_PORT:-8789}"
export BRIDGE_HOST="${BRIDGE_HOST:-127.0.0.1}"
export CU_SOCKET="$RUNTIME/cu.sock"
export CU_TOKEN_FILE="$RUNTIME/helper-token"
# 외부(Bearer) 토큰: runtime 디렉터리의 bridge-token 파일
if [ -z "${BRIDGE_TOKEN:-}" ] && [ -s "$RUNTIME/bridge-token" ]; then
  export BRIDGE_TOKEN="$(cat "$RUNTIME/bridge-token")"
fi
export PATH="/usr/local/bin:/opt/homebrew/bin:/usr/bin:/bin:$HOME/.local/bin"
exec "/Users/brianyeon/.local/bin/node" "$APP_DIR/deploy/openlive-bridge.mjs"
