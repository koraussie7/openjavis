# Lyra · 자리 복귀 후 작업 안내

이 폴더는 `/Users/brianyeon/CodeGPT/jev-interaction-clone`의 동기화본입니다. 3시간 러너 동안 아래 항목이 끝났습니다.

## ✅ 완료된 것
| # | 작업 | 검증 |
|---|---|---|
| 1 | 소스/설정/Dockerfile 동기화 | `ls -la` 확인 |
| 2 | `server/adapters.js` 601줄을 `server/adapters/{judge,llm,asr,tts,http,index}.js`로 분리 | `node --test` 7/7 통과 |
| 3 | `server/adapters.test.mjs` 추가 (네트워크 없이 회귀 검증) | session 테스트 8/8 + adapter 테스트 7/7 |
| 4 | `package.json`의 scripts에 test 항목 추가 (이전 작업) | OK |
| 5 | `.env`는 원본에서 복사 + 0600 권한 | OK |
| 6 | `docker-compose.yml`에 `openvoice` 서비스 추가 | OK |
| 7 | `scripts/ws-probe.mjs`, `scripts/ws-probe-long.mjs` WS 진단 도구 | REST/WS 검증됨 |

## ⚠️ 발견된 사실 (중요)
- **sim 모드에서 `tick()`이 line을 emit하지 못하는 케이스를 wire-probe로 확인**. 단, **원본 `jev-interaction-clone`에서도 동일하게 발생** — 어댑터 리팩터의 회귀가 아니라 **기존 동작 특성**입니다.
- 즉 자리 복귀 후 음성 대화 테스트는 **반드시 `JEV_MODE=llm` 또는 `full`로** 진행하셔야 합니다. sim 모드는 persona 카드 UI 확인용입니다.

## 🔑 자리 복귀 후 채워야 할 키
`.env` (chmod 600)에 다음을 채우세요:

```
OPENROUTER_API_KEY=sk-or-v1-...
# 선택: 자체 LLM endpoint 쓸 때만
# LLM_BASE_URL=https://openrouter.ai/api/v1
# LLM_MODEL=openai/gpt-4o-mini
# 선택: TTS 폴백
# ELEVENLABS_API_KEY=...
```

`OPENROUTER_API_KEY` 하나로 judge + LLM 둘 다 동작합니다.

## 🚀 자리 복귀 후 추천 시퀀스

### 1단계: sim 모드 — UI만 확인 (1분)
```sh
cd /Users/brianyeon/CodeGPT/jev-interaction-clone-2
npm test                       # 15/15 통과해야 정상
JEV_MODE=sim PORT=8089 node server/index.js &
open http://localhost:8089     # 페르소나 카드 10개 보이는지
```
확인할 것:
- 페르소나 카드(lyra/support/mira/...)가 정상 표시
- "Call" 버튼 클릭 시 orb가 켜지며 ready/persona/pace 수신
- (line은 안 와도 됨, 위 노트 참조)

### 2단계: LLM 모드 — 실제 텍스트 대화 (5분)
`.env`에 `OPENROUTER_API_KEY` 채우고:
```sh
JEV_MODE=llm PORT=8089 node server/index.js &
```
확인할 것:
- 사용자 입력 후 2~4초 안에 `line` 프레임 수신 (콘솔: `node scripts/ws-probe-long.mjs ws://localhost:8089/ws lyra 10000`)
- 페이지 우하단 transcript에 LLM 응답 표시
- 키가 없으면 `[adapters.llm] failed:` 가 아니라 `null` 반환하면서 persona YAML canned로 fallback

### 3단계: 마이크 권한 + Web Audio (10분)
- Chrome에서 마이크 권한 허용
- 페이지 orb가 입 모양에 맞춰 움직이는지 (decodePcm RMS)
- 실제 음성 발화 후 transcript에 partial → committed 흐름

### 4단계 (선택): OpenVoice 로컬 TTS (15분)
```sh
# 별도 터미널
cd /Users/brianyeon/CodeGPT/openvoice
./.venv/bin/python server/lyra_tts.py --server --port 9090 &
```
확인할 것:
- `curl http://localhost:9090/health` 200 (없으면 그냥 synthesized 호출 시도)
- 페이지 음성이 OpenVoice MP3/WAV로 바뀜 (확인: 네트워크 탭에서 base64 payload 길이가 ~수 KB 이상)

### 5단계 (선택): Docker compose 풀스택
```sh
docker compose up --build
```
- lyra-jev (8080), lyra-openvoice (9090) 둘 다 떠야 함
- `OPENVOICE_HOST_DIR` 환경변수로 다른 경로 override 가능

## 🧪 회귀 테스트 재실행
```sh
npm test
```
- `public/i18n.test.mjs` 7/7 (언어별 키 누락 / 동적 키 패밀리 검사 포함)
- `public/wav-utils.test.mjs` 4/4
- **총 11/11** — 이게 깨지면 어댑터 / i18n / YAML / 페르소나 회귀

> 참고: 위 "29/29" 표기는 `server/*.test.mjs`가 이 폴더에 아직 동기화되지 않았을 때의 숫자입니다.
> 현재 이 폴더에는 `public/*.test.mjs` 2개만 있고, `node --test 'server/*.test.mjs'`는 0개를 실행합니다.

## 🩹 2026-12-03 수정 내역 (clone-2가 아예 안 떠서 페이지가 빈 화면이던 문제)

증상: `http://127.0.0.1:8089`가 200을 주지만 상태가 "READY"로 고정, 오브/카드 미표시.

