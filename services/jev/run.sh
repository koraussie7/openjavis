#!/usr/bin/env bash
# Jev 사이드카 실행 (OpenLive 가 자동 호출). judge 어댑터도 함께 띄운다.
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
cd "$HERE"
[ -f .env ] || cp .env.ko.example .env 2>/dev/null || true
[ -x .venv/bin/python ] || { echo "! 먼저 bash services/jev/install.sh"; exit 1; }
set -a; . ./.env 2>/dev/null || true; set +a
HOST="${JEV_HOST:-127.0.0.1}"; PORT="${JEV_PORT:-8090}"
JUDGE_PORT="${JUDGE_PORT:-8099}"

# judge 어댑터 (JEV_URL 이 로컬 어댑터를 가리킬 때만)
case "${JEV_URL:-}" in
  *127.0.0.1:${JUDGE_PORT}*|*localhost:${JUDGE_PORT}*)
    if ! curl -s --max-time 1 "http://127.0.0.1:${JUDGE_PORT}/health" >/dev/null 2>&1; then
      JUDGE_PORT="$JUDGE_PORT" JEV_API_KEY="$JEV_API_KEY" \
        nohup .venv/bin/python tools/jev_openrouter_judge.py > /tmp/jev-judge.log 2>&1 &
      echo "[jev] judge adapter on :${JUDGE_PORT}"
    fi ;;
esac

echo "[jev] 시작 ${HOST}:${PORT} (lang=${JEV_LANGUAGE:-ko}, tts=${TTS_PROVIDER:-edge}, asr=${ASR_PROVIDER:-sherpa})"
exec .venv/bin/python -m uvicorn jev_interaction.server.app:app --host "$HOST" --port "$PORT"
