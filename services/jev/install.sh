#!/usr/bin/env bash
# Jev-Interaction 사이드카 설치 (Python 3.12 venv)
#   bash services/jev/install.sh
# 이후: bash services/jev/run.sh   (또는 OpenLive 가 자동 실행)
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
cd "$HERE"

PY=""
for c in python3.12 python3.13 python3; do
  if command -v "$c" >/dev/null 2>&1; then
    v=$("$c" -c 'import sys; print("%d.%d" % sys.version_info[:2])')
    case "$v" in 3.12|3.13|3.14) PY="$c"; break;; esac
  fi
done
[ -z "$PY" ] && { echo "! Python 3.12+ 필요 (brew install python@3.12)"; exit 1; }
echo "Python: $PY ($($PY -V 2>&1))"

if command -v uv >/dev/null 2>&1; then
  echo "uv 로 설치..."
  uv venv .venv --python "$PY"
  # 서버 + 기본 ASR(sherpa-onnx). edge-tts(한국어 TTS)는 별도 설치.
  uv pip install --python .venv/bin/python -e ".[server]" || { echo "! 설치 실패"; exit 1; }
  uv pip install --python .venv/bin/python edge-tts 2>/dev/null || true
else
  echo "venv + pip 로 설치..."
  "$PY" -m venv .venv
  .venv/bin/python -m pip install -U pip wheel
  .venv/bin/python -m pip install -e ".[server]" || { echo "! 설치 실패"; exit 1; }
  .venv/bin/python -m pip install edge-tts || true
fi

echo
echo "✅ 설치 완료"
.venv/bin/python -c "import jev_interaction, edge_tts, sherpa_onnx; print('jev', jev_interaction.__version__ if hasattr(jev_interaction,'__version__') else 'ok', '/ edge-tts ok / sherpa-onnx', sherpa_onnx.__version__)" \
  || { echo "! 검증 실패 (edge-tts/sherpa-onnx 확인)"; exit 1; }
