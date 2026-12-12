# OpenJavis 통합 플랜 — OpenLive 우선(OpenLive-first) (2026-12-04)

**결정: OpenLive(`katipally/openlive`)를 메인 베이스로 100% 가져오고, 나머지는 OpenLive가 이미 가진 확장점에만 붙인다. 메인 UI(홈/모드 스위치/라이브 독/설정 셸)는 OpenLive와 동일하게 유지한다.**

> 전제: 이 문서는 **계획**이다. 각 Phase는 별도 커밋/PR로 수행한다.

---

## 0. 왜 "OpenLive 우선"인가 (실측 근거)

- OpenLive는 **이미 우리가 필요로 하는 것의 대부분을 내장**한다:
  - 에이전트 스킬 시스템(`SKILL.md` 파서/카탈로그/가져오기/설정 UI)
  - 15개 프로바이더 레지스트리(Ollama 로컬, OpenAI 호환 포함)
  - 파일/워크스페이스 도구, 체크포인트, MCP 커넥터, 음성 파이프라인(Whisper/Kokoro/Sherpa)
  - `node:sqlite`(Node ≥22.13 내장) — **외부 DB 불필요**
- 현재 `~/openjavis`의 Node/Hono 스캐폴드와 `public/index.html` 목업은 OpenLive가 **대체**한다. 폐기 대상.
- 따라서 "다른 코드를 OpenLive에 맞춰 통합"이 "OpenLive를 다른 코드에 맞춰 고치기"보다 변경량·위험이 모두 작다.

OpenLive 실측: pnpm@11.27.1, Node ≥22.13, 16MB. `apps/{web,desktop}`, `packages/{db,flow-store,harness,shared}`, `services/agent`, `native/{openlive-cu,ol-input}`.
Web: Next 16 + React 19.3 + Tailwind 4 + motion 13 + zustand 5 + tanstack query 5.

---

## 1. 통합 원칙

1. **OpenLive 100% 베이스**: 포크 후 upstream remote 유지. 모든 추가는 패치로.
2. **메인 UI 동일**: 홈/`ModeSwitch`(chat·flow·dictate)/`LiveDock`/`SettingsPage`/`Orb`의 시각·구조를 바꾸지 않는다.
3. **UI 확장은 OpenLive 패턴으로만**: 새 화면은 `apps/web/src/components/ui` 프리미티브 + Tailwind 토큰 + `SettingsPage` 탭 구조를 사용. 커스텀 디자인 시스템 도입 금지.
4. **확장점 우선**: 새 패키지/서버를 만들기 전에 OpenLive의 기존 확장점(스킬 디렉터리·프로바이더 레지스트리·agent 라우트·capabilities 도구)을 먼저 쓴다.
5. **무상태·로컬**: 데스크톱은 로컬 단일 사용자. 인증/멀티유저/Postgres는 들이지 않는다.
6. **라이선스 우선**: OpenLive `LICENSE`/`NOTICE`/`THIRD_PARTY_NOTICES` 유지 + 추가 소스마다 NOTICE 항목.

---

## 2. 통합 매트릭스 (각 소스 → OpenLive 확장점)

| 소스 | OpenLive에서의 자리 | 변경 성격 | Phase |
|---|---|---|---|
| **awesome-claude-skills** | **네이티브 스킬** — `services/agent/skills/`(번들) 또는 `~/.openlive/skills`(사용자) 디렉터리에 `SKILL.md` 복사 | **코드 변경 거의 없음**(디렉터리 배치만) | 2 |
| **OmniRoute** | `packages/harness/src/registry.ts`의 `BUILTIN_PROVIDERS`에 1항목 추가(`openai-chat`, loopback, keyless) | 소규모 패치 | 3 |
| **CursorClone 에디터** | `apps/web`에 **Code 서피스**(Monaco) 추가 + `SettingsPage` 탭. 백엔드는 **버리고** OpenLive `workspace`/파일 도구 재사용 | 중간(UI 포팅) | 4 |
| **laya** | agent `/laya` 라우트 + `capabilities` 도구(텍스트 결정). 음성은 기존 Whisper STT 경유 | 중간 | 5 |
| **rvoip** | `native/` 하위 별도 크레이트(선택). 미사용 시 **제외** | 선택 | 6 |
| **ESPHome** | `firmware/`로 이동(격리) | 이동만 | 1 |
| OpenLive 자체 | 메인. 변경 없음 | — | 0 |

