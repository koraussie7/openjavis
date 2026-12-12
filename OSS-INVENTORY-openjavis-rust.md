# 오픈소스 사용 기록 (Open Source Inventory)

> 대상: `/Users/brianyeon/CodeGPT/openjavis-rust` (Rust 네이티브 모듈)
> 확인일: 2026-12-09 · 라이선스는 **crates.io 버전별 API**로 확인

---

## 0. 요약

| 항목 | 상태 |
|---|---|
| 이 레포 라이선스 | **MIT** (`LICENSE`, "Copyright (c) 2026 OpenJavis contributors") |
| 직접 선언된 3rd-party 크레이트 | **29개** |
| 라이선스 성격 | **전부 permissive** (MIT / Apache-2.0 / ISC / 0BSD / Zlib) — **GPL·AGPL·상용 없음** |
| **`Cargo.lock`** | ✅ **생성됨** (2026-12-09) — `ol-input` 137개, `openlive-cu` 147개 패키지 고정 |
| **`THIRD-PARTY-NOTICES` 파일** | ❌ 아직 없음 (`cargo about`로 생성 필요) |

> ✅ **전이 의존성 실측 완료** (`cargo license --json`, Cargo.lock 기준)
>
> | 라이선스 | ol-input | openlive-cu |
> |---|---|---|
> | Apache-2.0 OR MIT | 79 | 91 |
> | MIT | 24 | 24 |
> | Apache-2.0 OR MIT OR Zlib | 18 | 12 |
> | Apache-2.0 (단독) | 2 | 6 |
> | 0BSD 계열 | 2 | 5 |
> | ISC / Zlib / BSL-1.0 / Unlicense / BSD | 7 | 6 |
> | (Apache-2.0 OR MIT) AND Unicode-3.0 | 1 | 1 |
> | **총 패키지** | **137** | **147** |
>
> **GPL·AGPL·SSPL: 0건.** 유일한 LGPL 항목은 `r-efi`(Apache-2.0 **OR** LGPL-2.1-or-later **OR** MIT)로,
> **MIT를 선택**하면 의무가 없습니다(Windows UEFI 전용, 링크되지 않음).
> `BSL-1.0`(Boost, permissive)와 `Unicode-3.0`(데이터 라이선스)도 재배포 가능.

---

## 1. `native/ol-input` — 데스크톱 입력·클립보드·OCR·캡처

| 크레이트 | 버전 | 라이선스 | 플랫폼 | 용도 |
|---|---|---|---|---|
| `napi` | 3 (napi4) | MIT | 전체 | Node 애드온 ABI |
| `napi-derive` | 3 | MIT | 전체 | `#[napi]` 매크로 |
| `napi-build` | 2 | MIT | build | 빌드 스크립트 |
| `handy-keys` | 0.3 | MIT | 전체 | 전역 키보드 훅 |
| `arboard` | 3 | MIT OR Apache-2.0 | 전체 | 클립보드 |
| `png` | 0.18 | MIT OR Apache-2.0 | 전체 | PNG 인코딩 |
| `objc2` | 0.6 | MIT | macOS | ObjC 런타임 |
| `objc2-foundation` | 0.3 | MIT | macOS | NSString/NSData |
| `objc2-app-kit` | 0.3 | Zlib OR Apache-2.0 OR MIT | macOS | NSPasteboard/NSWorkspace |
| `objc2-vision` | 0.3 | Zlib OR Apache-2.0 OR MIT | macOS | **VNRecognizeText (OCR)** |
| `objc2-core-foundation` | 0.3 | Zlib OR Apache-2.0 OR MIT | macOS | CF 타입 |
| `objc2-core-graphics` | 0.3 | Zlib OR Apache-2.0 OR MIT | macOS | CGEvent/CGImage |
| `windows` | 0.62 | MIT OR Apache-2.0 | Windows | Win32/GDI/Media.Ocr |
| `x11rb` | 0.14 | MIT OR Apache-2.0 | Linux | X11 |

## 2. `crates/core` — 프로토콜

| 크레이트 | 라이선스 | 용도 |
|---|---|---|
| `serde` | MIT OR Apache-2.0 | 직렬화 |
| `serde_json` | MIT OR Apache-2.0 | NDJSON 프로토콜 |
| `base64` | MIT OR Apache-2.0 | 이미지 전송 |
| `image` | MIT OR Apache-2.0 | PNG/JPEG 인코딩 |

## 3. `crates/helper`

