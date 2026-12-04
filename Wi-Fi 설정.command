#!/bin/bash
# 더블클릭 실행용 (Finder). 팝업에서 SSID/비밀번호를 입력하면 secrets.yaml 을 만든다.
cd "$(dirname "$0")" || exit 1
bash tools/wifi-popup.sh
echo
echo "이 창은 결과를 보여주기 위해 남겨 둡니다. 닫아도 됩니다."