핵심: **awesome-claude-skills는 "통합"이 아니라 "스킬 배치"**다. OpenLive가 `license`, `requires.mcp`, frontmatter까지 파싱하므로 그대로 동작한다.

---

## 3. 목표 구조 (OpenLive 그대로 + 최소 추가)

```text
openjavis/                        # = openlive 100% + 아래 추가
├── apps/
│   ├── web/                      # 메인 UI (변경 금지 영역 표시)
│   │   └── src/
│   │       ├── app/code/         # [+] Code 서피스 (CursorClone 에디터, 새 라우트)
│   │       └── components/code/  # [+] Monaco/파일트리/인라인편집 (openlive ui 토큰 사용)
│   ├── desktop/                  # 변경 없음
│   └── ...                       # (신규 앱 만들지 않음)
├── packages/
│   ├── harness/src/registry.ts   # [~] omniroute provider 1항목 추가
│   ├── db/  flow-store/  shared/ # 변경 없음
├── services/agent/
│   ├── skills/                   # [+] awesome-claude-skills 큐레이션 스킬 배치
│   └── src/laya/                 # [+] laya 결정 도구/라우트
├── native/                       # 변경 없음
│   └── rvoip/                    # [+] 선택: 텔레포니 (없으면 생략)
├── firmware/                     # [+] esp32/ 이동 (격리)
├── LICENSE  NOTICE  THIRD_PARTY_NOTICES   # upstream 유지 + 추가 크레딧
└── docs/
```

**삭제/폐기**: `~/openjavis`의 기존 `src/`(Hono 목업), `public/index.html`(목업 UI), `rust/`(rvoip 브리지 초안, 11 errors), `laya_bridge.py`(계약 불일치판). OpenLive/신규 구현으로 대체.

---

## 4. 소스별 상세 설계

### 4.1 awesome-claude-skills → OpenLive 네이티브 스킬
- OpenLive는 이미 `SKILL.md`(YAML frontmatter: `name`,`description`,`license`,`requires.mcp`) 파서와 카탈로그(`bundled`/`user`/`workspace`)를 갖고 있다.
- **선별 복사**: 큐레이션 30개 중 OpenLive와 중복/불필요(`brand-guidelines` 등)를 제외한 것만 `services/agent/skills/`에 넣는다.
- **composio 832개는 복사 금지**: `marketplace.json`을 참조 문서로만 두고, Rube MCP가 설정된 사용자만 `~/.openlive/skills`로 가져오게 한다(OpenLive의 기존 "Import from Claude/Agents/Codex/Gemini" 흐름과 동일 패턴).
- 각 스킬의 `LICENSE.txt`(Apache-2.0)를 함께 복사하고 `THIRD_PARTY_NOTICES`에 ComposioHQ 항목 추가.
- **UI**: 기존 `Settings → Capabilities → Skills`(`SkillsSettings.tsx`) 그대로. 새 UI 없음.
- 수용 기준: `GET /skills`가 추가 스킬을 반환, `activate_skill` 도구가 로드, 라이선스 누락 0.

### 4.2 OmniRoute → 프로바이더 1항목
`packages/harness/src/registry.ts`:
```ts
{
  id: "omniroute",
  name: "OmniRoute (local)",
  protocol: "openai-chat",
  baseURL: "http://127.0.0.1:4319/v1",   // omniroute 로컬 포트, 설정으로 교체 가능
  keyless: true,
  envKeys: ["OMNIROUTE_BASE_URL"],
}
```
- OmniRoute는 로컬 라우터(CLI `omniroute`)이므로 클라우드 URL/API키 가정 금지.
- **UI**: 기존 `Settings → Models`(`ModelsSettings.tsx`)에 자동 노출. 새 화면 없음.
- 수용 기준: `/v1/models`가 모델을 반환, chat 스트림 동작, 기본 프로바이더 폴백 로그.

