#!/usr/bin/env bash
# exaone4 1.2B Q8을 ToshLLM(llama-server)로 18080에 서빙
# launchd에서 호출되거나 수동 실행 가능

set -euo pipefail

BIN="/Applications/ToshLLM.app/Contents/Resources/bin/llama-server"
MODEL_BLOB="$HOME/.ollama/models/blobs/sha256-cc0b2a3f447e134cafd2853104d06227122cc280f4c9fee8c90172066174ef04"
PORT=18080
ALIAS="exaone4"
NGL=99
CTX=2048
PARALLEL=1

exec "$BIN" \
  -m "$MODEL_BLOB" \
  -ngl "$NGL" \
  --port "$PORT" \
  -c "$CTX" \
  --parallel "$PARALLEL" \
  --alias "$ALIAS"
