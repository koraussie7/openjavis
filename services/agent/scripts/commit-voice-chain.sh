#!/usr/bin/env bash
# voice fallback 사다리 작업만 커밋한다.
#
# 왜 스크립트인가: `services/agent/` 전체가 untracked 라서 `git add services/agent`
# 를 치면 skills/ 의 폰트(ttf)·tar.gz 수백 개까지 함께 올라간다. 이 스크립트는
# **이번 작업에서 실제로 바뀐 4개 파일만** 추가한다.
#
# 사용:  bash services/agent/scripts/commit-voice-chain.sh [--dry-run]
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"

FILES=(
  services/agent/src/voice/chain.ts
  services/agent/src/voice/chain.test.ts
  services/agent/src/voice/routes.ts
  services/agent/package.json
)

echo "== 추가될 파일 =="
git add -n "${FILES[@]}"
if [[ "${1:-}" == "--dry-run" ]]; then
  echo "(--dry-run: 아무것도 커밋하지 않음)"
  exit 0
fi

git add "${FILES[@]}"
git commit -m "voice(chain): TTS fallback 사다리 + kokoro 타입 에러 수정

- chain.ts: DEFAULT_TTS_CHAIN 의 \"kokoro\" 는 engine.ts 의 EngineId 가 아니라
  tsc --noEmit 이 실패하고 있었다. qwen3tts-hd / moss-nano 로 교체.
- chain.ts: resolveTtsChain 반환형 EngineId[] -> string[].
  라우트 체인에는 edge-tts-* / piper-* 처럼 EngineId 밖 이름이 들어간다.
- chain.test.ts: 규칙 1/2/3 + 기본 체인이 EngineId 안인지 + kokoro 재발 방지
  + runTtsChain 첫성공/전부실패/동기throw — 16건.
- routes.ts: /voice/tts 가 {\"fallback\":true} 일 때만 nativeTtsWithFallback 호출.
  기본 동작(단일 엔진)은 그대로 — 무회귀.
- package.json: test:chain 스크립트, vitest devDependency.

검증: tsc --noEmit 3에러 -> 1에러(기존 jev.ts), vitest chain.test 16 passed"
echo "== 완료 =="
git log --oneline -1
