#!/usr/bin/env bash
# ToshLLM 의 AMD GPU(Metal) 엔진으로 임의의 로컬 모델을 서빙한다.
#
#   ▸ Ollama 모델 이름을 주면 → manifest 에서 GGUF blob 을 찾아 그대로 로드 (재다운로드 X)
#   ▸ GGUF 파일 경로를 주면 → 그 파일을 로드
#
# Ollama 자체 러너는 이 Intel Mac 에서 CPU 로 돌아 느리다. ToshLLM.app 에 번들된
# 패치된 llama.cpp(llama-server)는 AMD Metal 커널을 쓰므로, 같은 blob 을 직접
# 로드하면 GPU 가속을 그대로 얻는다.
#
# 사용법:
#   bash scripts/start-tosh-llm.sh llama3.2:3b            # Ollama 모델 이름
#   bash scripts/start-tosh-llm.sh qwen3:1.7b PORT=18080
#   bash scripts/start-tosh-llm.sh hermes3:8b
#   MODEL=/path/to/x.gguf bash scripts/start-tosh-llm.sh   # GGUF 직접
#
# 옵션(env):
#   PORT         API 포트 (기본 18080)
#   NGL          GPU 레이어 수. 미지정 시 모델 크기로 자동 추정(아래 auto_ngl)
#   CTX          컨텍스트 (기본 2048)
#   PARALLEL     동시 슬롯 (기본 1; 4GB VRAM 에서 KV 절약)
#   ALIAS        모델 alias (기본 = 입력 이름)
#   MODEL        위 위치 인자 대신 GGUF 경로 직접 지정
#   LIST_OLLAMA  =1 이면 사용 가능한 Ollama 모델만 나열하고 종료

set -euo pipefail

BIN="${BIN:-/Applications/ToshLLM.app/Contents/Resources/bin/llama-server}"
OLLAMA_MANIFEST_ROOT="${OLLAMA_MANIFEST_ROOT:-$HOME/.ollama/models/manifests/registry.ollama.ai}"
OLLAMA_BLOB_DIR="${OLLAMA_BLOB_DIR:-$HOME/.ollama/models/blobs}"
CTX="${CTX:-2048}"
PARALLEL="${PARALLEL:-1}"
PORT="${PORT:-18080}"

# 위치 인자: Ollama 모델 이름 (예: llama3.2:3b) 또는 GGUF 경로
INPUT="${1:-${MODEL:-}}"

if [ "${LIST_OLLAMA:-0}" = "1" ]; then
  echo "Ollama 모델 목록 (이름 -> blob 크기):"
  ollama list 2>/dev/null || echo "  (ollama 없음)"
  exit 0
fi

if [ -z "$INPUT" ]; then
  echo "사용법: bash scripts/start-tosh-llm.sh <ollama-모델|gguf경로>"
  echo "  예: bash scripts/start-tosh-llm.sh llama3.2:3b"
  echo "  전체 Ollama 목록: LIST_OLLAMA=1 bash scripts/start-tosh-llm.sh"
  exit 1
fi

# 입력이 파일이면 GGUF 경로로 사용, 아니면 Ollama 모델 이름으로 해석
if [ -f "$INPUT" ]; then
  MODEL="$INPUT"
  ALIAS="${ALIAS:-$(basename "$INPUT" .gguf)}"
