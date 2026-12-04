# OpenJavis 통합 코드 플랜 (2026-12-04, Phase 재배열판)

범위: 아래 레포를 **하나의 모노레포**로 수용하고, 아직 통합되지 않은 레포까지 같은 규약으로 편입할 수 있게 만든다.

- `Villain20000/CursorClone` — Electron + React + Monaco IDE + Express/Prisma 백엔드
- `ComposioHQ/awesome-claude-skills` — 에이전트 스킬 카탈로그
- 기존 미통합/부분통합: `katipally/openlive`(참조), rvoip, OmniRoute, laya, ESPHome

> 전제: 이 문서는 **계획**이다. 코드 이동/수정은 Phase별로 별도 커밋한다.

---

## 0. Phase 순서를 바꾼 이유

스킬 카탈로그(awesome-claude-skills)는 **앱 런타임/빌드 의존성이 아니다**. `SKILL.md` 디렉터리 모음이고, composio 832개는 `requires: mcp:[rube]` 원격 의존이다. 반면 CursorClone 트리(`src/`, `electron/`, `backend/`)와 스킬 디렉터리 사이에는 import/빌드 연결이 **없다(실측)**.

따라서 실행 가능한 통합을 먼저 확보하도록 순서를 재배열한다.

```text
Phase 0 거버넌스  ──(필수 선행)──▶ Phase 1 에디터 ──▶ Phase 2 AI 라우팅 ──▶ Phase 3 laya
                                                              │
                                                              ▼
                                          Phase 4 스킬(후순위)  Phase 5 rvoip  Phase 6 openlive 참조
```

- **Phase 0은 생략 불가**: 통합 코드가 `.gitignore`로 untracked, CursorClone 루트 LICENSE 부재, 포트 3000 충돌.
- **Phase 1(스킬)은 후순위로 이동**: 에디터/ai-provider/laya를 막지 않는다.
- "최소 실행 통합" = Phase 0 → 1 → 2.

---

## 1. 실측 요약 (플랜의 근거)

| 레포 | 실체 | 라이선스 실측 | 규모/특징 |
|---|---|---|---|
| `Villain20000/CursorClone` | Electron+React+Monaco 에디터 + Express/Prisma/WS 백엔드 | `package.json`은 **MIT**, 그러나 **LICENSE 파일 없음** | React18/Vite6/Electron33/TS5.7, Prisma5.22+Postgres, Ollama 직결, 22개 렌더러 파일, 17개 백엔드 파일 |
| `ComposioHQ/awesome-claude-skills` | 실행 앱 아님. `SKILL.md` 864개 카탈로그 | **루트 LICENSE 파일 없음**; README는 Apache-2.0 배지, 스킬 13개에 `LICENSE.txt`(Apache-2.0) | 큐레이션 스킬 30개 + `composio-skills/` 832개(각 `requires: mcp:[rube]`), `.claude-plugin/marketplace.json` |
| `katipally/openlive` | pnpm 모노레포(Next 웹 + Electron + Hono agent + Rust native) | Apache-2.0 + `NOTICE` | 참조용. 현재 OpenJavis에 코드 0줄 |
| rvoip (crates) | Rust SIP/WebRTC/Vapi | **확인 필요** | 현재 rust 브리지 컴파일 실패 11 errors |
| omniroute (npm) | 로컬 AI 라우터 CLI | **확인 필요** | 미설치(UNMET), 클라우드 URL 오구성 |
| laya (PyPI 0.5.12) | 비-자기회귀 결정엔진 | Apache-2.0 (PyPI classifier) | 현재 Node IPC 계약 불일치 |
| ESPHome 펌웨어 | 보드 펌웨어 | ESPHome 라이선스 | **유일하게 동작**(2026.11.2 컴파일 성공) |

핵심 제약:
- CursorClone은 **Postgres/Prisma**를 요구한다. OpenJavis의 기존 Hono 레이어와 **포트 3000이 충돌**한다(openlive web도 3000, agent는 8787).
- awesome-claude-skills는 "복사해서 쓰는 스킬 디렉터리"이지 앱이 아니다. **832개 전부 vendor하면 저장소가 오염**되고, 대부분 Rube MCP 종속이라 오프라인에서 무용하다.
- CursorClone/awesome-claude-skills 모두 **루트 LICENSE 파일 부재** → 배포 전 보완 필요.