### 4.3 CursorClone → Code 서피스 (백엔드 폐기)
- **UI만 이식**: `EditorArea`(Monaco), `FileExplorer`, `InlineEditWidget`, `ComposerPanel` 아이디어를 React 19로 포팅.
  - 근거: `@monaco-editor/react` 4.7 peer가 `^19` 허용(확인). zustand 5 공용.
  - 새 라우트 `apps/web/src/app/code/page.tsx`, 상태는 openlive 패턴(Tailwind 토큰, `components/ui`, `useUi` 스토어)으로.
- **백엔드(Express/Prisma/Postgres/JWT/OAuth)는 들이지 않는다.** OpenLive가 이미:
  - 파일 IO/워크스페이스: `apps/web/src/app/api/workspace/route.ts`, agent `capabilities/files.ts`, `checkpoints.ts`
  - 단일 사용자 로컬 DB: `packages/db`(`node:sqlite`)
  - 모델 호출: `packages/harness`(Ollama/OpenAI 호환)
  이 기능을 재사용하면 CursorClone 서버의 90%가 불필요하다.
- **메인 UI 불변**: Home/ModeSwitch/LiveDock/Settings 시각은 그대로. Code는 **새 진입점**(CommandPalette 항목 + Home 우측 상단 버튼)으로만 추가. 사용자가 원하면 `APP_MODES`에 `"code"`를 **추가**하되 기존 3모드 렌더/스타일은 건드리지 않는다(옵션, §7 Q1).
- 수용 기준: `/code` 렌더, Monaco 편집/저장이 OpenLive 파일 도구로 반영, `pnpm --filter @openlive/web build` 통과.

### 4.4 laya → 결정 도구
- OpenLive 음성은 브라우저 Whisper STT + Kokoro/Sherpa TTS. laya는 **라우팅/결정**에만 쓰므로 `services/agent/src/laya/`에 **텍스트 전용** 도구로 둔다.
- `services/agent/src/server.ts`에 `app.route("/laya", layaRoutes)` + `registry.register(layaTools())`.
- laya 호출은 계약 정정본 사용: `laya.Agent(model_id_or_path)`, choice에 `criteria` 필수, 응답은 `choice/probabilities/answer_confidence`; `abstain/prediction_set/unbound`는 임계값 로직으로 대체.
- **UI**: `Settings → Capabilities`에 도구로 노출(기존 구조). 새 디자인 없음.
- 수용 기준: `/laya/decide` 200, 도구 호출 1회 왕복.

### 4.5 rvoip → 선택(native 크레이트)
- OpenLive 음성은 SIP가 아니라 WebRTC/로컬이다. 텔레포니가 요구사항이 아니면 **rvoip 제외**를 권장(현 초안은 0.5.2 API 불일치로 11 errors).
- 필요 시 `native/rvoip/` 크레이트로 격리하고 OpenLive agent가 로컬 소켓/stdio로만 호출. UI는 `Settings → Agents` 패턴 재사용.

### 4.6 ESPHome 펌웨어
- `esp32/`와 `tools/wifi-*.sh`를 `firmware/`로 이동. OpenLive 코드와 무관(격리). 변경 없음.

---

## 5. UI 변경 규칙 (OpenLive 100% 유지)

| 영역 | 규칙 |
|---|---|
| Home(오브/모드 스위치/라이브 독) | **동일**. 추가 금지(진입점 1개 제외) |
| Settings | 기존 탭 구조·컴포넌트 재사용. 새 탭은 `SECTIONS`에 추가만 |
| 신규 화면(Code 등) | `components/ui` + Tailwind 토큰 + motion 전환. 자체 CSS/컴포넌트 라이브러리 금지 |
| 색/타이포/간격 | OpenLive 토큰(`globals.css`, `lib/motion`)만 |
| 새 모드 | 기본은 "진입점 추가". `APP_MODES` 확장은 옵션(§7 Q1) |

즉 "메인 UI는 OpenLive와 100% 동일"을 지키고, 통합 기능은 OpenLive가 이미 쓰는 확장 패턴(설정 탭/커맨드 팔레트/새 라우트)으로만 드러낸다.

---

## 6. Phase 계획

