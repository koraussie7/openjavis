# openlive — 점진적 Rust 전환 로드맵 (Dev)

> 대상: `openjavis` 모노레포(= openlive dev 앱, v0.3.0). 정식 앱 `OpenLive.app` 도 같은 소스에서 빌드된다.
> 목표: **UI(React)는 그대로 두고, 핫패스/서비스/데스크톱 셸을 Rust 로 점진 이전**한다.
> 원칙: 빅뱅 재작성 금지. 프로세스/모듈 경계를 하나씩 "스트랭글(strangler)" 한다.

---

## 0. 현재 구조 (확인된 사실)

```
openjavis/
  apps/
    web/        Next.js 16 + React 19  → UI 157개 문구 (한국어화 대상, Rust 전환 X)
    desktop/    Electron (.cjs 메인 + preload)  → 셸/트레이/입력/오브/음성 IPC
  services/
    agent/      Node + Hono (HTTP), agents/computer/voice/flow/connectors/turn … (핵심 로직 대부분)
    jev/        Python (pydantic, .venv)  → 판단(judge) 모델/벤치
  packages/
    db, flow-store, harness, shared   (TS 라이브러리)
  native/
    ol-input/         Rust (napi-rs 3, napi4) → 입력 훅, .node 바인딩
    openlive-cu/      Rust (serde, crates: core/helper/platform-macos/…)
```

- dev 실행: `pnpm dev` = `@openlive/web`(Next) + `@openlive/agent`(Hono) 동시 기동. Electron 은 `apps/desktop` `start:dev`.
- web ↔ agent: HTTP(`localhost`).
- **이미 Rust 가 두 곳에 있다** → 새로 시작이 아니라 "확장".

---

## 1. 전환 후보 & 우선순위 (impact × risk)

| # | 대상 | 이유 | Rust 방식 | 우선순위 |
|---|---|---|---|---|
| A | `native/openlive-cu` (컴퓨터 유즈) | 이미 Rust, OS 입력/화면 제어 | 유지·확장 | (기존) |
| B | **services/agent 의 computer/input/voice 핫패스** | OS 근접, 지연 민감 | napi-rs crate (in-proc) 또는 별 바이너리 | **P0** |
| C | **packages/harness / flow-store** 동시성 부분 | 고빈도, CPU 바운드 | napi-rs 또는 Rust worker | **P1** |
| D | **services/agent HTTP 서버**(Hono) | 순수 HTTP/스키마 | **axum + serde** 로 교체(계약 유지) | **P1** |
| E | **services/jev**(Python) | 판단 모델 추론 | 오프라인 배치/추론을 Rust 또는 유지(Python 우수) | P2 |
| F | **apps/desktop (Electron → Tauri)** | 셸/패키징/자원 | **Tauri 2** (러스트 백엔드 + 기존 web UI 재사용) | **P2(대)** |
| G | apps/web (UI) | 생산성 | **전환 안 함** (React 유지) | — |

### 핵심 판단
- **UI 는 Rust 로 안 간다.** Tauri 로 가도 웹 UI(Next 빌드 산출물)는 그대로 얹는다.
- **경계 = HTTP / IPC / napi.** 각 경계를 하나씩 Rust 로 바꾸면, 나머지는 손대지 않는다.
- Python(jev)은 **당장은 유지** 권장(ML 생태계). 필요 시 추론 서빙만 Rust 서비스로 감싼다.

---

## 2. 단계별 계획

### Phase 0 — 기반 정비 (1~2일)
- [ ] `native/` 에 **공용 Rust crate** `openlive-core`(에러/설정/telemetry 트레이트) 도입
- [ ] crate 표준: `serde` 직렬화, `tracing`, `anyhow/thiserror`, `napi-rs`(JS 노출)
- [ ] **경계 문서화**: web→agent HTTP 스키마, desktop IPC 채널 목록, napi export 목록
- [ ] CI: `cargo build/clippy/test` 를 `pnpm test` 와 병렬

### Phase 1 — napi 핫패스 (P0, 2~4일)
- [ ] `services/agent/src/computer/*` 를 `native/openlive-cu` 로 위임 (JS 래퍼 → napi 호출)
- [ ] 벤치: JS 버전 vs Rust 버전 지연/CPU 비교 (바이트 동일성 확인)
- [ ] 실패 시 폴백: env 플래그 `OPENLIVE_CU_NATIVE=0` 로 JS 경로 유지

### Phase 2 — agent HTTP 서버 axum 이전 (P1, 1~2주)
- [ ] Hono 라우트를 **엔드포인트 단위로** axum 에 1:1 복제(응답 스키마 동일)
- [ ] 리버스 프록시(dev) 로 트래픽 분기 → 신/구 서버 A/B 비교
- [ ] 모든 라우트 통과 후 Node 서버 제거, web 은 base URL 만 유지

### Phase 3 — harness/flow-store 동시성 (P1, 1주)
- [ ] CPU 바운드 루프(토큰화/블록 emit 등)를 Rust worker 로
- [ ] napi 또는 **토큰 스트림(SSE)** 으로 결과 전달

### Phase 4 — Electron → Tauri (P2, 2~3주)
- [ ] `.cjs` 메인/트레이/입력/오브 로직 → Tauri 명령(Rust)
- [ ] `preload` IPC → Tauri `invoke`/`emit` 로 1:1 매핑
- [ ] **web UI 빌드 산출물 재사용**(loadURL → tauri 로컬 자산)
- [ ] 코드서명/공증(`entitlements-mac.plist` 재사용)

---

## 3. 원칙 (꼭 지킬 것)

1. **계약 우선(contract-first)**: HTTP 스키마 / IPC 채널 / napi export 를 먼저 고정하고 구현만 교체.
2. **피처 플래그**: 모든 Rust 경로는 env/플래그로 끄고 켤 수 있게 → 롤백 가능.
3. **동일성 테스트**: 교체 전후 출력 바이트/JSON 동일성 자동 비교.
4. **점진 배포**: dev 에서 검증 → 정식 앱 재패키징. 한 번에 한 경계만.
5. **UI 는 건드리지 않는다**: web/React 는 제품 가치가 높음. Rust 는 백엔드/네이티브에 집중.

---

## 4. 성공 지표(KPI)

- computer/input 핫패스 p95 지연 xx%↓, CPU xx%↓
- agent HTTP 처리량(rps) 개선, 메모리 안정성
- 데스크톱 앱 시작시간/배터리(모델/랜덤 추정) 개선
- 회귀: 기존 테스트(vitest) 100% 유지

---

## 5. 리스크 & 완화

| 리스크 | 완화 |
|---|---|
| Rust/JS 경계 직렬화 오버헤드 | napi in-proc, zero-copy, hot path 만 |
| Tauri 마이그레이션 중 기능 회귀 | 명령 1:1 매핑 + 골든 테스트, 플래그 롤백 |
| Python(jev) 포팅 비용 | 당장 유지, 추론 서빙만 래핑 |
| 빌드/서명 복잡도 | CI 매트릭스, 기존 entitlements 재사용 |

---

## 6. 권장 시작점

**Phase 1(computer 핫패스 napi) → Phase 2(agent axum)** 순서가 ROI 가장 좋다.
(이미 Rust 가 있는 `native/openlive-cu`를 재활용하고, HTTP 경계가 명확해 검증이 쉽다.)