---

## 2. 통합 원칙

1. **앱은 격리, 계약은 통일**: 각 서브시스템은 독립 워크스페이스(자체 의존성/빌드). 경계는 HTTP/WS/JSON IPC 계약으로만 연결.
2. **vendor는 최소·추적**: 외부 레포는 commit SHA를 고정해 `vendor/`에 넣거나, 스킬은 "선별 복사"만 한다. 전량 미러 금지.
3. **라이선스 우선**: 각 vendor 항목마다 LICENSE/NOTICE 사본 + 출처 표기. 루트 `NOTICE`에 상속.
4. **실행 가능한 것만 통합**: 컴파일/기동 검증을 통과한 레이어만 `integrated`로 승격. 나머지는 `reference`/`planned`.
5. **단일 AI 경로**: Ollama/OpenAI/OmniRoute를 하나의 provider 어댑터로 수렴. 클라우드 가정 제거.
6. **텍스트 계약 우선**: laya 같은 결정엔진은 텍스트 입력만 받는다. 오디오는 STT를 거친다.
7. **무의존 레이어는 후순위**: 스킬 카탈로그처럼 빌드 그래프에 없는 것은 실행 통합이 끝난 뒤 붙인다.

---

## 3. 목표 모노레포 구조

```text
openjavis/
├── package.json                 # pnpm workspace root (private)
├── pnpm-workspace.yaml
├── LICENSE                      # 프로젝트 자체 라이선스
├── NOTICE                       # vendor 저작권/출처 (상속)
├── INTEGRATIONS.md              # 모든 레포의 편입 상태 레지스트리 (8장)
├── docs/
│   ├── integration-plan-2026-12-04.md
│   └── integration-audit-2026-12-04.md
├── apps/
│   ├── editor/                  # CursorClone (Electron+React+Monaco)
│   │   ├── electron/  src/  shared/  backend/
│   │   └── LICENSE              # MIT 본문 보완
│   ├── web/                     # (선택) openlive web 참조 구현
│   └── voice/                   # 기존 openjavis Node/Hono 백엔드 정리본
├── packages/
│   ├── ai-provider/             # Ollama/OpenAI/OmniRoute 공통 어댑터
│   ├── laya-bridge/             # Python IPC 어댑터 (계약 수정본)
│   ├── shared/                  # 공통 타입/계약 (CursorClone shared/types.ts 확장)
│   └── skills/                  # [후순위] awesome-claude-skills 선별 복사 + 로더
│       ├── curated/             # 30개 큐레이션 스킬
│       ├── marketplace.json
│       └── loader.ts
├── vendor/
│   ├── awesome-claude-skills/   # (선택) 서브모듈, SHA 고정
│   └── openlive/                # (선택) 참조용, SHA 고정
├── firmware/                    # ESPHome (현 esp32/)
└── tools/
```

선택 근거: openlive가 pnpm 워크스페이스이므로 **pnpm**으로 통일. CursorClone의 `npm`/`workspace:*` 충돌은 `apps/editor`를 자체 lockfile로 격리해 흡수한다.

---

## 4. 통합 매트릭스

| 소스 | 계층 | 편입 방식 | 목표 상태 | Phase |
|---|---|---|---|---|
| CursorClone renderer/electron | 에디터 UI | `apps/editor/`로 이식, MIT LICENSE 보완 | `integrated` | **1** |
| CursorClone backend (Express/Prisma) | 인증/파일동기화/AI프록시 | 두 안 중 택1: (A) 그대로 별도 서비스(Postgres) (B) Hono+SQLite로 재구현 | `planned` | **1** |
| CursorClone collaboration WS | 실시간 협업 | `apps/editor/backend` 유지, 포트 분리 | `planned` | **1** |
| omniroute | AI 라우팅 | `packages/ai-provider`로 흡수, 로컬 실행 | `planned` | **2** |
| laya | 결정엔진 | `packages/laya-bridge` 계약 수정 | `planned` | **3** |
| awesome-claude-skills (curated 30) | 스킬 | `packages/skills/curated/`로 선별 복사 + 로더 | `integrated` | **4** |
| awesome-claude-skills (composio 832) | 스킬(원격) | 전량 vendor 금지. `marketplace.json` 참조 + Rube MCP opt-in | `reference` | **4** |
| rvoip | 텔레포니 | 어댑터 뒤로 격리, 0.5.2 API로 재작성 또는 제거 | `planned` | **5** |
| openlive | 참조 | `vendor/openlive` 서브모듈(SHA) + NOTICE. 포크 아님 | `reference` | **6** |
| ESPHome | 펌웨어 | 현 위치 유지(격리) | `integrated` | — |

