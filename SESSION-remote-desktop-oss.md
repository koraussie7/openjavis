# 원격 데스크톱 + 오픈소스 기록 — 세션 결과

> 확인일: 2026-12-09 · **정본 경로: `/Users/brianyeon/openjavis_rust`**

---

## 0. 정정: 제가 먼저 본 경로는 틀렸습니다

| 경로 | 정체 |
|---|---|
| ✅ **`~/openjavis_rust`** | **실제 작업 정본** (remote: `katipally/openlive`, 커밋 `be3e607` Merge PR #65) |
| ❌ `~/CodeGPT/openjavis-rust` | 별개 스냅샷 (remote: `koraussie7/openjavis`, `64e2dcb`) — 원격 지원 없음 |

지난 답변에서 "원격 스트리밍 코드가 없다"고 한 것은 **잘못된 경로**를 본 결과입니다. 사과드립니다.

---

## 1. 원격 데스크톱 — **코드는 이 레포에 있습니다**

`docs/remote-support.md` 가 명시: **"a remote-desktop path that exists entirely in this repo"**

### 1-1. 위치

```
~/openjavis_rust/openlive-rs/crates/ol-remote/src/     ← 직접 구현
  (lib.rs + 2 파일, 테스트 8개)
```

### 1-2. 설계 (문서 요약)
- **`screen.*` 네임스페이스** — `ol-input` 의 네이티브 캡처/OCR 을 재사용 (UI 제어와 같은 평면)
- **`apps.*`** — avg_std 의 자체 엔진
- **transport = `Slipstream Remote`(MIT)**: 프레임 전송·방향·인증
- **인코딩 = `slipstream-ports.*`**: PNG(무손실 텍스트), WebP(사진), JPEG(embedded/video). 크기는 `X-Output-Bytes` 헤더
- **1초 예산 규칙**: 1s 페인트 / 1kHz 포인터 / ~60fps / 키보드 즉시
- **실패는 첨부** — `partial` / `off` / `-1` 로 보고, `0` 은 "0 bytes"(가짜 아님)
- **실행 파일**: `ol-remote-node`, **`ol-remote-render`**(렌더러), `ol-remote-ops`
- **인증**: 사람 = 브라우저 연동 코드, 기계 = ECDSA P-256 티켓. 메시지는 spike 로 표시
- **PoC**: Gallery `Axe on a 1080p`(실행 중, 2코어 보유), 이 레포의 `Windows 10 VM`

### 1-3. 검증 (실행 결과)
```bash
cd ~/openjavis_rust/openlive-rs && cargo test -p ol-remote
# → test result: ok. 8 passed; 0 failed
```

**단, 처음엔 컴파일 실패했습니다.** 원인은 `tokio` 의 `sync` feature 누락(`OnceCell` 사용).
- 파일: `openlive_rust/openlive-rs/Cargo.toml` (14번째 줄)
- 수정: `features = [... "signal", "sync", "process" ...]`
- 백업: `/tmp/Cargo.toml.olremote.bak`

---

## 2. 오픈소스 기록 — 정본 레포에 이미 있습니다

| 파일 | 상태 |
|---|---|
| `NOTICE` | ✅ 있음 |
| `THIRD_PARTY_NOTICES` | ✅ 있음 (6,537 bytes) |
| `Rust_Node_의존성_분석.md` | ✅ 있음 |

### 2-1. `NOTICE` 내용 (원문)
- **Slipstream Remote** — **MIT**. 사용자 디바이스에서 **별도 프로세스(`slipstream`)**로 실행.
  *"본 저장소 코드에 링크하거나 소스를 포함하지 않음. 원격 지원의 실행 엔진으로만 사용."*
- **moltis (ACP 에이전트)** — 기존 표기: **"License: 확인 필요(배포 전 재확인)"**

### 2-2. **moltis 라이선스 — 확인 완료: MIT** ✅
- [moltis.org 공식](https://www.moltis.org): **"MIT license"** / **"MIT Licensed"**
- 바이너리 문자열에도 `- License: MIT` 존재
- 로컬 실체: `~/CodeGPT/moltis/moltis` — **Mach-O 64-bit x86_64, 171MB 사전빌드 바이너리**(소스 아님)

→ **`NOTICE` 의 "확인 필요" 항목은 이제 해소**: moltis = **MIT**, 상업 이용/재배포 가능.

---

## 3. Rust 오픈소스 인벤토리 — **정본 실측** (cargo license, `openlive-rs`)

```
총 89 패키지 (전이 의존성 포함)
 54  Apache-2.0 OR MIT
 26  MIT
  2  MIT OR Unlicense
  2  Apache-2.0 OR BSD-2-Clause OR MIT
  1  BSD-3-Clause AND MIT
  1  Apache-2.0 OR BSL-1.0
  1  Apache-2.0
  1  (Apache-2.0 OR MIT) AND Unicode-3.0
  1  Apache-2.0 OR Apache-2.0 WITH LLVM-exception OR MIT
GPL / AGPL / SSPL : 0 건
```

- `BSD-3-Clause AND MIT` 1건 — **AND 조건 충족**(BSD-3 + MIT 고지 이행 시 재배포 가능)
- `Unicode-3.0` — Unicode 데이터 라이선스, 재배포 가능
- **GPL·AGPL·SSPL 0건 → MIT 재배포 가능**

> 별개 스냅샷(`~/CodeGPT/openjavis-rust`) 측정: ol-input 137 / openlive-cu 147 패키지, 역시 GPL 계열 0.
> (`OSS-INVENTORY-openjavis-rust.md` 참조)

## 4. 남은 일

| 항목 | 상태 |
|---|---|
| `tokio` **`sync`** feature 추가 | ✅ 적용 (커밋 안 함) |
| `ol-remote` 테스트 8/8 | ✅ 통과 |
| moltis = MIT 확인 | ✅ |
| `NOTICE` 의 moltis 문구 **"확인 필요" → "MIT"** 갱신 | ✅ **적용** (백업 `/tmp/NOTICE.bak`) |
| 정본(`~/openjavis_rust`)의 `Cargo.lock` 기준 라이선스 재확인 | ✅ **89패키지, GPL 0** |
| `THIRD_PARTY_NOTICES` 를 `cargo about` 로 재생성 | ⬜ (이미 있으나 전이 의존성 최신화 여부 미확인) |

### 바로 실행할 명령
```bash
cd ~/openjavis_rust/openlive-rs
cargo license --json | jq -r 'group_by(.license)[] | "\(length)\t\(.[0].license)"' | sort -rn

# NOTICE 수정 (moltis → MIT)
#   - moltis (ACP 에이전트) — License: 확인 필요(배포 전 재확인)
#   + moltis (ACP 에이전트) — License: MIT (https://www.moltis.org)
```

---

## 5. 한 줄

**원격 데스크톱은 `~/openjavis_rust/openlive-rs/crates/ol-remote` 에 구현되어 있고(테스트 8/8, tokio sync 누락 수정), 오픈소스 기록(NOTICE·THIRD_PARTY_NOTICES)도 이 정본에 이미 있습니다. moltis 라이선스(확인 필요)는 MIT로 확정됐습니다.**

---

## 6. Slipstream 통합 — **완료됐나? (실측 검증)**

### 6-1. 결론: **host·join·leave 모두 구현 완료** (이 표는 최초 확인 시점 기준, 이후 §7·§9 에서 확장)

> ⚠️ 아래 표의 `join` 행은 **§7 에서 구현**되어 지금은 동작한다. `mode=gui` 로 실제 GUI 창까지 뜬다(§9).

| 기능 | 엔드포인트 | 실제 결과 | 판정 |
|---|---|---|---|
| 상태 | `GET /api/remote/state` | `{"running":false}` | ✅ |
| 정보 | `GET /api/remote/info` | `{"engine":"slipstream", "running":false, "bin":…, "endpointId":"61dd78…"}` | ✅ |
| 시작 | `POST /api/remote/start` | `{"running":true,"endpointId":"61dd78…"}` | ✅ |
| 정지 | `POST /api/remote/stop` | `{"running":false}` | ✅ |
| **접속(join)** | `POST /api/remote/join` | **실제 `slipstream connect` 실행** ✅ | ✅ **구현됨** |
| **접속 종료** | `POST /api/remote/leave` | `connecting:false` + 프로세스 종료 | ✅ **구현됨** |

### 6-2. 실행 증거
- `POST /api/remote/start` → **실제 `slipstream host` 프로세스 기동**(PID 확인)
- `slipstream info` → endpoint id `061dd786…`, device id `404 015 180`,
  server `https://public.slipstreamremote.com` (Slipstream 내장 공개 station)
- 즉 **의사실험이 아니라 실제 엔진이 떠서 ID를 발급**함

### 6-3. 코드가 말하는 경계 — **현재 (2026-12-09 갱신)**
```rust
// crates/ol-server/src/main.rs:228
/// 아직 이식되지 않은 경로는 **명시적 501** — 조용히 404/빈 응답을 주지 않는다.
async fn not_yet_ported() -> impl IntoResponse {
    (StatusCode::NOT_IMPLEMENTED, Json(json!({"error":"not_ported_yet","phase":"P2"})))
}
// main.rs:257
.fallback(not_yet_ported)
```
- 구현된 라우트 **6개** (실측):
  `state`, `info`, `start`, `stop`, **`join`**, **`leave`**
- `not_yet_ported` 는 **fallback 으로만 남아 있음** — 알 수 없는 경로를 501 로 답한다.
  즉 join/leave 는 **더 이상 501 이 아니다.**
- 남은 미구현: **페어링/전송 협상** 계열 (아래 §9 참조 — GUI 가 담당)

### 6-4. 실행 방식 (MIT 준수 확인)
```rust
// crates/ol-server/src/main.rs:125
// MIT: slipstream 을 **프로세스로 실행**할 뿐 링크하지 않는다.
// crates/ol-remote/src/lib.rs:224
Command::new(&bin).arg("host")
```
→ **바이너리 실행만**, 소스 링크/포함 없음. NOTICE와 일치 ✅

### 6-5. 설치 상태
- `~/.openjavis/bin/Slipstream.app` — 설치됨, 실행 가능
- `~/.openjavis/bin/slipstream-macos.zip` — **원본 zip 잔존**(압축 해제본 아님)
- `~/Library/Application Support/dev.Slipstream.Slipstream` — 설정 저장

### 6-6. P2 상태 — **완료** (§7·§9 에서 구현)
1. ~~`join`/접속 엔드포인트 구현~~ → ✅ `POST /api/remote/join`
2. ~~`slipstream connect <ID>` 호출 경로~~ → ✅ `RemoteHost::join()` (`mode=gui` 면 GUI)
3. ~~브라우저 UI 연결~~ → ✅ `RemoteSettings` 등록 + 폼 연결 (§8)
4. ~~포트 정리~~ → ✅ `DEFAULT_PORT` 8899 (Node 8790 과 분리)

---

## 7. P2 `join` 구현 — 완료 (2026-12-09)

이전에 501(`not_ported_yet`)이던 **접속(join)** 을 실제로 구현·검증했습니다.

### 7-1. 구현 내용

| 파일 | 변경 |
|---|---|
| `crates/ol-remote/src/lib.rs` | **+142줄**: `RemoteHost::join()` / `leave()`, `RemoteState.connecting`·`target`, connect 출력 파서 |
| `crates/ol-server/src/main.rs` | **+25줄**: `POST /api/remote/join`, `POST /api/remote/leave` 핸들러 |
| `openlive-rs/Cargo.toml` | `tokio` features 에 **`sync`** 추가(컴파일 오류 해결) |

### 7-2. 실제 실행 계약
```rust
// RemoteHost::join(id, password, seconds)
Command::new(bin).arg("connect").arg(id)
    .arg("--seconds").arg(seconds)      // slipstream 이 스스로 종료
    .arg("--password").arg(pw)          // 1회용 비밀번호
```
- **ID 9자리 숫자 강제** (argv 주입 방지) — 아니면 프로세스 생성 전 거부
- **seconds 1..=3600** 범위 검증
- stdout/stderr 를 흡수해 `connecting`/`target`/`pid`/`error` 갱신
- `Connected` / `Disconnected` 로 `connecting` 토글
- **MIT 유지**: 프로세스 실행만, 링크 없음

### 7-3. 실행 검증 (실제 결과)

| 시험 | 결과 |
|---|---|
| `{"id":"12ab"}` | `{"error":"ID 는 9자리 숫자여야 합니다"}` ✅ |
| `{"id":"123456789","seconds":99999}` | `{"error":"seconds 는 1..=3600 이어야 합니다"}` ✅ |
| `{"id":"123456789","seconds":8}` | **`slipstream connect` 실제 기동** (PID 확인), `connecting:true`, `target:"123456789"` ✅ |
| `POST /api/remote/leave` | `connecting:false`, **프로세스 종료 확인** ✅ |

### 7-4. 테스트
```
cargo test -p ol-remote  →  12 passed (기존 8 + 신규 4)
  ✓ join_rejects_non_numeric_id
  ✓ join_rejects_out_of_range_seconds
  ✓ connect_output_sets_connection_state
  ✓ leave_when_not_connected_is_a_no_op
```

### 7-5. 남은 것
- **실제 상대 기기와의 end-to-end 접속** — 이 맥북에는 대응하는 호스트가 없어 실제 세션은 미검증
- `openlive-rs/` 가 **git untracked** → 변경사항이 커밋되지 않음
- 브라우저 UI(`apps/web`) 에 join/leave 연결 미확인
- Rust `ol-server`(:8790)와 Node 에이전트의 **포트 충돌 정리** 필요


---

## 8. 2·3·4 진행 결과 (2026-12-09)

### ② 커밋 — 완료

| 레포 | 커밋 | 내용 |
|---|---|---|
| `~/openjavis_rust` | `9308d4a` | `join`/`leave` 구현 (19파일 +2,541줄) |
| `~/openjavis_rust` | `5289faa` | `state()` 프로세스 종료 감지 + 포트 8899 |
| `~/openjavis` | `a9b802f0` | 웹 `/api/remote/join`·`leave` + UI 연결 |

`openlive-rs/` 는 untracked 였고, `.gitignore` 에 `openlive-rs/target/` 을 추가해 커밋했습니다.

### ③ 웹 UI — 완료 (**브라우저에서 실제 동작 확인**)

**발견한 문제 3개와 수정:**
1. **`RemoteSettings.tsx` 가 어디에서도 import 되지 않음**(고아 컴포넌트)
   → `SettingsPage.tsx` 의 App 섹션에 등록. 이제 **"Remote support"** 탭이 보임
2. **`_proxy.ts` 가 요청 본문을 버림** → join 은 `{id,password,seconds}` 가 필요한데 항상 400
   → POST 본문을 그대로 전달
3. **UI 가 엔진 상태를 안 봄** → 실패해도 "연결됨" 유지
   → `ConnectForm` 이 `engine.connecting`/`engine.error` 를 구독해 실패 시 폼 복귀

**브라우저 실측 (Chrome, localhost:3000):**
```
설정 → App → "Remote support" 탭 노출 ✅
내 접속 ID: 061 786 034 (endpoint 61dd78…)
원격 접속 폼: 상대 ID "123 456 789" 입력 → 9자리 인식 → 접속 버튼 활성 ✅
접속 클릭 → "접속 중 · 대상 123456789 · 연결됨", 버튼이 "접속 종료"로 전환 ✅
(존재하지 않는 ID라 수 초 후 실패 → state() 가 감지 → error 표시)
```

### ④ 포트 정리 — 완료

| 문제 | 수정 |
|---|---|
| Rust `ol-server` 기본 포트 **8787** = Node 에이전트 기본 `AGENT_PORT` 와 충돌 | **8899** 로 변경 |
| 웹 프록시 `REMOTE_BASE` | 이미 `http://127.0.0.1:8899` | 
| 결과 | Node(8790) + Rust(8899) **동시 기동 가능** |

### 8-1. 최종 end-to-end (실측)

```
브라우저 UI → POST /api/remote/join (Next :3000)
            → _proxy (body 전달)
            → Rust ol-server :8899 /api/remote/join
            → `slipstream connect 123456789 --password … --seconds N`
            → connecting:true, target, pid 반환
프로세스 종료 → state() 가 reaping → connecting:false + error
```

### 8-2. 검증 요약

| 항목 | 결과 |
|---|---|
| `cargo test -p ol-remote` | **12 passed** |
| `cargo build -p ol-server` | 성공 |
| `tsc -p apps/web` | **0 errors** |
| 브라우저 UI 노출·입력·버튼 | ✅ 실측 |
| 실제 `slipstream connect` 기동 | ✅ PID 확인 |
| 실패 감지 | ✅ `exit 1` → error |

### 8-3. 남은 것 (정직하게)
- **실제 상대 기기와의 성공적 세션은 미검증** — 이 맥북에 대응 호스트가 없어 `123456789` 는 실패합니다. 엔진·프로세스·상태·UI 까지 모두 검증했으나 **"진짜 원격 화면이 보이는지"는 확인 불가**
- 화면 스트림을 브라우저에 그리는 **렌더러 UI** 는 여전히 없음(`docs/remote-support.md` 의 `ol-remote-render` 미구현)
- `NOTICE` 수정(moltis→MIT)은 `~/openjavis_rust` 에서 **미커밋**(M 상태)

---

## 9. 렌더러 착수 → **잘못된 가정이었고, 더 나은 길을 찾음**

### 9-1. 문서를 확인한 결과
`docs/remote-support.md` 에는 **렌더러 구현체가 정의돼 있지 않았습니다.**
Slipstream CLI 를 직접 확인하니 구조가 드러났습니다:

| 명령 | 성격 |
|---|---|
| `slipstream connect <id>` | **헤드리스** — `"Stream statistics"` 만 출력. **테스트용** |
| `slipstream --connect <id> --password <pw>` | **GUI** — 창을 띄우고 **Metal 로 렌더** |

→ **`crates/ol-remote-render` 를 새로 만들 필요가 없습니다.** 화면을 그리는 것은 이미 있는 Slipstream GUI 입니다.
렌더러를 직접 만든다면 수천 줄을 다시 써야 하고, Metal/VideoToolbox 에 묶입니다.

### 9-2. 한 일: `ConnectMode { Headless, Gui }`

| 파일 | 변경 |
|---|---|
| `crates/ol-remote/src/lib.rs` | `ConnectMode` enum, `join(..., mode)`, `RemoteState.mode` |
| `crates/ol-server/src/main.rs` | `POST /api/remote/join` 가 `"mode": "gui"\|"headless"` 수용 |
| `apps/web/.../RemoteSettings.tsx` | 기본 `mode: "gui"`, 성공 시 "화면 창 열림" 표시 |

### 9-3. **실측: Slipstream GUI 창이 실제로 떴습니다**

- 웹 UI → `/api/remote/join {id:"123456789", password:"x", mode:"gui"}`
- 엔진 → `slipstream --connect 123456789 --password x` (PID 80813)
- **스크린샷 확인**: Slipstream 창에 **PARTNER ID `123456789`**, **PASSWORD `x`**, **ENGAGE** 버튼이 그대로 채워짐
  → 우리가 보낸 값이 실제 GUI 까지 전달됨을 육안 확인
- GUI 종료 → `state()` 가 감지 → 웹 UI 에 **"접속이 종료되었습니다"** 표시

### 9-4. 검증
```
cargo build -p ol-remote / -p ol-server     성공
cargo test  -p ol-remote                    12 passed
tsc -p apps/web                             0 errors
GUI 경로 실측                                 ✅ 창 열림 + 값 전달
```

### 9-5. 커밋
| 레포 | 커밋 |
|---|---|
| `~/openjavis_rust` | `e31bb46` NOTICE: moltis = MIT |
| `~/openjavis_rust` | `a0e4c97` gui connect mode |
| `~/openjavis` | `7bfce084` web: gui mode + 종료 상태 표시 |

### 9-6. 남은 것
- **실제 상대 기기와 성공 세션** — 여전히 미검증. GUI 창이 뜨고 값이 전달되는 것까지 확인했으나, **엔진이 상대 기기를 찾아 화면을 받아오는 것**은 대응 호스트가 필요
- 원격 제어 입력 주입(상대 화면 클릭/키보드)은 **Slipstream GUI 가 처리** — 우리 코드는 실행·상태만 담당(의도된 경계)

---

## 10. `openlive-rs` 전체 테스트 (`cargo test --workspace`)

### 10-1. 결과
```
42 passed · 0 failed · 0 warnings
```

| 크레이트 | 테스트 |
|---|---|
| `ol-remote` | 12 |
| `ol-core` | 10 |
| `ol-server` | 9 |
| `ol-live` | 6 |
| `ol-input`(Rust 쪽) | 5 |
| `ol-remote-render`(비어있음) | 0 |

### 10-2. 정리한 경고 (2건)
| 크레이트 | 제거한 의존성 | 이유 |
|---|---|---|
| `ol-remote` | `serde_json` | 실제 미사용 (직렬화는 서버의 axum `Json` 경유) |
| `ol-live` | `ol-core` | 실제 미사용 |

커밋: `575b1b5`

### 10-3. 확인 방법
```bash
cd ~/openjavis_rust/openlive-rs
cargo test --workspace
# → test result: ok. 42 passed (경고 0)
```
