# OpenJavis 통합 감사 리포트 (2026-12-04)

대상: `~/openjavis` (원격 `koraussie7/openjavis`)
비교 기준: `https://github.com/katipally/openlive` (main, Apache-2.0)

---

## 1. 결론 요약

| 질문 | 답 |
|---|---|
| openlive를 100% 포크했나? | **아니다.** upstream 코드가 한 줄도 들어있지 않다. 포크 흔적(upstream remote/commit/packages/Next 앱)이 전혀 없다. |
| 어떤 오픈소스를 통합했나? | rvoip(Rust SIP/WebRTC), OmniRoute(npm AI 라우터), laya(PyPI 결정엔진) 3개를 "직접" 붙이려 한 흔적. ESPHome 펌웨어는 별개. |
| 통합이 제대로 됐나? | **아니다.** Node 서버는 기동 불가(문법/import 오류), Rust 브리지는 컴파일 실패(11 errors), laya는 프로토콜·API 계약 불일치. 실행되는 것은 ESPHome 펌웨어뿐. |
| git에 들어있나? | **아니다.** `.gitignore`가 `src/ public/ rust/ package.json`을 제외한다. 커밋 9개 전부 ESPHome/Wi-Fi/문서. 통합 코드는 전부 untracked. |

---

## 2. 출처(provenance)

- `git log`: 2026-12-04 생성, 커밋 9개. `f228106` 초기화 → ESP32 보드 설정, 이후 Wi-Fi 도구/문서만.
- `git ls-files`: `.gitignore`, README, `docs/`, `esp32/`, `tools/`뿐. `src/public/rust`는 추적 안 됨.
- `.gitignore:19-24`가 `node_modules/ package.json package-lock.json public/ rust/ src/ target/`를 제외 → **분석 대상 코드가 버전관리 밖**.
- upstream `katipally/openlive`: pnpm 모노레포 — `apps/web`(Next 16), `apps/desktop`(Electron), `services/agent`(Hono+tsx, sherpa-onnx/kokoro), `packages/{db,flow-store,harness,shared}`, `native/openlive-cu`(Rust). `NOTICE` = Copyright 2026 Yashwanth Reddy Katipally, Apache-2.0.
- openjavis에는 `LICENSE`/`NOTICE`/`THIRD_PARTY_NOTICES`가 **없다**.
- 유일한 "OpenLive" 잔재: `public/index.html:6` 제목, `:664` 대사, 그리고 `autotrading/package.json`(=upstream `apps/desktop/package.json` 헤더 복사본, `main.cjs`/Electron 소스는 없음).
- 결론: "포크+통합"이 아니라 **독립 스캐폴드에 OpenLive 브랜드 문자열만 얹은 상태**. OpenLive 코드를 실제로 복사했다면 Apache-2.0 §4(NOTICE 보존) 위반 소지.

---

## 3. 통합별 실제 상태

### 3.1 Node/Hono 백엔드 — 기동 불가

`node src/index.js` 실행 시 첫 줄에서 즉시 실패:

- `src/index.js:1` `import "jsr:@hono/node-server"` → Node 26: `ERR_UNSUPPORTED_ESM_URL_SCHEME (jsr:)`.
- `:2` `import Hono from "hono"` → hono에 default export 없음(named `Hono`). `new Hono()` TypeError.
- `:3` `import { enableCors } from "hono/cors"` → 실제 export는 `cors`.
- `:4` `import routes from "./routes"` → ESM 디렉터리 import `ERR_UNSUPPORTED_DIR_IMPORT`.
- `:73` `new WS(...)` / `WS.OPEN` → `WS` import 없음 → ReferenceError.
- `:129` `app.use("/api", routes)` → `routes`는 핸들러 객체. Hono 미들웨어가 아님.
- `:140-143` `export default { port, fetch }`만 있고 `@hono/node-server`의 `serve()` 호출이 **없다** → import를 고쳐도 서버가 리슨하지 않음.