---

## 5. 공통 계약 (경계면)

### 5.1 Skill manifest
```jsonc
// packages/skills/manifest.schema.json (요약)
{
  "name": "string (slug)",
  "description": "string",
  "license": "SPDX or 'see LICENSE.txt'",
  "requires": { "mcp": ["rube"] },   // 선택
  "source": { "repo": "...", "commit": "...", "path": "..." }
}
```
로더 규칙: `SKILL.md` frontmatter(`name`, `description`, `license`, `requires.mcp`)를 파싱, `requires.mcp`는 **MCP 가용 시에만 노출**.

### 5.2 AI provider (Ollama/OpenAI/OmniRoute 통합)
```ts
// packages/ai-provider/src/index.ts
export interface ChatRequest { messages: Msg[]; model?: string; temperature?: number; maxTokens?: number; }
export interface ChatChunk { delta: string; done: boolean; }
export interface AIProvider {
  id: "ollama" | "openai" | "omniroute";
  health(): Promise<boolean>;
  listModels(): Promise<string[]>;
  chat(req: ChatRequest): AsyncIterable<ChatChunk>;
}
```
CursorClone의 `electron/main.ts` Ollama 프록시·`backend/src/routes/ai.ts`·OpenJavis `omniroute.js`를 **이 인터페이스 뒤로** 통일. 클라우드 `api.omniroute.ai` 가정 삭제.

### 5.3 Editor IPC (CursorClone 재사용)
`apps/editor/shared/types.ts`의 `IPC` 채널 상수를 그대로 계약으로 승격. preload 노출 API(`window.cursor`)는 유지.

### 5.4 Voice/decision
```text
audio → STT(text) → laya-bridge(text) → route(auto|review|abstain) → TTS
```
laya는 **text-only**. `criteria` 필수, 반환 필드는 `choice/probabilities/answer_confidence`만 사용.

---

## 6. 단계별 실행 계획 (재배열)

### Phase 0 — 거버넌스/기반 (선행 필수, 생략 불가)
- [ ] 루트 `LICENSE`, `NOTICE`, `INTEGRATIONS.md` 생성.
- [ ] `.gitignore`에서 `src/ public/ rust/ package.json package-lock.json` 제외 해제 (현재 통합 코드가 전부 untracked).
- [ ] `pnpm-workspace.yaml` 도입, 기존 npm lock은 `apps/voice`에 한정 보존.
- [ ] 포트 예약표 고정: web=3000, agent/voice=8787, editor-backend=3100, collab-ws=3101, rvoip-ws=9000.
- 수용 기준: `git status`에서 통합 코드가 추적됨, `pnpm -v` 동작, 포트 충돌 0.

### Phase 1 — 에디터 레이어 (CursorClone)  ← 이전 Phase 2
- [ ] `apps/editor/`로 이식. `package.json`에 명시된 MIT의 **실제 LICENSE 파일 추가**(법적 공백 해소) + 원저작자 표기.
- [ ] `pnpm --filter editor typecheck` (`tsc -b --noEmit`) 통과 확인.
- [ ] 헤드리스 환경 검증은 `npx vite build`로 대체(Electron은 GUI 필요 — AGENTS.md 명시).
- [ ] `apps/editor/backend` 포트 3100으로 이동. Postgres/Prisma 유지 여부 결정(12장 Q2).
- 수용 기준: typecheck/build 통과, `apps/editor`가 루트 워크스페이스 빌드에서 분리 성공.
- 의존성: 없음(스킬 레이어 불필요).

### Phase 2 — AI 라우팅 통합 (OmniRoute 흡수)  ← 이전 Phase 3
- [ ] `packages/ai-provider`에 `ollama`, `openai`, `omniroute` 구현.
- [ ] `omniroute`는 **로컬 실행 전제**(`npx omniroute`)로 baseURL `http://127.0.0.1:<port>/v1`, 클라우드 URL 제거.
- [ ] CursorClone `ai.ts`, OpenJavis `omniroute.js`, Electron Ollama 프록시를 어댑터로 치환.
- [ ] `omniroute`를 lockfile에 실제 추가하거나, 미사용 시 모듈 삭제.
- 수용 기준: provider health 3종, stream chat 동작, fallback 순서 로그.
- 의존성: Phase 1(에디터의 AI 호출 지점 확정 후 치환).

