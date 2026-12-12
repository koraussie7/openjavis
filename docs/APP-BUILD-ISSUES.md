# OpenLive 앱 빌드·설치 문제점 (확정)

작성 2026-12-06 · 환경: **macOS Intel x86_64 (i9-9980HK)** / Node 26 / pnpm

---

## TL;DR

재빌드·설치·Jev 번들까지 **모두 성공**했지만 앱이 **실행 즉시 SIGILL 로 죽는다.**
원인은 **`libonnxruntime.dylib` 이 arm64 전용**이라 Intel CPU 가 명령을 해석하지 못하는 것.
크래시 스택으로 확정했다(추측 아님).

---

## 1. 크래시 근거 (크래시 리포트)

```
~/Library/Logs/DiagnosticReports/OpenLive Helper-2026-12-06-081050.ips
proc: OpenLive Helper   exception: EXC_BAD_INSTRUCTION (SIGILL)   faultingThread: 19

  libonnxruntime.dylib  onnxruntime::BFCArena::Extend(unsigned long)
  libonnxruntime.dylib  onnxruntime::ExecutionFrame::ExecutionFrame(...)
  libonnxruntime.dylib  onnxruntime::ExecuteThePlan(...)
  Electron Framework    node::NodePlatform::CreateJobImpl(...)
```

→ **모델 추론 세션을 만드는 순간** arm64 기계어를 만나 SIGILL.

## 2. 바이너리 아키텍처 실측

| 파일 | 아키텍처 | 판정 |
|---|---|---|
| `Contents/MacOS/OpenLive` (Electron) | `x86_64 arm64` | ✅ universal 정상 |
| `agent/node_modules/onnxruntime-node/bin/napi-v6/darwin/**arm64**/` | arm64 | ❌ **x64 없음** |
| `sherpa-onnx-darwin-arm64` / `-x64` | 둘 다 있음 | ✅ |
| `onnxruntime-node@1.30.0` npm 메타 | darwin **arm64 전용** | ❌ Intel 미지원 |

> 참고: `services/agent/src/voice/routes.ts:212` 에 이미 주석이 있다 —
> *"onnxruntime-node ships no binary for some platforms (Intel Macs as of 1.30.0)"*.
> 즉 **개발자는 알고 방어했지만, 모델을 로드하는 경로에서는 여전히 크래시**한다.

## 3. 성공한 부분 (재현 가능)

| 단계 | 결과 | 비고 |
|---|---|---|
| `pnpm native:build` | ✅ | ol-input, openlive-cu (universal) |
| `pnpm desktop:build:mac` | ✅ | DMG 325MB / ZIP 127MB |
| `services/jev` 번들 | ✅ 6.7MB | `.venv`·`.env` 제외 |
| agent 에 `/voice/jev` | ✅ 3곳 | `agent.mjs` 내 확인 |
| `/Applications` 설치 | ✅ | 복사 완료 |
| 앱 번들 Jev venv | ✅ | `install.sh` 성공 |
| **앱 실행** | ❌ | SIGILL |

### 빌드 중 막혔던 것 (해결됨)

| # | 문제 | 해결 |
|---|---|---|
| 1 | `aarch64-apple-darwin` 타깃 없음 | `rustup target add aarch64-apple-darwin x86_64-apple-darwin` |
| 2 | `can't find crate for core` | Homebrew rust 가 우선 → `export PATH="$HOME/.cargo/bin:$PATH"` |
| 3 | `extraResources` 에 Jev 없음 | `electron-builder.yml` 에 추가 |
| 4 | 패키징 후 Jev 경로 오류 | 후보 3개 순회 + `run.sh` 존재 판별 |
| 5 | venv 미동봉 | 앱에 미포함, 첫 사용 시 `install.sh` 안내 |

## 4. 해결 옵션

### A. Apple Silicon 맥에서 빌드 — **유일하게 확실**
`onnxruntime-node` 가 arm64 로 맞아떨어진다. 이 저장소의 기존 배포본도 arm64였을 것.

### B. Intel 에서 onnxruntime x64 확보 — **불확실**
- `onnxruntime-node@1.30.0` 은 npm 에 **darwin-x64 바이너리가 없다** (실측).
- 구버전(≤1.22)에는 있었으나, sherpa/onnx API 호환을 검증해야 한다.
- `pip` 로는 x64 onnxruntime 이 있지만 **Node 바인딩**은 별개.

### C. onnxruntime 경로를 아예 안 타게 하기 — **가능성 있음**
- 현재 크래시는 **모델 로드 시** 발생.
- Jev 를 **Python 사이드카에서만** 돌리고, agent(onnxruntime)의 음성 모델 로드는 비활성화하면
  앱은 뜰 수 있다. (단, OpenLive 의 기존 로컬 STT/TTS 기능 상실)

### D. 개발 모드(`pnpm desktop:dev`) — Intel 에서는 **같은 문제**

## 5. 현재 상태

```
/Applications/OpenLive.app  = 12/06 빌드 (Intel 에서 실행 불가)
```

되돌리려면 12/04 이전 앱 백업이 필요하다. 없으면 arm64 맥에서 재빌드해야 한다.

## 6. 재빌드 절차 (성공한 순서)

```bash
cd ~/openjavis
export PATH="$HOME/.cargo/bin:$PATH"
rustup target add aarch64-apple-darwin x86_64-apple-darwin
pnpm native:build          # ~2.5분
pnpm desktop:build:mac     # ~7분

pkill -f "OpenLive.app/Contents/MacOS/OpenLive"
rm -rf /Applications/OpenLive.app
cp -R apps/desktop/release/mac-universal/OpenLive.app /Applications/

cd "/Applications/OpenLive.app/Contents/Resources/services/jev"
bash install.sh
cp ~/openjavis/services/jev/.env .env && chmod 600 .env
```

## 7. Jev 쪽은 문제 없음 (독립 검증 완료)

Jev 는 앱과 별개로 **정상 동작**한다 (Python 3.12 + sherpa 한국어 + OpenRouter + edge-tts):

```
>> audio sent 3.5 s
<< {"text": "안녕하세요! 미나예요. 잘 지내셨어요? 어떤 이야기 나눌까요?", "audio": "/tts/..."}
```

즉 **Jev 통합 코드는 완성**됐고, 남은 것은 **Intel Mac 에서 Electron+onnxruntime 이
뜨지 않는 플랫폼 문제**뿐이다.