`src/routes/index.js:8-16`은 각 라우트의 default를 spread하는데, 이들도 `handle` import 오류로 로드 불가.

`src/routes/bridge.js`:
- `:1` `import { handle } from "hono/factory"` → 존재하지 않는 export(확인: hono/factory exports `Factory, createFactory, createMiddleware`).
- `:19,21,23` ESM(`"type":"module"`)에서 `require(...)`, `__dirname` 사용 → ReferenceError.
- `:135` `return c.json({ status "sent" });` → **문법 오류**(`node --check` 실패). 이 파일 하나로 서버 전체 로드 실패.
- `:95` `ws://localhost:9000`에 접속하지만 Rust 쪽은 리스너를 열지 않음 → 항상 실패.

`src/routes/omniroute.js`:
- `:4` `handle` 부재로 import 실패.
- `:9` 기본 baseURL `https://api.omniroute.ai/v1` → OmniRoute는 **로컬 CLI/프록시**(npm bin `omniroute`)이며 OpenAI 호환 로컬 엔드포인트를 띄우는 구조. 클라우드 도메인 호출은 오구성.
- npm: `omniroute@^3.8.54` **미설치**(`npm ls` UNMET, `package-lock`에 0건). 실제로는 한 번도 연결된 적 없음.

`src/routes/session.js, stt.js, tts.js, agent.js, assistant.js, model.js`: 어디에서도 import되지 않는 죽은 목(mock) 코드.

### 3.2 laya (PyPI 결정엔진) — 계약 전면 불일치

`laya_bridge.py`:
- `:41` `laya.Agent(model=default_model)` → `laya.Agent` 시그니처는 `model_id_or_path` (Vapi 아님, 키워드 `model` 없음) → TypeError.
- `:102-103` `choice` 질문에 `criteria` 누락 → laya가 `ValueError`(choice는 criteria 필수). `audio=` 키워드는 laya 0.5.12에 없음(system_one은 text/dict/list만).
- `:115-117` 응답에서 `probability`, `abstain`, `prediction_set`, 최상위 `unbound`를 읽지만 laya는 `choice, probabilities, confidence, answer_confidence, action`만 반환 → 항상 0.0/False/[].
- `:172-186` `_determine_route`가 파라미터에 없는 `unbound` 참조 → **NameError**(호출마다).
- `:266-295` `__main__`이 `test`만 처리, `--ipc` 분기 없음. Node는 `--ipc`로 띄움 → 사용법 출력 후 종료.
- `:322` IPC가 `cmd`를 읽는데 Node는 `{id, method, args}` 전송.
- IPC 응답에 `id`를 싣지 않는데 Node는 `msg.id`로 매칭 → 모든 요청이 **영원히 pending**.
- `:352-353` `_run_ipc`가 `bridge.start()` 호출하나 그런 메서드 없음 → AttributeError.

`src/routes/layabridge.js`:
- `:44` `spawn(python3, ["-u", script, "--ipc"])` → 위 `--ipc` 미구현.
- `:84` 시작 직후 `ready=true` (실제 헬스체크 아님).
- `:164` `call("classify_intent", {...})` → python은 `cmd` 필요.
- `:183-184` `process_audio_decision`에 `audio_b64` 전달 → python은 `audio`(base64) 기대.
- 프로토콜 `id` 불일치(위)로 REST `/api/laya/*`는 500 또는 무한 대기.

### 3.3 rvoip (Rust SIP/WebRTC/Vapi) — 컴파일 실패

`cargo check --offline` 결과: **11 errors**, 5 warnings. 주요:

