# openjavis-rust

OpenLive(`openjavis`)의 **Rust 네이티브 모듈만** 분리한 저장소입니다.
JS/TS 앱(`packages/`, `services/`, `apps/`)은 이 저장소에 포함되지 않습니다.

## 구성

| 크레이트 | 역할 | 빌드 |
|---|---|---|
| `native/ol-input` | 키보드/클립보드/OCR/캡처 네이티브 모듈 (napi) | `npm run build` (→ `*.node`) |
| `native/openlive-cu` | 컴퓨터 제어 헬퍼 (화면 읽기/클릭/입력). workspace: `core` + `platform-{macos,windows,linux}` + `helper` | `cargo build --workspace` |

## 빌드

```bash
# ol-input (napi-rs)
cd native/ol-input && npm install && npm run build

# openlive-cu
cargo build --manifest-path native/openlive-cu/Cargo.toml --workspace
cargo test  --manifest-path native/openlive-cu/Cargo.toml -p openlive-cu-core
```

## 프로토콜 (openlive-cu)

로컬 소켓에 NDJSON 한 줄씩: `{id, token, method, params}` → `{id, ok, result | error}`.
- `handshake.protocol == 1`
- 인증 실패 → `unauthorized` 후 연결 종료
- 알 수 없는 메서드 → `unknown_method`

`handshake` 응답 스키마와 메서드 목록의 정합성 검사 스크립트는 `scripts/` 참고.

## 배포 (도메인 연결)

`openjavis.privseai.com` 에 헬퍼를 HTTPS 로 노출하는 방법은 [`deploy/README.md`](deploy/README.md) 참고.

## 라우터 통합 문서

OpenLive의 LLM 라우팅 경로(omniroute) 분석 메모는 [`docs/router-candidates.md`](docs/router-candidates.md) 참고.
(라우터 자체는 Rust 게이트웨이는 별도 서비스이며 이 저장소에 포함되지 않습니다.)

## 라이선스

MIT — [LICENSE](LICENSE)
