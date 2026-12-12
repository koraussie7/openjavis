#!/usr/bin/env bash
# 연결된 ESP32 보드/포트/백업 상태 확인 (읽기 전용, 플래시 하지 않음)
set -uo pipefail
PORT="${1:-/dev/cu.usbmodem14201}"
BACKUP="$HOME/esp-backups/waveshare-audio-original-16MB.bin"
ESPHOME="${ESPHOME:-$HOME/.esphome-venv/bin/esphome}"

echo "== USB 장치"
ioreg -p IOUSB -l 2>/dev/null \
  | grep -E '"(USB Product Name|USB Vendor Name|USB Serial Number|idVendor|idProduct)"' \
  | paste - - - 2>/dev/null | head -5

echo
echo "== 시리얼 포트"
ls -l /dev/cu.usbmodem* 2>/dev/null || echo "  (usbmodem 포트 없음 — 케이블/보드 확인)"

echo
echo "== 원본 펌웨어 백업"
if [ -f "$BACKUP" ]; then
  echo "  OK $BACKUP ($(stat -f%z "$BACKUP") bytes)"
else
  echo "  !! 백업 없음: $BACKUP"
  echo "     플래시 전에 원본을 받아두세요 (esptool read_flash 0 0x1000000)"
fi

echo
echo "== ESPHome"
"$ESPHOME" version 2>&1 | tail -1

echo
echo "== config 검사 (플래시 없음)"
cd "$(dirname "$0")/.." || exit 1
"$ESPHOME" config esp32/waveshare-audio.yaml 2>&1 | tail -3