- `rust/src/main.rs:21` `Orchestrator::new().await?` → `new(config: Config)` 동기 함수. `await` 불가(`Arc<Orchestrator>`는 Future 아님).
- `:30` `rvoip_sip::...` → `rvoip_sip`는 직접 의존성 아님. `rvoip::sip::EndpointProfile`.
- `:33` `endpoint.name()` → `Endpoint`에 `name()` 없음(빌더에만 있음).
- `:36-40` `VapiConfig { api_key, assistant, call_options }` → 실제 필드는 `api_key: Option<VapiApiKey>, api_base: Url, http_timeout, ...`(약 21개). `assistant`/`call_options` 필드 없음, `Default` 없음.
- `:37` `VapiApiKey::from(...)` → `From` impl 없음. `VapiApiKey::new(...) -> Result`.
- `:39` `VapiCallOptions::default()` → 없음. `VapiCallOptions::new(assistant)`.
- `:44` `orchestrator.attach_vapi(...)` → rvoip 0.5.2 전체에서 **존재하지 않는 메서드**(grep 0건). Vapi는 `VapiAdapter::new(config)`로 직접 다룸.
- `:58-63` 무한 루프 뒤 `Ok(())` 도달 불가 경고.
- `Cargo.toml`: `rvoip-harness` 미사용 경고. `rust/target/debug/openjavis-rust` 바이너리 없음 → Node 브리지가 spawn할 대상도 없음.

즉 rvoip 통합은 API 문서를 환각한 수준으로, 0.5.2 API와 맞지 않는다.

### 3.4 공개 UI — 순수 목업

`public/index.html`:
- `:664-665` `addTranscript '...'` — **괄호 누락 문법 오류**(추출 후 `node --check` 실패). 스크립트 전체 실행 불가.
- `:6` "OpenLive — OpenJavis Integration", `:664` "OpenLive와 OpenJavis가 연결되었습니다" — 실제 백엔드 호출은 없음(`fetch`/`WebSocket` 0건). 표시용 목업.
- `getElementById('laya-thinking-overlay')` 참조하지만 해당 id 엘리먼트 없음.
- upstream `apps/web`(Next/React)와 무관한 단일 HTML.

### 3.5 ESPHome 펌웨어 — 유일하게 실제 동작

`esp32/waveshare-audio.yaml`은 ESPHome 2026.11.2로 110 서버에서 컴파일 성공(README/`docs/build-110.md`). 통합 대상 3종과는 별개 계층이며, 이 부분만 실측 근거가 있다.

---

## 4. 문서와 실제의 괴리

- `README.md:24` "laya 통합 ✅ 결함 모두 수정됨 — `__dirname`→`import.meta.dirname`, `handle` named export, aggregator 추가"
  - 실제: `bridge.js`/`omniroute.js` 여전히 존재하지 않는 `handle` import, `bridge.js`는 문법 오류, aggregator는 디렉터리 import 실패. **수정됐다는 주장 3건 모두 거짓.**
- `README.md:103` `POST /api/laya/decision` → 실제 라우트는 `/api/laya/classify` 등. 문서의 curl은 404.

---

## 5. 수정안 (우선순위)

### P0 — "기동"부터 되게

1. `src/index.js`를 표준 Node Hono로 재작성:
   ```js
   import { serve } from "@hono/node-server";
   import { Hono } from "hono";
   import { cors } from "hono/cors";
   import { WebSocketServer } from "ws";
   const app = new Hono();
   app.use("*", cors({ origin: "*" }));
   // routes...
   const server = serve({ fetch: app.fetch, port });
   const wss = new WebSocketServer({ server, path: "/ws" });
   ```
   `jsr:` 제거, default import 제거, `enableCors`→`cors`, `WS` import, `app.use("/api", routes)` 제거(각 라우터를 `app.route()`로 마운트).
2. `bridge.js`: ESM에 맞게 `import path from "node:path"`, `import { existsSync } from "node:fs"`, `import { spawn } from "node:child_process"`, `import.meta.dirname` 사용. `:135` 문법 수정. `hono/factory`의 `handle` 제거(평범한 `async (c) => ...`면 충분).
3. `omniroute.js`: `handle` 제거. OmniRoute는 **로컬 실행**(`npx omniroute` 또는 설치 후 로컬 OpenAI 호환 URL)으로 바꾸고, `package-lock`에 실제 의존성 추가하거나 모듈 삭제.
4. 죽은 목(`session/stt/tts/agent/assistant/model.js`)은 삭제하거나 실제 라우터로 연결.

