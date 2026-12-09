#!/usr/bin/env bash
# ToshLLM 로컬 LLM 서버 기동 스크립트 (Intel Mac + AMD GPU)
#
# ToshLLM.app 에 번들된 패치된 llama.cpp(llama-server)를 AMD Metal GPU 로 띄워
# OpenAI 호환 API 를 노출한다. 이 프로젝트의 LLM_LOCAL_BASE_URL 이 여기를 가리킨다.
#
# 사용법:
#   bash scripts/start-local-llm.sh            # 기본: 18080 포트, Qwen2.5-1.5B
#   PORT=18080 MODEL=~/Models/tosh/xxx.gguf bash scripts/start-local-llm.sh
#
# 종료: Ctrl+C (또는 pkill -f llama-server)

set -euo pipefail

PORT="${PORT:-18080}"
# nginx 가 8080 을 쓰고 있으므로 기본 18080 사용 (ToshLLM 기본 8080 과 충돌 회피)
CTX="${CTX:-4096}"
NGL="${NGL:-99}"          # 전체 레이어 GPU 오프로드
ALIAS="${ALIAS:-local-qwen}"
MODEL="${MODEL:-$HOME/Models/tosh/Qwen2.5-1.5B-Instruct-Q4_K_M.gguf}"
BIN="${BIN:-/Applications/ToshLLM.app/Contents/Resources/bin/llama-server}"

if [ ! -x "$BIN" ]; then
  echo "오류: ToshLLM llama-server 를 찾을 수 없습니다: $BIN"
  echo "  ToshLLM.app 을 /Applications 에 설치했는지 확인하세요."
  echo "  https://github.com/engeldlgado/toshllm/releases"
  exit 1
fi

if [ ! -f "$MODEL" ]; then
  echo "오류: 모델 파일이 없습니다: $MODEL"
  echo "  예: https://huggingface.co/bartowski/Qwen2.5-1.5B-Instruct-GGUF"
  exit 1
fi

if lsof -nP -iTCP:"$PORT" -sTCP:LISTEN >/dev/null 2>&1; then
  echo "오류: 포트 $PORT 가 이미 사용 중입니다. PORT=xxxx 로 바꿔 실행하세요."
  exit 1
fi

echo "=== ToshLLM local LLM 기동 ==="
echo "  bin   : $BIN"
echo "  model : $MODEL"
echo "  port  : $PORT  (OpenAI 호환: http://127.0.0.1:$PORT/v1)"
echo "  alias : $ALIAS   ctx: $CTX   ngl: $NGL"
echo

exec "$BIN" -m "$MODEL" -ngl "$NGL" --port "$PORT" -c "$CTX" --alias "$ALIAS"