### Phase 0 — OpenLive 베이스 확보 (필수)
- [ ] OpenLive 전체를 fork 베이스로 가져온다(upstream remote 유지, `LICENSE`/`NOTICE`/`THIRD_PARTY_NOTICES` 보존).
- [ ] `firmware/`로 ESP32 이동, 기존 목업(`src/`, `public/`, 초안 `rust/`, `laya_bridge.py`) 제거.
- [ ] `.gitignore` 정리: OpenLive 트리가 추적되게(현재 openjavis는 `src/ public/ rust/ package.json` 제외 상태).
- [ ] `pnpm install` + `pnpm typecheck` + `pnpm dev`(web 3000 / agent 8787) 기준선 확인.
- 수용 기준: `pnpm dev` 기동, `/health` 200, `git status`에 OpenLive 트리 추적.

### Phase 1 — 스킬(awesome-claude-skills)  ← 코드 최소
- [ ] 큐레이션 스킬 선별 복사(`services/agent/skills/`), `LICENSE.txt` 동봉.
- [ ] composio 832개는 `marketplace.json` 참조만, Rube MCP opt-in.
- [ ] `THIRD_PARTY_NOTICES`에 ComposioHQ 추가.
- 수용 기준: `/skills` 목록 증가, `SkillsSettings` 표시, 라이선스 누락 0.

### Phase 2 — OmniRoute 프로바이더
- [ ] `registry.ts`에 `omniroute` 항목 추가, 로컬 baseURL.
- [ ] `Settings → Models`에서 선택 가능, `/v1/models` 연동.
- 수용 기준: 모델 목록/스트림 chat.

### Phase 3 — CursorClone Code 서피스
- [ ] React 19 포팅: `app/code/page.tsx` + `components/code/*`(Monaco/파일트리/인라인편집).
- [ ] OpenLive 파일/워크스페이스 API 재사용(Express/Prisma 미도입).
- [ ] 진입점(CommandPalette 항목) 추가. 메인 UI 불변.
- 수용 기준: `/code` 동작, web build 통과, 메인 홈 시각 diff 0.

### Phase 4 — laya 결정 도구
- [ ] `services/agent/src/laya/` 텍스트 전용 도구 + `/laya` 라우트, 계약 정정.
- 수용 기준: `/laya/decide` 200, 도구 왕복.

### Phase 5 — rvoip (선택)
- [ ] 요구 시 `native/rvoip/` 격리 크레이트, 아니면 제외.

---

## 7. 결정 필요 (권장 기본값)

1. **Code 진입점 형태**: CommandPalette+버튼(권장, 메인 UI 불변) vs `APP_MODES`에 `code` 추가(모드 스위치에 노출).
2. **awesome-claude-skills 범위**: 큐레이션만(권장) vs 일부 composio 선별 포함.
3. **OmniRoute 포트**: 4319(권장 기본) vs 사용자 설정.
4. **rvoip**: 제외(권장, OpenLive 음성으로 충분) vs `native/` 격리.
5. **CursorClone 백엔드**: 폐기(권장) vs 일부 인증 화면만 이식(비권장 — 단일 사용자 로컬).

---

## 8. 라이선스/거버넌스

- OpenLive: Apache-2.0 + NOTICE("Copyright 2026 Yashwanth Reddy Katipally") **보존**. 포크 표기는 README/NOTICE에 명시.
- awesome-claude-skills: 루트 LICENSE 없음 → 선별 스킬의 `LICENSE.txt`(Apache-2.0) 동봉 + 원저작자 표기.
- CursorClone: `package.json`은 MIT, LICENSE 파일 없음 → 이식한 파일에 MIT + 원저작자 표기(또는 이식 범위 최소화).
- 모든 추가 소스는 `THIRD_PARTY_NOTICES`에 1항목.

---

## 9. 검증 명령

```bash
pnpm install
pnpm typecheck
pnpm dev                                  # web :3000, agent :8787
curl -s localhost:8787/health             # {"ok":true}
curl -s localhost:8787/skills | head      # Phase 1
curl -s localhost:8787/voice/...          # 기존 음성
pnpm --filter @openlive/web build         # Phase 3
```

---

## 10. 롤백

- OpenLive 베이스는 fork/원격 태그로 고정 → Phase별 패치 revert.
- Code 서피스·laya·omniroute는 **추가 파일/1항목**이라 제거가 국소적.
- firmware/는 격리되어 OpenLive 빌드에 영향 없음.