### Phase 3 — laya 결정엔진 (계약 수정)  ← 이전 Phase 4
- [ ] `laya.Agent(model=...)` → `laya.Agent(model_id_or_path)`.
- [ ] choice 질문에 `criteria` 필수 추가, `audio=` 제거(텍스트만).
- [ ] 응답 매핑을 `choice/probabilities/answer_confidence`로 정정, `abstain/prediction_set/unbound`는 임계값 로직으로 대체.
- [ ] IPC 단일 계약: `{id, method, args}` → `{id, ok, data|error}`. Python `__main__`에 `--ipc` 분기 추가, `bridge.start()` 제거.
- 수용 기준: `python laya_bridge.py --ipc`에 요청 1건 왕복, REST `/api/laya/classify` 200.
- 의존성: Phase 2(AI provider를 경유해 텍스트 입력 확보).

### Phase 4 — 스킬 레이어 (awesome-claude-skills)  ← 이전 Phase 1, **후순위**
- [ ] `packages/skills/curated/`에 30개 큐레이션만 복사, 각 `LICENSE.txt` 보존.
- [ ] `marketplace.json`에서 composio 832개는 **참조 항목으로만** 유지(파일 복사 안 함).
- [ ] `loader.ts`: frontmatter 파서 + `requires.mcp` 게이팅 + 중복 name 검출.
- [ ] 루트 `NOTICE`에 ComposioHQ 저작권/원문 경로 기록.
- 수용 기준: 로더가 30개를 파싱, MCP 미설정 시 composio 스킬 비노출, 라이선스 누락 0.
- 의존성: **없음(빌드/런타임 무관)** → 그래서 후순위. Phase 1~3과 병행 가능.
- 주의: 루트 LICENSE 부재이므로 **선별 스킬의 LICENSE.txt를 반드시 동봉**하고, 원저작자 표기 유지.

### Phase 5 — 텔레포니 (rvoip)
- [ ] 택1: (A) 0.5.2 API로 재작성 — `Orchestrator::new(Config::default())`, `rvoip::sip::*`, `VapiAdapter::new(VapiConfig{...})`, `VapiApiKey::new`, `VapiCallOptions::new`, `attach_vapi` 삭제. (B) 요구사항 아니면 Rust/라우트 제거.
- [ ] Rust ↔ Node는 stdio `{action,payload}` JSON으로 고정(현 `ws://localhost:9000` 미구현).
- 수용 기준: `cargo check` 0 errors, Node 기동 시 브리지 handshake 로그.
- 의존성: Phase 2(오디오는 STT→text 경로 재사용).

### Phase 6 — openlive 참조 편입 (선택)
- [ ] `vendor/openlive` 서브모듈(SHA 고정). Apache-2.0 `LICENSE`+`NOTICE` 루트로 상속.
- [ ] 실제 코드 복사는 하지 않음(포크 아님). 필요한 패턴만 문서로 인용.
- 수용 기준: `INTEGRATIONS.md`에 SHA/라이선스 기록, 루트 NOTICE 반영.
- 의존성: 없음(참조 전용).

---

## 7. 의존성/버전 매트릭스 (충돌 관리)

