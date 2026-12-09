#!/usr/bin/env bash
# Qwen3-TTS (Qwen/Qwen3-TTS-12Hz-1.7B-CustomVoice) 로컬 TTS 서버 설치/기동 헬퍼.
#
# openjavis real app mode の TTS 는 OPENVOICE_TTS_URL 이 가리키는 /synthesize 서버를 쓴다.
# 이 스크립트는 Qwen3-TTS 를 위한 파이썬 venv 를 만들고 서버를 띄운다.
#
# 사용:
#   bash scripts/setup-qwen3-tts.sh              # venv 생성 + 패키지 설치
#   bash scripts/setup-qwen3-tts.sh --run        # 설치 후 바로 서버 기동 (port 9090)
#   bash scripts/setup-qwen3-tts.sh --speakers   # 지원 화자 목록
#
# 전제: python3.11 권장(qwen-tts 의존성 충돌 없이 설치/임포트 확인됨).
#       Intel Mac 은 CPU 추론이므로 실시간 대화보다 문장 단위 합성에 적합.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
VENV="${QWEN3_TTS_VENV:-$ROOT/.venv-qwen-tts}"
PY="${PYTHON:-python3.11}"
if ! command -v "$PY" >/dev/null 2>&1; then
  PY="${PYTHON:-python3.12}"
fi

if ! command -v "$PY" >/dev/null 2>&1; then
  echo "오류: python3.11 또는 python3.12 를 찾을 수 없습니다. (brew install python@3.11)"
  exit 1
fi

if [ ! -d "$VENV" ]; then
  echo "venv 생성: $VENV"
  "$PY" -m venv "$VENV"
fi
# shellcheck disable=SC1091
. "$VENV/bin/activate"

echo "패키지 설치 중 (qwen-tts, torch, soundfile, aiohttp, numpy<2) ..."
python -m pip install -q --upgrade pip
python -m pip install -q "numpy<2" qwen-tts soundfile aiohttp
echo "설치 완료"
python -c "import qwen_tts; from qwen_tts import Qwen3TTSModel; print('qwen_tts import OK')"

case "${1:-}" in
  --speakers)
    python server/qwen3_tts_server.py --list-speakers
    ;;
  --run)
    PORT="${PORT:-9091}"
    # clone 모드 환경변수를 서버로 전달 (QWEN3_TTS_REF_AUDIO 가 있으면 자동 clone).
    # .env 에 설정돼 있으면 그 값을, 없으면 여기 기본값을 쓴다.
    export QWEN3_TTS_MODE="${QWEN3_TTS_MODE:-}"
    export QWEN3_TTS_REF_AUDIO="${QWEN3_TTS_REF_AUDIO:-}"
    export QWEN3_TTS_REF_TEXT="${QWEN3_TTS_REF_TEXT:-}"
    export QWEN3_TTS_X_VECTOR_ONLY="${QWEN3_TTS_X_VECTOR_ONLY:-1}"
    if [ -n "$QWEN3_TTS_REF_AUDIO" ]; then
      echo "[clone] 내 음성: $QWEN3_TTS_REF_AUDIO"
    else
      echo "[custom] 고정 화자 모드 (QWEN3_TTS_REF_AUDIO 미설정)"
    fi
    echo "Qwen3-TTS 서버 기동 (port $PORT). Ctrl+C 로 종료."
    exec python server/qwen3_tts_server.py --server --port "$PORT"
    ;;
  *)
    echo
    echo "다음 단계:"
    echo "  1) 서버 기동:  bash scripts/setup-qwen3-tts.sh --run"
    echo "  2) .env 설정 (내 음성 복제 = clone):"
    echo "       OPENVOICE_TTS_URL=http://localhost:9091"
    echo "       OPENVOICE_TTS_LANG=korean"
    echo "       QWEN3_TTS_MODE=clone"
    echo "       QWEN3_TTS_REF_AUDIO=/path/to/내목소리.wav"
    echo "       # (선택) QWEN3_TTS_REF_TEXT=그 녹음의 대본"
    echo "       JEV_MODE=full"
    echo "  3) 앱 실행:    npm start"
    ;;
esac
