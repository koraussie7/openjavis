#!/usr/bin/env bash
# MOSS-TTS-Nano 로컬 TTS 서버 기동 (openlive moss-nano 엔진용).
#
#   npm run moss-tts                 # 기본: port 9092, threads 8, ref=MOSS_TTS_REF_AUDIO
#   PORT=9092 THREADS=8 bash scripts/start-moss-tts.sh
#
# 전제(최초 1회):
#   python -m pip install onnxruntime sentencepiece soundfile aiohttp 'numpy<2'
#   HF 모델: OpenMOSS-Team/MOSS-TTS-Nano-100M-ONNX (--local-dir MODEL_DIR)
#   참조 음성: MOSS_TTS_REF_AUDIO (24kHz 권장)
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

PORT="${PORT:-9092}"
THREADS="${THREADS:-6}"
MODEL_DIR="${MODEL_DIR:-/tmp/moss_model}"
REPO="${REPO:-/tmp/MOSS-TTS-Nano}"
PY="${PYTHON:-python3.12}"
VENV="${MOSS_VENV:-$HOME/CodeGPT/jev-interaction-clone-2/.venv-qwen-tts}"

# venv 활성화(있으면)
if [ -f "$VENV/bin/activate" ]; then . "$VENV/bin/activate"; fi
if ! command -v "$PY" >/dev/null 2>&1 && [ -x "$VENV/bin/python" ]; then PY="$VENV/bin/python"; fi

# 사전 점검
[ -d "$MODEL_DIR" ] || { echo "오류: 모델 없음: $MODEL_DIR (HF MOSS-TTS-Nano-100M-ONNX --local-dir)"; exit 1; }
[ -d "$REPO" ] || { echo "오류: MOSS-TTS-Nano repo 없음: $REPO"; exit 1; }
if [ -z "${MOSS_TTS_REF_AUDIO:-}" ]; then
  echo "경고: MOSS_TTS_REF_AUDIO 미설정 — 클로닝에 참조 음성이 필요합니다."
fi
if lsof -nP -iTCP:"$PORT" -sTCP:LISTEN >/dev/null 2>&1; then
  echo "오류: 포트 $PORT 이미 사용 중. PORT=xxxx 로 변경."; exit 1
fi

echo "=== MOSS-TTS-Nano 서버 기동 (port $PORT, threads $THREADS) ==="
echo "  model: $MODEL_DIR"
echo "  ref  : ${MOSS_TTS_REF_AUDIO:-<미설정>}"
exec "$PY" scripts/moss_tts_server.py \
  --port "$PORT" --model-dir "$MODEL_DIR" --repo "$REPO" --threads "$THREADS"
