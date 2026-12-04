#!/usr/bin/env bash
# SSID 목록만 팝업으로 보여주고 하나 고르게 한다 (비밀번호는 여기서 받지 않는다).
set -uo pipefail
HERE="$(cd "$(dirname "$0")/.." && pwd)"
LOG="$HERE/.wifi-ssid-choice"
LIST=$(/usr/sbin/networksetup -listpreferredwirelessnetworks en0 2>/dev/null | tail -n +2 | sed -E 's/^[[:space:]]*//' | grep -v '^$' | head -20)
if [ -z "$LIST" ]; then
  echo "등록된 Wi-Fi 목록을 읽지 못했습니다." > "$LOG"
  /usr/bin/osascript -e 'display alert "Wi-Fi 목록을 읽지 못했습니다" message "시스템 설정 > Wi-Fi 에서 연결 상태를 확인하세요."' >/dev/null 2>&1
  exit 0
fi
# AppleScript 리스트 리터럴
AS_LIST=$(printf '%s\n' "$LIST" | sed -e 's/\\/\\\\/g' -e 's/"/\\"/g' | sed 's/.*/"&"/' | paste -sd, -)
CHOICE=$(/usr/bin/osascript <<EOF 2>/dev/null
set names to {${AS_LIST}}
set picked to choose from list names with title "OpenJavis — SSID 선택" with prompt "보드가 접속할 Wi-Fi 를 고르세요.\\n목록에 없으면 'Other…' 를 고르고 직접 입력합니다." default items {item 1 of names}
if picked is false then return "__CANCEL__"
return item 1 of picked
EOF
)
case "$CHOICE" in
  ""|"__CANCEL__")
    echo "취소했습니다." > "$LOG" ;;
  *)
    printf '%s\n' "$CHOICE" > "$LOG"
    ;;
esac