원인 3가지 (독립적):
1. **서버 크래시** — `server/adapters/toonstore.js`의 `import { createClient } from 'ioredis'`.
   ioredis 5.x는 CJS라 named ESM export가 없어 Node 22+에서 `SyntaxError`로 부팅 실패.
   → default import + `createClient` 폴백으로 수정.
2. **client.js가 strict mode에서 미선언 변수에 할당** — `health = h` (line 461)이
   `ReferenceError`를 던져 IIFE 전체가 중단. 카드 렌더/이벤트 와이어링/`setLang`이 모두 죽어
   151줄짜리 껍데기 HTML만 보였습니다. → `let selected, profiles, funOpen, health` 선언 추가.
   (`island.js`, `settings.js`, `personas.js`, `watch.js`, `wav-utils.js`는 모두 정상 로드 확인)
3. **i18n 키 누락** — `public/i18n.js`에 UI가 쓰는 키 48개 + 동적 키 패밀리
   (`d_`, `k_`, `l_`, `p_`, `r_`, `st_`, `why_`)가 전혀 없어 원시 키가 그대로 렌더됨.
   → en/zh/ko 각 204키로 보강, 회귀 테스트 2개 추가.

추가: 자막의 말하는 중 텍스트가 `Hi — I'm  Lyra` (이중 공백)로 보이던 문제 수정
(`agentCaption`에서 `joinLines`가 더하던 구분자를 이미 앞에 있는 잠재 공백과 중복 적용).

검증: 헤드리스 Chromium으로 en/zh/ko 3개 언어 + 셋업 시트 5스텝 + 실제 Call 세션
(ready→persona→pace→line(base64 tone 125KB)→decision→user→line→decision) 확인. 콘솔 에러 0.

## ⚠️ 현재 인프라 상태 (2026-12-03 기준)
- `launchctl list`의 `com.user.cloudflared.dd` (pid 78700)는 **다른 프로젝트 터널**입니다.
  `~/.cloudflared/dd-config.yml` ingress가 `pickle.privseai.com → 127.0.0.1:8797` 하나뿐.
- `:8080`/`:8081`은 nginx가 점유하고 있고 이 레포로 프록시하지 않습니다.
  → 이 레포는 **8089**로 띄우세요. `PORT=8080`으로는 `EADDRINUSE`가 납니다.
- `lyra.privseai.com`은 200을 주지만 mock 백엔드입니다(`judge:jev-cloud, llm/asr/tts:mock`).
  공개 도메인을 이 폴더로 연결하려면 별도 tunnel/ingress 추가 필요.

## 🧹 ad-hoc 스크립트 정리 (참고)
원본 `jev-interaction-clone/` 루트에 남아 있는 일회성 진단 스크립트들:
- `test_adapter_real.mjs`, `test_adapter_only.mjs`, `test_debug.mjs`, `test_node_tts.mjs`, `aai-probe.mjs`
- 모두 `import('./server/adapters.js')` 후 `tts()`/`createAsrStream()`을 한 번씩 호출하는 패턴 중복
- 자리 복귀 후 `scripts/probes/` 단일 진입점으로 통합 권장
- ⚠️ **`aai-probe.mjs`에 `ASSEMBLYAI_API_KEY` 평문 박혀 있음** — 키 회전 권장

## 📞 막히면
- `scripts/ws-probe.mjs`로 wire-shape 빠르게 확인
- `/tmp/lyra-server.log`에 서버 로그 떨어짐
- `server/data/profiles/`의 YAML이 깨졌으면 `/api/profiles`가 500 → 컨테이너 재시작

## 🔐 보안
- `.env`는 절대 Git에 커밋하지 말 것 (`.gitignore`에 들어있음)
- 키를 코드에 직접 박지 말 것 (`.env.keys.README.md` 참고)
- 자리 비울 때 서버 종료 권장: `kill %1` (jobs -l로 확인)

## 🔌 ESP32-S3 하드웨어 클라이언트 (Waveshare 1.85C)

브라우저 없이 Lyra와 음성으로 대화하는 펌웨어가 `firmware/esp32/`에 있습니다.
기본 타깃은 **Waveshare ESP32-S3-Touch-LCD-1.85C** (온보드 ES8311 스피커 DAC +
ES7210 마이크 ADC, 외부 배선 불필요). 같은 `/ws` 와이어 포맷(`start` → 200ms
PCM16 프레임 → `line` 재생)을 사용합니다.

```sh
# 1) 페르소나 id 확인
curl -s localhost:8080/api/profiles | jq -r '.[].id'

# 2) firmware/esp32/include/config.h 편집
#    WIFI_SSID / WIFI_PASSWORD / SERVER_HOST(맥 LAN IP) / SERVER_PORT / PERSONA_ID
#    V1 보드(PCM5101)면 WS_1_85C_REVISION 1, 그 외엔 기본값 2 유지

# 3) 서버 실행 후 빌드·플래시·모니터
JEV_MODE=llm PORT=8080 node server/index.js &
./scripts/esp32-flash.sh
```

- 부팅 시 자동 통화 시작, BOOT 버튼(GPIO0)으로 통화 시작/종료.
- 시리얼 로그에 `[codec] ES8311 ok` / `[codec] ES7210 ok` 가 보여야 정상.
- V1/V2 차이, 제네릭 ESP32-S3(INMP441+MAX98357A) 옵션, TLS 등 상세는
  [`firmware/esp32/README.md`](firmware/esp32/README.md) 참고.
- 컴파일 검증: `cd firmware/esp32 && pio run` (성공 시 `[SUCCESS]`).
