# ⛔ 이 저장소가 OpenLive Rust 코드의 **유일한** 위치다

> **작업을 시작하기 전에 이 파일 전체를 읽어라.**
> 다른 저장소·다른 폴더에 있는 OpenLive Rust 코드는 **복사본(copy)이며 더 이상 관리되지 않는다.**
> 그쪽에서 고치면 이 저장소와 발산한다. 발산한 변경은 조용히 사라진다.

이 저장소: `~/openjavis_rust/openlive-rs`
이 파일의 최종 갱신: **2026-12-11** (통합 작업 시점, `main` = `c7e8532`)

---

## 1. 절대 하지 말 것 (다른 곳에서 작업 금지)

아래 경로에 있는 Rust 코드는 **읽기 전용 유물**이다. **편집·커밋·PR 금지.**

| 흩어진 복사본 (편집 금지) | 성격 | 상태 |
|---|---|---|
| `~/openjavis_rust/native/ol-input` | 이 저장소로 옮기기 **전** 원본 | 🧊 동결(frozen) |
| `~/openjavis_rust/native/openlive-cu` | 이 저장소로 옮기기 **전** 원본 | 🧊 동결(frozen) |
| `~/CodeGPT/openjavis-rust/native/**` | 업스트림 포크 복사본 (`koraussie7/openjavis`) | 🧊 동결(frozen) |
| `~/CodeGPT/openlive/native/**` | 업스트림 원본 (`katipally/openlive`) | 🧊 동결(frozen) |
| `~/openjavis/native/**` | 실서비스 트리의 복사본 | 🧊 동결(frozen) |
| `~/CodeGPT/jev-interaction-clone-2/agentring-rust` | 이 저장소 `tools/agentring` 으로 이관 | 🧊 동결(frozen) |

**규칙:** OpenLive Rust 변경이 필요하면 **무조건 이 저장소(`openlive-rs`)의 `main`에서** 작업한다.
세 레포(`openjavis-rust`, `openlive`, `openjavis`)는 TS/JS 앱·배포 스크립트 레포이며,
**Rust 코드의 진본을 가지지 않는다.**

## 2. 이 저장소의 구조 (진본)

```
openlive-rs/
├── Cargo.toml                 # 루트 통합 workspace (ol-* + ol-input). 멤버 추가는 여기서만.
├── crates/                    # MIT — 서버·프로토콜 계약 (OpenLive 앱이 바라보는 API)
│   ├── ol-core/               #   golden/*.json 에서 추출한 응답 스키마 (Health, Provider, Settings…)
│   ├── ol-live/               #   /live WebSocket 프로토콜 (Node live/session.ts 계약의 Rust 이식)
│   ├── ol-acp/                #   ACP(JSON-RPC 2.0) 클라이언트 — moltis/codex/claude 공통 경로
│   ├── ol-remote/             #   Slipstream 원격지원 — 프로세스 관리만 (링크 안 함)
│   └── ol-server/             #   axum 서버, 기본 포트 8899, /live WS
├── native/
│   ├── ol-input/              # Apache-2.0 — napi cdylib. 키보드/OCR/클립보드/캡처. (루트 workspace 멤버)
│   └── openlive-cu/           # Apache-2.0 — 컴퓨터 제어 헬퍼. **자체 workspace** (루트에서 exclude)
├── tools/agentring/           # axum 0.8 relay+daemon **독립 workspace**. 현재 핸들러는 "ok" 스텁
├── deploy/                    # openjavis.privseai.com 배포(Caddy, Cloudflare Tunnel, launchd, verify.mjs)
├── issues/                    # 서비스 상태·라우터 후보 메모 (openjavis-rust docs 에서 이관)
└── golden/                    # Node 실응답 골든 데이터 — ol-core 스키마의 근거
```

## 3. workspace 규칙 (깨면 네이티브 빌드가 실패한다)

1. **`native/openlive-cu` 를 루트 workspace `members` 에 추가하지 마라.**
   `native/openlive-cu/scripts/build.cjs` 는 `cwd = native/openlive-cu` 로 `cargo build` 를 돌리고
   **`native/openlive-cu/target/`** 을 직접 읽는다. 루트에 흡수하면 산출물이 루트 `target/` 으로
   옮겨가 빌드 스크립트가 파일을 못 찾는다. (그래서 루트 `Cargo.toml` 이 `exclude` 에 둔다.)
2. **`tools/agentring` 도 흡수하지 마라.** axum 0.8 / reqwest / sqlx / jsonwebtoken 을 쓰는데
   루트 workspace 는 axum 0.7 · tower-http 0.5 다. 한 lockfile 에 두 axum 을 둘 수 없다.
   합치려면 **루트를 axum 0.8 로 올리는 별도 작업**을 먼저 해라.
3. **`native/ol-input` 은 `cargo build --workspace` 로 만들지 않는다.** napi cdylib 이므로
   `cd native/ol-input && npm run build`(또는 `pnpm native:build`) 스크립트 경로만 쓴다.
   `cargo build -p ol-input` 은 링크 산출물만 만들고 `.node` 를 만들지 않는다.
4. `ol-*` 크레이트는 `license.workspace = true` → **MIT**, `native/*` 는 **Apache-2.0**.
   라이선스를 섞지 마라. `native/*` 의 `publish = false` 를 풀지 마라.

## 4. 검증 명령 (이 3개가 초록이어야 한다)

```bash
# 1) 서버·프로토콜 + ol-input (macOS 에서 ol-input 은 objc2 를 끌어온다)
cargo check --workspace

# 2) 컴퓨터 제어 헬퍼 (자체 workspace — 리눅스 전용 의존성이 있어 macOS 에선 일부만 컴파일)
(cd native/openlive-cu && cargo check --workspace)

# 3) agentring 스텁 (독립 workspace)
(cd tools/agentring && cargo check)
```

`golden/` 의 JSON 은 **Node 실응답**이다. `ol-core` 스키마를 바꾸면 `golden/` 과 대조하고,
차이가 의도된 것이면 `ol-core/src/lib.rs` 의 `extra` 보존 규칙을 따른다.

## 5. OpenLive 앱·도메인과의 관계 (혼동 금지)

| 대상 | 위치 | 역할 |
|---|---|---|
| **실서비스 웹** | `~/openjavis/apps/web` (launchd `com.openlive.web`, :3000) | `openjavis.privseai.com` 이 서빙하는 Next.js 앱 |
| **도메인 인프라** | 이 저장소 `deploy/` | Caddy vhost, Cloudflare Tunnel `gig-marketplace`, `verify.mjs` (7/7) |
| **업스트림 계보** | `katipally/openlive` | 이전에 `openlive-rs` 가 공유하던 remote. **2026-12-11 제거됨** |
| **이 저장소 remote** | 없음 | 필요 시 `koraussie7/openjavis` 또는 신규 저장소를 `origin` 으로 추가 |

> **주의:** `openjavis.privseai.com` 의 실제 응답 코드는 **TS 앱(`apps/web`)** 이다.
> 이 저장소의 Rust 는 그 앱이 소비하는 **서버/네이티브 백엔드**이며, 웹 응답 자체를 만들지 않는다.

## 6. 확인이 필요한 경우

통합 방침·워크스페이스 경계·라이선스에 대해 확신이 없으면 **코드를 옮기기 전에 질문한다.**
"일단 비슷한 폴더에 복사해 두면 되겠지" 는 이 프로젝트에서 **가장 하면 안 되는 선택**이다 —
그것이 지금 정리 중인 발산(6개 복사본)을 만든 원인이다.
