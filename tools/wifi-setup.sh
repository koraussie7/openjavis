#!/usr/bin/env bash
# OpenJavis — Wi-Fi 자격증명 입력 팝업 (macOS)
#
# 왜 팝업인가:
#   secrets.yaml 의 Wi-Fi 비밀번호는 대화/터미널에 남기면 안 된다. 터미널 history·
#   로그·에이전트 대화 어디에도 비밀번호를 출력하지 않고, macOS 기본 대화상자로
#   사용자에게 직접 받아 파일에 쓴 뒤 권한을 600 으로 조인다.
#
# 사용법:
#   bash tools/wifi-setup.sh                  # 팝업 2단계 (SSID → 비밀번호)
#   bash tools/wifi-setup.sh --list           # 맥북이 기억하는 SSID 목록만 출력
#   bash tools/wifi-setup.sh --selftest       # 팝업 없이 파일 쓰기/이스케이프 검증
#
# 결과: esp32/secrets.yaml (wifi_ssid, wifi_password, api_encryption_key)

set -uo pipefail
HERE="$(cd "$(dirname "$0")/.." && pwd)"
SECRETS="$HERE/esp32/secrets.yaml"
OSA=/usr/bin/osascript

# AppleScript 문자열 리터럴에 안전하게 넣기 (역슬래시, 쌍따옴표)
as_escape() { printf '%s' "$1" | sed -e 's/\\/\\\\/g' -e 's/"/\\"/g'; }
# YAML 쌍따옴표 문자열에 안전하게 넣기
yaml_escape() { printf '%s' "$1" | sed -e 's/\\/\\\\/g' -e 's/"/\\"/g'; }

wifi_list() {
  /usr/sbin/networksetup -listpreferredwirelessnetworks en0 2>/dev/null \
    | tail -n +2 | sed -E 's/^[[:space:]]*//' | grep -v '^$' | head -15
}

# ── 파일 쓰기 (팝업과 분리: 검증 가능하게) ───────────────────────────────────
write_secrets() {
  local ssid="$1" pw="$2" out="${3:-$SECRETS}"
  mkdir -p "$(dirname "$out")"
  local old_umask; old_umask=$(umask); umask 077
  cat > "$out" <<YAML
# 생성: tools/wifi-setup.sh ($(date '+%Y-%m-%d %H:%M'))
# .gitignore 에 있어 커밋되지 않는다. 권한 600.
wifi_ssid: "$(yaml_escape "$ssid")"
wifi_password: "$(yaml_escape "$pw")"

# ESPHome API 암호(선택). 비우면 HA 가 암호 없이 접속한다.
api_encryption_key: ""
YAML
  umask "$old_umask"
  chmod 600 "$out"
}

verify_secrets() {
  python3 - "$1" <<'PY'
import sys, os, re
p = sys.argv[1]
s = open(p, encoding='utf-8').read()
def get(k):
    m = re.search(rf'^{k}:\s*"(.*)"\s*$', s, re.M)
    return m.group(1) if m else None
ssid, pw = get('wifi_ssid'), get('wifi_password')
print(f"저장: {p} (권한 {oct(os.stat(p).st_mode & 0o777)})")
print(f"  SSID     : {ssid}  ({len(ssid or '')}자)")
print(f"  비밀번호 : {'설정됨' if pw else '없음'}  ({len(pw or '')}자, 내용은 출력하지 않음)")
if pw is not None and 0 < len(pw) < 8:
    print("  경고: WPA2 최소 길이는 8자입니다.")
PY
}

case "${1:-}" in
  --list)
    echo "맥북이 기억하는 Wi-Fi 네트워크(SSID만):"
    wifi_list | sed 's/^/  - /'
    exit 0
    ;;
  --selftest)
    T=$(mktemp -t oj-selftest.XXXXXX); rm -f "$T"
    write_secrets 'Test "SSID" \ with special' 'p@ss"word\123' "$T"
    verify_secrets "$T"
    echo "--- 파일 내용 (테스트 값, 실제 자격증명 아님) ---"
    cat "$T"
    rm -f "$T"
    exit 0
    ;;
esac

# 팝업을 띄울 수 있는 세션인지 먼저 확인한다.
#   터미널/에이전트 세션에서 osascript 가 GUI 세션에 닿지 못하면 창이 뜨지 않고
#   "실행 중…" 에서 멈춘 것처럼 보인다. 그 경우 실행 방법을 알려준다.
if ! /usr/bin/pgrep -x Finder >/dev/null 2>&1; then
  echo "! GUI 세션(Finder)이 없어 팝업을 띄울 수 없습니다."
  echo "  macOS 화면 세션에서 다음 중 하나를 실행하세요:"
  echo "    open ~/openjavis/\"Wi-Fi 설정.command\"     # 더블클릭과 동일"
  echo "    bash ~/openjavis/tools/wifi-setup.sh"
  exit 2
