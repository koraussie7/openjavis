#!/usr/bin/env bash
# OpenJavis — Wi-Fi 설정 (더블클릭용)
#
# 왜 이렇게 만들었는가:
#   - 맥의 터미널(비대화형) 세션에서 osascript 로 연 모달 창은 제어가 안 되고
#     “취소”로 끝나 버렸다. 그래서 **Script Editor 로 저장한 .app** 과 같은 방식으로
#     AppleScript 를 컴파일해 실행하고, 결과는 파일로 주고받는다.
#   - 비밀번호는 hidden 입력으로만 받고 화면/터미널/대화에 남기지 않는다.
#   - AppleScript 는 "선택"과 "입력"만 담당하고, secrets.yaml 작성은 bash 가 한다.
#
# 사용:  bash ~/openjavis/tools/wifi-popup.sh      (Finder 더블클릭과 동일)
#        bash ~/openjavis/tools/wifi-popup.sh --check  # 컴파일만 검사
# 결과:  esp32/secrets.yaml (권한 600)

set -uo pipefail
HERE="$(cd "$(dirname "$0")/.." && pwd)"
OUT="$HERE/.wifi-entry"          # AppleScript 가 쓰는 결과 파일 (gitignore)
APPLESCRIPT="$HERE/.wifi-prompt.applescript"
SECRETS="$HERE/esp32/secrets.yaml"

asq() { printf '%s' "$1" | sed -e 's/\\/\\\\/g' -e 's/"/\\"/g'; }

# 기본 SSID: SSID 선택 로그 → 현재 네트워크
DEF_SSID=""
[ -s "$HERE/.wifi-ssid-choice" ] && DEF_SSID=$(head -1 "$HERE/.wifi-ssid-choice")
if [ -z "$DEF_SSID" ]; then
  CUR=$(/usr/sbin/networksetup -getairportnetwork en0 2>/dev/null | sed -E 's/^Current Wi-Fi Network: //' | head -1)
  case "$CUR" in You\ are\ not*|"") ;; *) DEF_SSID="$CUR" ;; esac
fi
DEF_SSID=$(asq "$DEF_SSID")
OUT_Q=$(asq "$OUT")

# ── AppleScript (UTF-8 원본, 손으로 읽기 쉽게) ─────────────────────────────
#   결과 형식:  SSID \n PASSWORD      또는   "__CANCEL__"
cat > "$APPLESCRIPT" <<APPLESCRIPT
-- OpenJavis Wi-Fi 입력 창 (tools/wifi-popup.sh 가 생성)
try
	display dialog "보드가 접속할 Wi-Fi 이름(SSID)을 입력하세요.

2.4GHz 네트워크를 권장합니다. (ESP32-S3 는 5GHz 미지원)" default answer "${DEF_SSID}" with title "OpenJavis — 1/2 SSID" buttons {"취소", "다음"} default button "다음" with icon note
	set ssidAns to text returned of result

	display dialog "비밀번호를 입력하세요.

입력 내용은 보이지 않습니다. 이 맥북의 esp32/secrets.yaml 에만 저장됩니다." default answer "" with hidden answer with title "OpenJavis — 2/2 비밀번호" buttons {"취소", "저장"} default button "저장" with icon caution
	set pwAns to text returned of result

	set f to open for access POSIX file "${OUT_Q}" with write permission
	set eof f to 0
	write (ssidAns & linefeed & pwAns) to f as «class utf8»
	close access f
on error number -128
	do shell script "printf '%s' '__CANCEL__' > " & quoted form of "${OUT_Q}"
end try
APPLESCRIPT

if [ "${1:-}" = "--check" ]; then
  /usr/bin/osascript -e 'return 1' >/dev/null 2>&1 || { echo "osascript 사용 불가"; exit 1; }
  # 문법 검사: 실행하지 않고 컴파일만 (실행 시 창이 뜨므로 osacompile 로 확인)
  /usr/bin/osacompile -o /tmp/oj-check.scpt "$APPLESCRIPT" && echo "AppleScript 문법 OK"
  exit $?
fi

rm -f "$OUT"
/usr/bin/osascript "$APPLESCRIPT" >/dev/null 2>&1 &
OSA_PID=$!

# 사용자가 창에서 입력을 마칠 때까지 기다린다 (최대 5분)
for _ in $(seq 1 300); do
  [ -s "$OUT" ] && break
  kill -0 "$OSA_PID" 2>/dev/null || break
  sleep 1
done

if [ ! -s "$OUT" ]; then
  /usr/bin/osascript -e 'display alert "결과를 받지 못했습니다" message "창을 닫았거나 입력이 완료되지 않았습니다. 다시 실행해 주세요." as warning' >/dev/null 2>&1
  exit 1
fi

SSID=$(head -1 "$OUT" | sed -E 's/^[[:space:]]+//; s/[[:space:]]+$//')
PW=$(tail -n +2 "$OUT")
rm -f "$OUT" "$APPLESCRIPT"

if [ "$SSID" = "__CANCEL__" ]; then
  /usr/bin/osascript -e 'display dialog "취소했습니다. 아무것도 저장하지 않았습니다." buttons {"확인"} default button 1 with title "OpenJavis"' >/dev/null 2>&1
  exit 0
fi
if [ -z "$SSID" ]; then
  /usr/bin/osascript -e 'display alert "SSID가 비어 있습니다" message "저장하지 않았습니다." as critical' >/dev/null 2>&1
  exit 1
fi

umask 077
{
  echo "# 생성: tools/wifi-popup.sh ($(date '+%Y-%m-%d %H:%M'))"
  echo "# .gitignore 대상, 권한 600"
  printf 'wifi_ssid: "%s"\n' "$(asq "$SSID")"
  printf 'wifi_password: "%s"\n' "$(asq "$PW")"
  echo
  echo 'api_encryption_key: ""'
} > "$SECRETS"
chmod 600 "$SECRETS"
PW_LEN=${#PW}; unset PW

"$OSA" -e '' 2>/dev/null || true
/usr/bin/osascript -e "display dialog \"저장했습니다.

SSID: $(asq "$SSID")
비밀번호: ${PW_LEN}자 (내용은 표시하지 않음)

이제 컴파일·플래시를 진행하세요.\" buttons {\"확인\"} default button 1 with title \"OpenJavis — 저장 완료\" with icon note" >/dev/null 2>&1

echo "저장: $SECRETS (600)"
echo "  SSID: $SSID / 비밀번호: ${PW_LEN}자"