| 크레이트 | 버전 | 라이선스 | 용도 |
|---|---|---|---|
| `interprocess` | 2 | **0BSD** OR Apache-2.0 | 로컬 소켓 |
| `widestring` | 1 | MIT OR Apache-2.0 | Windows |
| `libc` | 0.2 | MIT OR Apache-2.0 | macOS FFI |

## 4. `crates/platform-linux`

| 크레이트 | 버전 | 라이선스 | 용도 |
|---|---|---|---|
| `atspi-common` | 0.14 | Apache-2.0 OR MIT | 접근성(AT-SPI) |
| `zbus` | 5.19 | MIT | **D-Bus** (xdg-desktop-portal) |
| `x11rb` | 0.14 (xtest) | MIT OR Apache-2.0 | X11 입력 주입 |
| `libloading` | 0.9 | **ISC** | dlopen |
| `futures-util` | 0.3 | MIT OR Apache-2.0 | async |
| `futures-lite` | 2.6 | Apache-2.0 OR MIT | async |
| `async-io` | 2.4 | Apache-2.0 OR MIT | async IO |
| `image` | — | MIT OR Apache-2.0 | 캡처 인코딩 |

## 5. `crates/platform-macos`

| 크레이트 | 버전 | 라이선스 | 용도 |
|---|---|---|---|
| `objc2-screen-capture-kit` | 0.3.2 | Zlib OR Apache-2.0 OR MIT | **SCStream/SCScreenshotManager** |
| `objc2-application-services` | 0.3.2 | Zlib OR Apache-2.0 OR MIT | **AXUIElement** (접근성) |
| `objc2-app-kit` | 0.3.2 | Zlib OR Apache-2.0 OR MIT | NSApplication |
| `objc2-core-graphics` | 0.3.2 | Zlib OR Apache-2.0 OR MIT | CGEvent/CGBitmapContext |
| `objc2-foundation` / `objc2-core-foundation` / `objc2` | 0.3 / 0.6 | MIT | 기반 |
| `block2` | 0.6 | MIT | ObjC 블록 |
| `libc` | 0.2 | MIT OR Apache-2.0 | FFI |
| `image` | — | MIT OR Apache-2.0 | 인코딩 |

## 6. `crates/platform-windows`

| 크레이트 | 버전 | 라이선스 | 용도 |
|---|---|---|---|
| `windows` | 0.62.2 | MIT OR Apache-2.0 | WinRT `Graphics_Capture`, `Win32_Graphics_Dxgi`, `Win32_System_RemoteDesktop` |

---

## 7. 라이선스 집계

| 라이선스 | 개수 |
|---|---|
| MIT (단독) | 11 |
| MIT OR Apache-2.0 계열 | 15 |
| Zlib OR Apache-2.0 OR MIT | 5 (objc2-* 프레임워크) |
| ISC | 1 (`libloading`) |
| 0BSD OR Apache-2.0 | 1 (`interprocess`) |
| **GPL / AGPL / 상용** | **0** ✅ |

**MIT로 재배포 가능.** Apache-2.0 구성요소가 있으므로 **NOTICE 전달 의무**만 이행하면 됩니다.

---

## 8. 미비 항목 (해야 할 일)

1. ~~**`Cargo.lock` 생성·커밋**~~ ✅ **완료** (`native/ol-input/Cargo.lock` 33KB, `native/openlive-cu/Cargo.lock` 36KB)
   - **커밋은 아직 안 함** — `git add` 후 커밋 필요
2. **`THIRD-PARTY-NOTICES.md` 생성** — 전이 의존성 포함
   ```bash
   cargo install cargo-about cargo-deny
   cargo about generate about.hbs > THIRD-PARTY-NOTICES.md
   cargo deny check licenses
   ```
3. **Apache-2.0 NOTICE 전달** — 배포물(앱/설치본)에 동봉
4. **`cargo-deny` CI** — GPL 유입 차단
   ```toml
   # deny.toml
   [licenses]
   allow = ["MIT", "Apache-2.0", "ISC", "0BSD", "Zlib", "Unicode-3.0"]
   ```
5. `docs/router-candidates.md`의 라이선스 경고 이행 — 라우터 도입 시 해당 LICENSE/NOTICE 재확인

---

## 9. 이 문서 범위 밖

- `~/openjavis`(Next.js/Node) 의존성은 별도 `package.json` 추적 필요
- Rust **LLM 라우터**는 이 레포에 없음 → 해당 오픈소스 미포함
- `SwarmLLM`(별도 Rust 프로젝트)은 무관