fi

if [ ! -x "$OSA" ]; then
  echo "! macOS 가 아닙니다. esp32/secrets.example.yaml 을 복사해 직접 채우세요."
  exit 1
fi

# 팝업이 다른 창 뒤에 숨지 않도록 현재 앱을 앞으로 (실패해도 무시)
"$OSA" -e 'tell application "System Events" to set frontmost of first process whose frontmost is true to true' >/dev/null 2>&1 || true

# osascript 를 타임아웃과 함께 실행 (창을 그냥 닫거나 방치하면 종료)
run_osa() {
  local secs="${OSA_TIMEOUT:-180}"
  if command -v gtimeout >/dev/null 2>&1; then gtimeout "$secs" "$OSA"
  elif command -v timeout  >/dev/null 2>&1; then timeout "$secs" "$OSA"
  else "$OSA"; fi
}

CUR_SSID=$(/usr/sbin/networksetup -getairportnetwork en0 2>/dev/null | sed -E 's/^Current Wi-Fi Network: //' | head -1)
case "$CUR_SSID" in You\ are\ not*) CUR_SSID="" ;; esac
# tools/ssid-choose.sh 로 이미 고른 SSID 가 있으면 그것을 기본값으로 쓴다.
[ -z "$CUR_SSID" ] && [ -s "$HERE/.wifi-ssid-choice" ] && CUR_SSID=$(head -1 "$HERE/.wifi-ssid-choice")
case "$CUR_SSID" in
  You\ are\ not*) CUR_SSID="" ;;
esac

# ── 1. SSID ──────────────────────────────────────────────────────────────────
SSID=$(run_osa <<APPLESCRIPT
try
  set ans to text returned of (display dialog "ESP32 보드가 접속할 Wi-Fi 이름(SSID)을 입력하세요." & return & return & "현재 맥북: $(as_escape "${CUR_SSID:-알 수 없음}")" default answer "$(as_escape "$CUR_SSID")" with title "OpenJavis — Wi-Fi 설정 (1/2)" buttons {"취소", "다음"} default button "다음" with icon note)
  return ans
on error number -128
  return "__CANCEL__"
end try
APPLESCRIPT
)

[ "$SSID" = "__CANCEL__" ] && { echo "취소했습니다."; exit 0; }
SSID="$(printf '%s' "$SSID" | sed -E 's/^[[:space:]]+//; s/[[:space:]]+$//')"
if [ -z "$SSID" ]; then
  "$OSA" -e 'display alert "SSID가 비어 있습니다." as critical message "Wi-Fi 이름 없이 진행할 수 없습니다."' >/dev/null 2>&1
  exit 1
fi

# ── 2. 비밀번호 (hidden answer) ──────────────────────────────────────────────
PW_FILE=$(mktemp -t oj-pw.XXXXXX)
trap 'rm -f "$PW_FILE"' EXIT

if ! run_osa <<APPLESCRIPT > "$PW_FILE" 2>/dev/null
try
  set ans to text returned of (display dialog "$(as_escape "$SSID") 의 비밀번호를 입력하세요." & return & return & "비밀번호는 이 맥북의 esp32/secrets.yaml 에만 저장되고, 터미널·대화 기록에는 남지 않습니다." default answer "" with hidden answer with title "OpenJavis — Wi-Fi 설정 (2/2)" buttons {"취소", "저장"} default button "저장" with icon caution)
  return ans
on error number -128
  return "__CANCEL__"
end try
APPLESCRIPT
then
  echo "취소했거나 창을 닫았습니다."; exit 0
fi

PW="$(cat "$PW_FILE")"
[ "$PW" = "__CANCEL__" ] && { echo "취소했습니다."; exit 0; }

write_secrets "$SSID" "$PW"
unset PW
verify_secrets "$SECRETS"
"$OSA" -e "display notification \"Wi-Fi 자격증명이 저장되었습니다\" with title \"OpenJavis — ${SSID}\"" >/dev/null 2>&1 || true

echo
echo "다음 단계:"
echo "  110: esphome compile esp32/waveshare-audio.yaml"
echo "  맥북: esp32/waveshare-audio.yaml 재플래시 → Wi-Fi 접속"
