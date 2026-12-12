#!/bin/bash
# openjavis 서비스(웹 UI + API) 상시 실행
set -euo pipefail
APP_DIR="${APP_DIR:-$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)}"
export PATH="/usr/local/bin:/opt/homebrew/bin:/usr/bin:/bin"
export PORT="${PORT:-8791}"
export HOST="127.0.0.1"
export DATA_FILE="${DATA_FILE:-$HOME/.openjavis/service-data.json}"
cd "$APP_DIR/service"
exec "/Users/brianyeon/.local/bin/node" server.js
