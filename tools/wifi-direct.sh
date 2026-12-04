#!/usr/bin/env bash
# OpenJavis — Wi-Fi 자격증명 직접 입력 (터미널 프롬프트, 팝업 없음)
#
# 팝업이 안 뜨는 환경(비대화형/원격 세션)에서 쓰는 방법.
# **본인 터미널 창에서 직접 실행**해야 한다. (에이전트가 대신 실행하면 입력을 받을 수 없다)
#
# 사용:
#   bash ~/openjavis/tools/wifi-direct.sh
#   bash ~/openjavis/tools/wifi-direct.sh "3903.A2"      # SSID 를 인자로 주면 비밀번호만 입력
#
# 특징:
#   - 비밀번호는 `read -s` 로 받는다 → 화면에 찍히지 않고, 셸 history 에도 남지 않는다.
#   - 입력 직후 길이를 보여주고 확인을 한 번 더 받는다 (오타로 11자가 되는 문제 방지).
#   - 저장 위치 esp32/secrets.yaml, 권한 600, git 제외.

set -uo pipefail
HERE="$(cd "$(dirname "$0")/.." && pwd)"
SECRETS="$HERE/esp32/secrets.yaml"

yaml_escape() { printf '%s' "$1" | sed -e 's/\\/\\\\/g' -e 's/"/\\"/g'; }

SSID="${1:-}"
if [ -z "$SSID" ]; then
  DEF=""
  [ -s "$HERE/.wifi-ssid-choice" ] && DEF=$(head -1 "$HERE/.wifi-ssid-choice")
  printf 'SSID (Wi-Fi 이름)%s: ' "${DEF:+ [$DEF]}"
  IFS= read -r SSID
  [ -z "$SSID" ] && SSID="$DEF"
fi
SSID=$(printf '%s' "$SSID" | sed -E 's/^[[:space:]]+//; s/[[:space:]]+$//')

if [ -z "$SSID" ]; then
  echo "! SSID 가 비어 있습니다." >&2
  exit 1
fi

# 비밀번호: 화면에 보이지 않게 입력
printf '%s 의 비밀번호: ' "$SSID"
IFS= read -r -s PW
echo
if [ -z "$PW" ]; then
  echo "! 비밀번호가 비어 있습니다." >&2
  exit 1
fi

# 확인 (오타/앞뒤 문자 확인용). 값 자체는 출력하지 않는다.
printf '비밀번호 길이: %d자 — 이대로 저장할까요? [Y/n] ' "${#PW}"
IFS= read -r ANS
case "${ANS:-Y}" in
  [nN]*) echo "취소했습니다. 아무것도 저장하지 않았습니다."; exit 0 ;;
esac

if [ "${#PW}" -lt 8 ]; then
  echo "  경고: WPA2 최소 길이는 8자입니다. 그래도 저장합니다."
fi

umask 077
{
  echo "# 생성: tools/wifi-direct.sh ($(date '+%Y-%m-%d %H:%M'))"
  echo "# .gitignore 대상, 권한 600"
  printf 'wifi_ssid: "%s"\n' "$(yaml_escape "$SSID")"
  printf 'wifi_password: "%s"\n' "$(yaml_escape "$PW")"
  echo
  echo 'api_encryption_key: ""'
} > "$SECRETS"
chmod 600 "$SECRETS"
unset PW

python3 - "$SECRETS" <<'PY'
import sys, os, re
p = sys.argv[1]; s = open(p, encoding='utf-8').read()
g = lambda k: (re.search(rf'^{k}:\s*"(.*)"\s*$', s, re.M) or [None, None])[1]
print(f"저장: {p} (권한 {oct(os.stat(p).st_mode & 0o777)})")
print(f"  SSID     : {g('wifi_ssid')}")
print(f"  비밀번호 : 설정됨 ({len(g('wifi_password') or '')}자, 내용은 출력하지 않음)")
PY
echo
echo "다음: 에이전트에게 '됐어' 라고 알려주면 재빌드/재플래시를 진행합니다."
