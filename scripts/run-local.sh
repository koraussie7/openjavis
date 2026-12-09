#!/usr/bin/env bash
# openjavis 원클릭 실행: ToshLLM 로컬 LLM + 프로젝트 서버를 함께 기동한다.
#
#   1) OPENROUTER_API_KEY 가 없으면 맥북 환경(opencode auth 등)에서 자동 탐색해 주입
#   2) ToshLLM(llama-server)으로 로컬 모델을 백그라운드 기동 (기본 llama3.2:3b)
#      모델 변경:  LOCAL_MODEL=hermes3:8b npm run up
#      모델별 속도(이 맥북): llama3.2:3b ~17~47 / qwen3:1.7b ~43 / Qwen1.5B ~33 / hermes3:8b ~4 tok/s
#   3) 프로젝트 서버(node server/index.js)를 포그라운드로 실행
#   4) Ctrl+C 로 종료하면 로컬 LLM 도 함께 정리
#
# 사용법:
#   npm run up
#   PORT=8181 LOCAL_PORT=18080 bash scripts/run-local.sh
#   OPENROUTER_API_KEY=sk-or-v1-... npm run up   # 키 직접 지정
#
# 로컬 LLM 없이 클라우드만 쓰려면: SKIP_LOCAL=1 npm run up

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

# 로컬 LLM 은 ToshLLM 범용 스크립트로 모델을 서빙한다 (기본 llama3.2:3b, ~17~47 tok/s).
# 바꾸려면: LOCAL_MODEL=hermes3:8b npm run up   /  LOCAL_MODEL=qwen3:1.7b ...
LOCAL_PORT="${LOCAL_PORT:-18080}"
LOCAL_MODEL="${LOCAL_MODEL:-llama3.2:3b}"
LOCAL_SCRIPT="${LOCAL_SCRIPT:-scripts/start-tosh-llm.sh}"

# ---- 1) OpenRouter 키 탐색 (셸에 없을 때만) ----
if [ -z "${OPENROUTER_API_KEY:-}" ]; then
  FOUND=""
  # (a) 흔한 설정 파일들에서 sk-or-v1-... 패턴 탐색
  for f in \
    "$HOME/.local/share/opencode/auth.json" \
    "$HOME/.config/opencode/auth.json" \
    "$HOME/.config/moltis/moltis.toml" \
    "$HOME/.zshrc" "$HOME/.zprofile" "$HOME/.zshenv" \
    "$HOME/.bash_profile" "$HOME/.bashrc" "$HOME/.profile"; do
    if [ -f "$f" ]; then
      K="$(grep -oE 'sk-or-v1-[a-zA-Z0-9]+' "$f" 2>/dev/null | head -1 || true)"
      if [ -n "$K" ]; then FOUND="$K"; echo "OpenRouter 키 발견: $f"; break; fi
    fi
  done
  if [ -n "$FOUND" ]; then
    export OPENROUTER_API_KEY="$FOUND"
  else
    echo "경고: OPENROUTER_API_KEY 를 찾지 못했습니다. .env 의 기본값으로 진행합니다."
  fi
fi

# ---- 2) 로컬 LLM 기동 ----
LOCAL_PID=""
if [ "${SKIP_LOCAL:-0}" != "1" ]; then
  if lsof -nP -iTCP:"$LOCAL_PORT" -sTCP:LISTEN >/dev/null 2>&1; then
    echo "로컬 LLM 이 이미 $LOCAL_PORT 에서 실행 중입니다. 그대로 사용합니다."
  else
    echo "로컬 LLM 기동 중 ($LOCAL_SCRIPT $LOCAL_MODEL, port $LOCAL_PORT) ..."
    PORT="$LOCAL_PORT" bash "$ROOT/$LOCAL_SCRIPT" "$LOCAL_MODEL" > /tmp/openjavis-local-llm.log 2>&1 &
    LOCAL_PID=$!
    # health 대기 (최대 ~30s)
    for i in $(seq 1 30); do
      if curl -s -m 1 "http://127.0.0.1:$LOCAL_PORT/health" 2>/dev/null | grep -q '"status":"ok"'; then
        echo "로컬 LLM 준비 완료 (pid $LOCAL_PID)"
        break
      fi
      sleep 1
    done
  fi
fi

cleanup() {
  if [ -n "$LOCAL_PID" ] && kill -0 "$LOCAL_PID" 2>/dev/null; then
    echo; echo "로컬 LLM 종료 (pid $LOCAL_PID) ..."
    kill "$LOCAL_PID" 2>/dev/null || true
  fi
}
trap cleanup EXIT INT TERM

# ---- 3) 프로젝트 서버 (포그라운드) ----
echo "openjavis 서버 기동 ... (http://127.0.0.1:${PORT:-8181})"
node server/index.js