### P0 — laya 계약 정합

1. `laya_bridge.py:41` → `laya.Agent(default_model)` (또는 `laya.load(...)`).
2. `choice` 질문에 `criteria` 추가(필수). `audio=` 제거 — 오디오는 별도 STT 후 텍스트로 넣거나, laya의 지원 입력형(dict/list)으로 변환.
3. 응답 매핑을 실제 필드로: `choice`, `probabilities[choice]`, `answer_confidence`, `confidence`. `abstain`/`prediction_set`/`unbound`는 laya 0.5.12에 없으므로 자체 임계값 로직으로 대체.
4. `_determine_route`에서 `unbound` 인자 추가 또는 참조 제거(NameError 해소).
5. IPC 정합: Node/Python 중 한쪽으로 통일. 권장은 Python이 `{id, method, args}`를 받고 `{id, ok, data}`로 응답. `__main__`에 `--ipc` 분기 추가 후 `asyncio.run(_run_ipc(...))`. `bridge.start()` 제거.
6. `classifyAudioIntent`의 `audio_b64`를 `audio`로 맞추고 base64 디코드 경로 확인.

### P0 — rvoip

택1:
- (a) rvoip 0.5.2 API에 맞게 재작성: `Orchestrator::new(Config::default())`, `rvoip::sip::{EndpointBuilder, EndpointProfile}`, `VapiAdapter::new(VapiConfig{...})?`, `VapiApiKey::new(env::var(...)?)?`, `VapiCallOptions::new(VapiAssistant::saved("..."))`. `attach_vapi` 삭제. 실제 WS/TCP 리스너(:9000) 구현 또는 Node는 stdio로 spawn하고 `BridgeMessage` JSON을 사용.
- (b) 텔레포니 브리지가 요구사항이 아니면 Rust 디렉터리와 관련 라우트를 제거하고 ESPHome+로컬 STT/TTS로 단순화.

### P1 — UI/문서/거버넌스

1. `public/index.html` 문법 수정(괄호), 없는 id 제거, 백엔드 호출(fetch/ws) 실제 연결 또는 목업임을 명시.
2. `.gitignore`에서 `src/ public/ rust/ package.json` 제외 해제 → 통합 코드를 커밋. (현재는 재현 불가)
3. OpenLive 코드/브랜드를 유지하려면 `LICENSE`(Apache-2.0) + `NOTICE`(upstream 저작권) 추가. 실제 코드 복사가 없다면 "OpenLive" 명칭/제목 제거 또는 "비공식·무관" 명시.
4. README의 "결함 모두 수정됨" 및 `/api/laya/decision` 문구 정정.

---

## 6. 검증 근거 (재현)

- `node src/index.js` → `ERR_UNSUPPORTED_ESM_URL_SCHEME (jsr:)`
- `node --check src/routes/bridge.js` → `SyntaxError: Unexpected string` (`{ status "sent" }`)
- `node -e "import('hono/factory')..."` → `handle` export 없음
- `node -e "import('./src/routes')..."` → `ERR_UNSUPPORTED_DIR_IMPORT`
- `npm ls` → `UNMET DEPENDENCY omniroute@^3.8.54`
- `cd rust && cargo check --offline` → exit 101, 11 errors (E0433/E0061/E0277/E0560/E0599 등)
- laya 0.5.12 wheel 검사: `predict = system_one`, `Agent.__init__(model_id_or_path=...)`, choice는 `criteria` 필수, 반환 필드에 `abstain/prediction_set/unbound` 없음
- `rvoip-0.5.2` 소스 grep: `attach_vapi` 0건, `VapiConfig`에 `assistant`/`call_options` 필드 없음, `Orchestrator::new(config)` 동기
- `diff .openjavis-staging/wifi-direct.sh ~/openjavis/tools/wifi-direct.sh` → 동일(스테이징은 사본)
