#!/usr/bin/env bash
# Ollaya CLI 설치 스크립트 (macOS Intel / Apple Silicon)
# Ollaya: 오픈소스 Jev 대체재. 로컬에서 타입세이프 제브 API 호환 판단을 수행.
#
# 사용법:
#   bash scripts/install-ollaya.sh
#
# 설치 후:
#   ollaya pull winnow:e4b        # 8GB GPU 이상 권장 모델
#   ollaya server --port 11435    # 로컬 게이트웨이 기동
#
# 참고: https://github.com/ollaya-dev/ollaya

set -euo pipefail

ARCH=$(uname -m)
OS=$(uname -s | tr '[:upper:]' '[:lower:]')

case "$ARCH" in
  x86_64) ARCH="amd64" ;;
  arm64|aarch64) ARCH="arm64" ;;
  *) echo "지원하지 않는 아키텍처: $ARCH"; exit 1 ;;
esac

# Ollaya 릴리스 페이지에서 최신 버전 조회 (GitHub API)
echo "Ollaya 최신 릴리스 조회 중..."
LATEST_TAG=$(curl -s https://api.github.com/repos/ollaya-dev/ollaya/releases/latest \
  | grep '"tag_name"' | sed -E 's/.*"([^"]+)".*/\1/' || true)

if [ -z "$LATEST_TAG" ]; then
  echo "릴리스 정보를 가져올 수 없습니다. 수동 설치: https://github.com/ollaya-dev/ollaya/releases"
  exit 1
fi

echo "최신 버전: $LATEST_TAG"

BINARY_NAME="ollaya-${OS}-${ARCH}"
DOWNLOAD_URL="https://github.com/ollaya-dev/ollaya/releases/download/${LATEST_TAG}/${BINARY_NAME}"

INSTALL_DIR="$HOME/.local/bin"
mkdir -p "$INSTALL_DIR"

echo "다운로드: $DOWNLOAD_URL"
curl -L -o "$INSTALL_DIR/ollaya" "$DOWNLOAD_URL"
chmod +x "$INSTALL_DIR/ollaya"

# PATH 확인
if ! command -v ollaya >/dev/null 2>&1; then
  echo ""
  echo "=== 중요 ==="
  echo "ollaya가 설치되었습니다: $INSTALL_DIR/ollaya"
  echo "PATH에 $INSTALL_DIR 를 추가하세요."
  echo "예: echo 'export PATH=\"\$HOME/.local/bin:\$PATH\"' >> ~/.zshrc"
fi

ollaya --version 2>/dev/null || echo "ollaya 버전 확인 실패 (수동으로 ollaya --version 실행하세요)"
echo "설치 완료."