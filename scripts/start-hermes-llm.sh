#!/usr/bin/env bash
# (하위 호환) hermes3:8b 를 ToshLLM 엔진으로 띄우는 래퍼.
# 실제 로직은 범용 스크립트 scripts/start-tosh-llm.sh 에 있다.
#
#   bash scripts/start-hermes-llm.sh          # hermes3:8b, port 18090
#   bash scripts/start-tosh-llm.sh llama3.2:3b  # 다른 모델은 범용 스크립트 사용
set -euo pipefail
DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# hermes 기본 포트는 18090 유지, ngl 미지정 시 크기로 자동 추정(8B → 28)
exec env PORT="${PORT:-18090}" NGL="${NGL:-${HERMES_NGL:-}}" \
  bash "$DIR/start-tosh-llm.sh" "${1:-hermes3:8b}"
