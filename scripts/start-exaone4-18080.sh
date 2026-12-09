#!/usr/bin/env bash
# Jev(앱 음성대화) responder 용 exaone4(한국어) 로컬 서버를 18080 에 띄운다.
# ToshLLM(AMD Metal) 엔진으로 Ollama exaone4 blob 을 그대로 로드한다.
set -euo pipefail
cd "$(dirname "$0")/.."
export PORT="${PORT:-18080}"
# 이미 떠 있으면 아무 것도 하지 않는다.
if curl -sf -m2 "http://127.0.0.1:${PORT}/v1/models" >/dev/null 2>&1; then
  echo "[exaone4] already serving on :${PORT}"; exit 0
fi
export NGL="${NGL:-99}"
export CTX="${CTX:-2048}"
exec bash scripts/start-tosh-llm.sh exaone4
