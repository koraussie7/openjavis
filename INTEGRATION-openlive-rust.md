# OpenLive ↔ Rust (ol-server) 통합 — 절차와 검증

> 확인일: 2026-12-09 · 웹 `/Users/brianyeon/openjavis` · Rust `/Users/brianyeon/openjavis_rust/openlive-rs`

---

## 1. 아키텍처 (문서 `docs/ARCHITECTURE.md` 기준)

> **"thick client, thin server"** — 앱이 대부분의 일을 하고, 에이전트 서버는 얇은 드라이버다.

그래서 에이전트를 교체해도 **웹은 바뀌지 않습니다.** 웹은 오직 **`AGENT_PORT`** 하나만 봅니다.

```
브라우저 ── Next.js(3000) ──┬─ /api/settings   ─┐
                          ├─ /api/agents     ─┤  proxy → http://127.0.0.1:$AGENT_PORT
                          ├─ /api/providers  ─┤
                          ├─ /api/voice/*    ─┤
                          └─ /api/remote/*   ─┘
                                              ▼
                              Rust ol-server (ol-remote, ol-live, ol-core)
```

## 2. 통합 절차 (한 줄)

```bash
# 1) Rust 엔진
cd ~/openjavis_rust/openlive-rs
cargo build -p ol-server
./target/debug/ol-server            # 기본 포트 8899

# 2) 웹 (AGENT_PORT 를 지정하지 않아도 8899 로 고정됨)
cd ~/openjavis/apps/web
WEB_PORT=3000 node scripts/dev.mjs
```

**`AGENT_PORT` 기본값은 이제 8899** (`apps/web/scripts/dev.mjs`).
웹 프록시(`apps/web/src/app/api/remote/_proxy.ts`)도 8899 를 쓴다.

## 3. 왜 8899 인가

| 포트 | 누가 | 비고 |
|---|---|---|
| 3000 | Next.js 웹 | |
| 8790 | Node 에이전트(구) | Rust 로 대체 가능 |
| **8899** | **Rust `ol-server`** | `DEFAULT_PORT` (8787→8899 변경: 구 기본값이 Node 와 충돌) |

## 4. 엔드포인트 대응 (실측)

| 엔드포인트 | Node 에이전트(:8790) | **Rust(:8899)** |
|---|---|---|
| `/api/settings` | 404 없음 | ✅ |
| `/api/agents` | 404 없음 | ✅ |
| `/api/providers` | 404 없음 | ✅ |
| `/api/voice/engines` | — | ✅ |
| `/api/remote/{state,info,start,stop,join,leave}` | — | ✅ (Rust 전용) |

## 5. 통합 UI 검증 — **브라우저 실측 결과**

| # | 검증 | 결과 |
|---|---|---|
| 1 | 페이지 로드 | **"준비됨"**, `position: fixed` 알림 **0건** |
| 2 | `/api/settings` (웹 경유) | **200**, `provider: openrouter`, `hasKey: true` |
| 3 | `/api/agents` | **200**, 에이전트 목록 |
| 4 | `/api/providers` | **200**, `openrouter · deepseek/deepseek-v4.1-flash` |
| 5 | 모델 화면 | **"OpenRouter · key saved 5edb · Saved"**, "Encrypted on this machine" |
| 6 | 원격 지원 탭 | 표시됨 (내 접속 ID, 시작/중지, 상대 ID/비밀번호 폼) |
| 7 | **UI "시작" 클릭** | 상태 **"중지됨" → "실행 중"**, `slipstream host` **PID 15349** 기동 |
| 8 | 비밀번호 표시 | **`fdsmtn`** 발급되어 웹에 표시 |
| 9 | **UI "중지" 클릭** | **"중지됨"**, host 프로세스 종료 |
| 10 | **UI 접속 폼 입력** | `123 456 789` → 9자리 인식, 버튼 활성화 |
| 11 | **UI "접속" 클릭** | `slipstream --connect 123456789 --password fdsmtn` **GUI 실행** |
| 12 | GUI 창 | **스크린샷 확인**: PARTNER ID `123456789`, PASSWORD `fdsmtn`, ENGAGE |
| 13 | 실패 처리 | "접속이 종료되었습니다 (exit signal: 15)" 가 UI·state 에 표시 |

> 13번은 존재하지 않는 ID 라서 실패한 것이 정상입니다. **엔진 호출·프로세스·UI 표시가 모두 연결됨**을 보여준다.

## 6. 코드 변경 (이번 통합)

| 파일 | 변경 |
|---|---|
| `apps/web/scripts/dev.mjs` | `AGENT_PORT` 기본값 **8787 → 8899** |
| `openlive-rs/crates/ol-server/src/main.rs` | `DEFAULT_PORT` **8787 → 8899** |
| `apps/web/src/app/api/remote/_proxy.ts` | POST body 전달 (join 이 `{id,password,seconds,mode}` 필요) |

## 7. 한계 (정직하게)

- **실제 상대 기기와의 성공 세션은 미검증** — GUI 가 값까지 받는 것은 확인했으나, 상대가 존재하지 않아 화면 수신은 확인 불가
- Rust 서버는 **디버그 빌드**(`target/debug`). 배포는 릴리스 빌드 필요
- Node 에이전트를 **완전히 제거하는 작업은 아직** (현재는 포트만 분리, 선택적으로 Rust 사용)
