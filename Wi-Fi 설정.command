#!/bin/bash
# 더블클릭 실행용. 터미널에서 열리고 팝업이 뜬다.
cd "$(dirname "$0")" || exit 1
bash tools/wifi-setup.sh
echo
read -n 1 -s -r -p "완료. 아무 키나 누르면 창이 닫힙니다."
