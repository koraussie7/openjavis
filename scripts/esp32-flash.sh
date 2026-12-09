#!/usr/bin/env bash
# -----------------------------------------------------------------------------
# esp32-flash.sh - build and flash the Lyra ESP32-S3 client from the repo root.
#
# Usage:
#   ./scripts/esp32-flash.sh                 # build + flash + open serial monitor
#   ./scripts/esp32-flash.sh build           # build only
#   ./scripts/esp32-flash.sh monitor         # serial monitor only (115200)
#   PORT=/dev/cu.usbmodem14201 ./scripts/esp32-flash.sh
#
# Requires PlatformIO Core (`brew install platformio` or `pipx install platformio`).
# Edit firmware/esp32/include/config.h for WiFi / server / persona before flashing.
# -----------------------------------------------------------------------------
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
FW="$ROOT/firmware/esp32"
ACTION="${1:-flash}"
CONFIG="$FW/include/config.h"

if ! command -v pio >/dev/null 2>&1 && ! command -v platformio >/dev/null 2>&1; then
  echo "ERROR: PlatformIO not found. Install with one of:" >&2
  echo "  brew install platformio" >&2
  echo "  pipx install platformio" >&2
  exit 1
fi
PIO="$(command -v pio || command -v platformio)"

# Warn loudly if config.h is still the template.
if /usr/bin/grep -q 'YOUR_WIFI_SSID' "$CONFIG"; then
  echo "WARN: firmware/esp32/include/config.h still has the template WiFi values." >&2
  echo "      Edit WIFI_SSID / WIFI_PASSWORD / SERVER_HOST / PERSONA_ID first." >&2
  if [[ "$ACTION" != "build" ]]; then
    printf "Continue anyway? [y/N] "
    read -r ans
    [[ "$ans" == "y" || "$ans" == "Y" ]] || exit 1
  fi
fi

cd "$FW"
case "$ACTION" in
  build)
    "$PIO" run
    ;;
  flash)
    "$PIO" run -t upload ${PORT:+--upload-port "$PORT"}
    "$PIO" device monitor
    ;;
  monitor)
    "$PIO" device monitor ${PORT:+--port "$PORT"}
    ;;
  clean)
    "$PIO" run -t clean
    ;;
  *)
    echo "Unknown action '$ACTION' (use build|flash|monitor|clean)" >&2
    exit 1
    ;;
esac