else
  MODEL_NAME="$INPUT"
  ALIAS="${ALIAS:-${MODEL_NAME%%:*}}"
  # '이름:태그' → manifest 경로. 태그가 없으면 latest.
  if [[ "$MODEL_NAME" == *:* ]]; then
    NAME="${MODEL_NAME%%:*}"; TAG="${MODEL_NAME##*:}"
  else
    NAME="${MODEL_NAME%%/*}"; TAG="latest"
    # 네임스페이스가 있는 이름(user/model:tag)은 다르게 처리
    if [[ "$MODEL_NAME" == */* && "$MODEL_NAME" != *:* ]]; then
      NAME_REST="${MODEL_NAME%/*}"; NAME="${NAME_REST##*/}"
    fi
  fi
  # llama3.2:3b 처럼 '.'이 들어가면 library/<name>/<tag>
  MANIFEST="$OLLAMA_MANIFEST_ROOT/library/${NAME}/${TAG}"
  # 네임스페이스 모델은 registry.ollama.ai/<ns>/<name>/<tag>
  if [ ! -f "$MANIFEST" ] && [[ "$MODEL_NAME" == */* ]]; then
    MANIFEST="$OLLAMA_MANIFEST_ROOT/${MODEL_NAME%:*}/latest"
    [ "$MODEL_NAME" == *:* ] && MANIFEST="$OLLAMA_MANIFEST_ROOT/${MODEL_NAME%%:*}/${MODEL_NAME##*:}"
  fi
  if [ ! -f "$MANIFEST" ]; then
    echo "오류: Ollama 모델 manifest 를 찾지 못했습니다: $MANIFEST"
    echo "  'ollama list' 로 이름을 확인하거나 GGUF 경로를 직접 주세요."
    exit 1
  fi
  DIGEST="$(node -e '
    const fs=require("fs");
    try{
      const m=JSON.parse(fs.readFileSync(process.argv[1],"utf8"));
      const l=(m.layers||[]).find(x=>String(x.mediaType||"").includes("model"));
      if(l&&l.digest) process.stdout.write(String(l.size||0)+" "+l.digest.replace("sha256:","sha256-"));
    }catch(e){}
  ' "$MANIFEST" 2>/dev/null || true)"
  if [ -z "$DIGEST" ]; then
    echo "오류: manifest 에서 모델 레이어를 읽지 못했습니다: $MANIFEST"
    exit 1
  fi
  SIZE_BYTES="${DIGEST%% *}"
  BLOB_NAME="${DIGEST##* }"
  MODEL="$OLLAMA_BLOB_DIR/$BLOB_NAME"
fi

if [ ! -f "$MODEL" ]; then
  echo "오류: GGUF 파일이 없습니다: $MODEL"
  exit 1
fi

# -ngl 자동 추정: 4GB VRAM 이 실질 상한. 모델 크기(GiB)로 대략 결정.
#   ≤2GiB  → 99 (전부 GPU)   : 1.5B/1.7B 급, ~77 tok/s
#   ≤3GiB  → 99 (전부 GPU)   : 3B Q4, CPU 분배 허용
#   ≤4.5GiB→ 28              : 8B Q4, 일부만 GPU(최적점)
#   그 이상 → 20
auto_ngl() {
  local f="$1"; local gb
  gb="$(awk -v b="$(stat -f%z "$f" 2>/dev/null || echo 0)" 'BEGIN{printf "%.1f", b/1024/1024/1024}')"
  awk -v g="$gb" 'BEGIN{
    if (g<=3.0) print 99;
    else if (g<=4.5) print 28;
    else print 20;
  }'
}
NGL="${NGL:-${SIZE_BYTES:+$(auto_ngl "$MODEL")}}"
NGL="${NGL:-99}"

if [ ! -x "$BIN" ]; then
  echo "오류: ToshLLM llama-server 가 없습니다: $BIN"
  echo "  /Applications 에 ToshLLM.app 을 설치하세요 (https://github.com/engeldlgado/toshllm/releases)."
  exit 1
fi
if lsof -nP -iTCP:"$PORT" -sTCP:LISTEN >/dev/null 2>&1; then
  echo "오류: 포트 $PORT 가 이미 사용 중입니다. PORT=xxxx 로 바꿔 실행하세요."
  exit 1
fi

echo "=== ToshLLM 기동 (AMD Metal) ==="
echo "  bin   : $BIN"
echo "  model : $MODEL"
echo "  port  : $PORT  (OpenAI 호환: http://127.0.0.1:$PORT/v1)"
echo "  alias : $ALIAS   ctx: $CTX   ngl: $NGL   parallel: $PARALLEL"
echo

exec "$BIN" -m "$MODEL" -ngl "$NGL" --port "$PORT" -c "$CTX" --parallel "$PARALLEL" --alias "$ALIAS"
