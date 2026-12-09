#!/bin/bash
set -euo pipefail
APP="$HOME/openjavis/apps/web"
export PATH="/Users/brianyeon/.hermes/profiles/debugger/node/bin:$APP/node_modules/.bin:/usr/local/bin:/opt/homebrew/bin:/usr/bin:/bin"
export WEB_PORT="${WEB_PORT:-3000}"
export AGENT_PORT="${AGENT_PORT:-8787}"
export NEXT_PUBLIC_LIVE_WS_URL="ws://localhost:${AGENT_PORT}"
cd "$APP"
exec "/Users/brianyeon/.local/bin/node" scripts/dev.mjs