| 앱 | 핵심 스택 | Node | 격리 이유 |
|---|---|---|---|
| apps/editor | React18, Vite6, Electron33, Monaco, Prisma5 | 22+ | Electron/네이티브, Postgres |
| apps/web (참조) | React19, Next16 | 22.13+ | React19 ↔ React18 동시 불가 → 별도 앱 |
| apps/voice | Hono4, ws8 | 22+ | 기존 백엔드 |
| packages/* | TS, 로더/어댑터 | 22+ | 순수 JS/TS |

원칙: 앱별 lockfile 허용, 루트는 dev 툴만. React 18/19는 **워크스페이스 분리로만** 공존.

---

## 8. 미통합 레포 수용 규약 (핵심)

어떤 레포든 아래 레지스트리에 등록되면 수용 가능하다.

```yaml
# INTEGRATIONS.md (frontmatter 형태 예시)
- name: Villain20000/CursorClone
  url: https://github.com/Villain20000/CursorClone
  commit: <SHA>                 # 고정
  license: MIT                  # package.json 기준, LICENSE 파일 보완 필요
  layer: editor
  mode: copy | submodule | reference
  status: integrated | planned | reference | rejected
  port: 3100
  notes: Postgres/Prisma, Electron GUI 필요

- name: ComposioHQ/awesome-claude-skills
  url: https://github.com/ComposioHQ/awesome-claude-skills
  commit: <SHA>
  license: UNKNOWN(root) / Apache-2.0(skills)
  layer: skills
  mode: copy (curated only) | reference (composio)
  status: planned
  phase: 4
  notes: 빌드/런타임 무관, 후순위
```

규칙:
- `status`가 `integrated`가 아니면 빌드 그래프에 포함하지 않는다.
- `mode: reference`는 코드 복사 금지, 문서 인용만.
- `license`는 실제 파일/표기 기준. 불명이면 `UNKNOWN`으로 두고 배포 차단.
- 새 레포 추가 = INTEGRATIONS.md 1개 항목 + 디렉터리(또는 서브모듈) + LICENSE/NOTICE. 그 외 절차 없음.

---

## 9. 리스크 & 라이선스

| 리스크 | 영향 | 완화 |
|---|---|---|
| CursorClone LICENSE 파일 부재 | 재배포 불가 | Phase 1에서 MIT 본문 추가 + 원저작자 표기 |
| awesome-claude-skills 루트 LICENSE 부재 | 스킬별 표기 누락 시 위반 | Phase 4에서 선별 복사 + `LICENSE.txt` 동봉, NOTICE 기록 |
| composio 832개 전량 vendor | 저장소 비대·Rube 종속 | Phase 4에서 참조만, MCP opt-in |
| Postgres/Prisma 도입 | 운영 복잡도↑ | Phase 1에서 SQLite/Hono 대안 비교 후 결정 |
| React18/19 혼재 | hoisting 충돌 | 앱별 lockfile/워크스페이스 분리 |
| rvoip API 불일치 | 빌드 실패 | Phase 5에서 재작성 또는 제거 |

---

## 10. 검증 명령 (수용 기준 체크리스트)

```bash
# 구조
pnpm -w -r list --depth -1

# 에디터 (Phase 1)
pnpm --filter editor typecheck
pnpm --filter editor build          # Electron 실행 불가 환경에서는 여기까지

# AI provider (Phase 2)
curl -s localhost:8787/health
curl -s localhost:3100/health

# laya IPC (Phase 3)
printf '%s\n' '{"id":1,"method":"get_calibration_stats","args":{}}' | python3 laya_bridge.py --ipc

# 스킬 (Phase 4)
node -e "require('./packages/skills/loader').loadAll()"

# Rust (Phase 5 이후)
cargo check --manifest-path rust/Cargo.toml

# 라이선스
test -f LICENSE && test -f NOTICE && echo ok
```

---

## 11. 롤백

- Phase는 **독립 브랜치/커밋**으로 수행. 실패 시 해당 Phase만 revert.
- `vendor/`는 서브모듈 SHA 고정이라 되돌리기 쉬움.
- 포트/워크스페이스 변경은 Phase0 단일 커밋으로 분리해 일괄 revert 가능.
- Phase 4(스킬)는 빌드 그래프와 분리되어 있어 revert가 다른 Phase에 영향 없음.

---

## 12. 결정 필요 (권장 기본값)

1. **워크스페이스 도구**: pnpm 유지(권장) vs npm 전환 — openlive 호환 위해 pnpm 권장.
2. **CursorClone 백엔드**: (A) Express/Prisma 별도 서비스 유지(권장, 변경 최소) vs (B) Hono+SQLite 재구현(운영 단순).
3. **composio 스킬**: 참조만(권장) vs 선별 vendor.
4. **rvoip**: 재작성(권장, 텔레포니 필요 시) vs 제거(불필요 시).
5. **openlive**: 참조만(권장) vs 실제 포크(라이선스/NOTICE 동반 필수).

> 위 기본값 기준 실행 순서: **Phase 0 → 1 → 2 → 3** 가 "실행 가능한 최소 통합"이며,
> **Phase 4(스킬)** 는 언제든 병행 가능하도록 마지막 실행 블록에 배치했다.
