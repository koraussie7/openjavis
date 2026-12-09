#!/usr/bin/env bash
# -----------------------------------------------------------------------------
# setup_dd_tunnel.sh - register Cloudflare tunnel "dd" as a macOS LaunchAgent.
#
# Usage:
#   ./setup_dd_tunnel.sh '<TUNNEL_TOKEN>'
#   ./setup_dd_tunnel.sh          # then paste the token when prompted
#
# What this does, in order:
#   1. Sanity-check the environment (macOS, brew, cloudflared binary, agent dir).
#   2. Acquire the tunnel token (from $1 or stdin, input is hidden).
#   3. Install cloudflared via brew if it isn't on PATH.
#   4. Render com.user.cloudflared.dd.plist into ~/Library/LaunchAgents
#      with the token in an EnvironmentVariables dict.
#   5. launchctl unload + load the agent so it picks up the new token.
#   6. Wait up to 30 s for "Registered tunnel connection" and report status.
#
# Idempotent: running it again rewrites the plist and reloads the agent.
# No sudo required - LaunchAgent runs under your user, not root.
# -----------------------------------------------------------------------------

set -euo pipefail

LABEL='com.user.cloudflared.dd'
PLIST_PATH="$HOME/Library/LaunchAgents/${LABEL}.plist"
LOG_DIR="$HOME/Library/Logs/cloudflared"
CLOUDFLARED_BIN="$(command -v cloudflared || true)"

# ---- 1. preflight ------------------------------------------------------------
if [[ "$(uname -s)" != "Darwin" ]]; then
  echo "ERROR: this script only runs on macOS (uses launchctl / LaunchAgent)." >&2
  exit 1
fi

mkdir -p "$HOME/Library/LaunchAgents" "$LOG_DIR"
chmod 700 "$HOME/Library/LaunchAgents" || true

if [[ -z "$CLOUDFLARED_BIN" ]]; then
  echo "cloudflared not found - installing via Homebrew..."
  if ! command -v brew >/dev/null 2>&1; then
    echo "ERROR: brew is not installed. Install Homebrew first: https://brew.sh" >&2
    exit 1
  fi
  brew install cloudflared
  CLOUDFLARED_BIN="$(command -v cloudflared || true)"
fi
if [[ -z "$CLOUDFLARED_BIN" ]]; then
  echo "ERROR: cloudflared still not on PATH after install." >&2
  exit 1
fi
echo "cloudflared: $CLOUDFLARED_BIN ($("$CLOUDFLARED_BIN" --version 2>&1 || true))"

# ---- 2. acquire the token ----------------------------------------------------
TOKEN="${1:-}"
if [[ -z "$TOKEN" ]]; then
  printf "Paste your tunnel token (starts with eyJhIjoi...): "
  read -rs TOKEN
  echo
fi
if [[ -z "$TOKEN" ]]; then
  echo "ERROR: empty token." >&2
  exit 1
fi
if [[ "$TOKEN" != eyJ* ]]; then
  echo "WARN: token doesn't start with eyJ - looks wrong, but continuing." >&2
fi

# ---- 3. render the plist (token injected here, then immediately chmod 600) --
TMP_PLIST="$(mktemp -t cloudflared-dd.plist.XXXXXX)"
chmod 600 "$TMP_PLIST"

# Build the plist with literal placeholders, then sed-substitute the
# real values. This avoids the heredoc accidentally splitting the
# ${TOKEN} / ${LABEL} variable references on multi-byte characters.
cat > "$TMP_PLIST" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN"
  "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>__LABEL__</string>
  <key>ProgramArguments</key>
  <array>
    <string>__CLOUDFLARED__</string>
    <string>--no-autoupdate</string>
    <string>tunnel</string>
    <string>run</string>
  </array>
  <key>EnvironmentVariables</key>
  <dict>
    <key>TUNNEL_TOKEN</key><string>__TOKEN__</string>
    <key>HOME</key><string>__HOME__</string>
  </dict>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key><true/>
  <key>StandardOutPath</key><string>__LOGDIR__/dd.out.log</string>
  <key>StandardErrorPath</key><string>__LOGDIR__/dd.err.log</string>
  <key>WorkingDirectory</key><string>__HOME__</string>
</dict>
</plist>
PLIST

# Substitute placeholders. Use a unique delimiter to avoid clashing with
# any path content. All four values are under our control, so this is safe.
/usr/bin/sed -i '' \
  -e "s|__LABEL__|${LABEL}|g" \
  -e "s|__CLOUDFLARED__|${CLOUDFLARED_BIN}|g" \
  -e "s|__TOKEN__|${TOKEN}|g" \
  -e "s|__HOME__|${HOME}|g" \
  -e "s|__LOGDIR__|${LOG_DIR}|g" \
  "$TMP_PLIST"

# Verify the substitution actually replaced everything - fail loudly otherwise.
if /usr/bin/grep -q '__TOKEN__\|__LABEL__\|__CLOUDFLARED__\|__HOME__\|__LOGDIR__' "$TMP_PLIST"; then
  echo "ERROR: plist still contains unsubstituted placeholders." >&2
  exit 1
fi

# Redact the on-disk copy too - plist is world-readable by default.
mv "$TMP_PLIST" "$PLIST_PATH"
chmod 600 "$PLIST_PATH"
echo "plist: $PLIST_PATH (mode 600)"

# ---- 4. reload the agent -----------------------------------------------------
if launchctl list | grep -q "$LABEL"; then
  echo "unloading previous instance of $LABEL..."
  launchctl unload "$PLIST_PATH" 2>/dev/null || true
fi
echo "loading $LABEL..."
launchctl load -w "$PLIST_PATH"

# ---- 5. wait for connection --------------------------------------------------
echo "waiting for tunnel to register (up to 30 s)..."
PID=""
for i in $(seq 1 30); do
  PID="$(launchctl list | awk -v lbl="$LABEL" '$3==lbl {print $1}')"
  if [[ -n "$PID" && "$PID" != "-" ]]; then
    echo "launchctl PID: $PID"
    break
  fi
  sleep 1
done

if [[ -z "$PID" || "$PID" == "-" ]]; then
  echo "WARN: launchctl did not surface a PID. Tail the log:"
  echo "  tail -f '$LOG_DIR/dd.err.log'"
  exit 2
fi

if /usr/bin/grep -qE "Registered tunnel connection|Connection.*registered" \
     "$LOG_DIR/dd.out.log" "$LOG_DIR/dd.err.log" 2>/dev/null; then
  echo "OK: tunnel registered with Cloudflare."
else
  echo "WARN: agent is running (pid $PID) but no 'Registered tunnel connection' line yet."
  echo "Give it a few more seconds, then:"
  echo "  tail -f '$LOG_DIR/dd.out.log' '$LOG_DIR/dd.err.log'"
  exit 3
fi

echo
echo "Done. Next step from this repo:"
echo "  python3 runner/setup.py connect"
