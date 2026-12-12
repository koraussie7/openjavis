# 라우터 후보 비교 — OpenLive 통합 관점

> 조사일: 2026-12-09 · 대상: OpenLive(`~/openjavis`) 에 "없는 기능(멀티프로바이더 라우팅/OAuth 세션/프록시)만" 붙이기 위한 게이트웨이 후보 비교
> 결론 요약: **게이트웨이는 `ngnawfal/omniroute-rs` 를 쓴다.** 데스크톱 쉘 이식은 `chalaha728-lab/omniroute-tauri` 를 **참고만** 한다.

## 0. OpenLive 가 이미 가진 것 (중복 방지)

| 항목 | 위치 | 비고 |
|---|---|---|
| 프로바이더 15종 레지스트리 | `packages/harness/src/registry.ts` | `anthropic` / `openai` / `openai-chat` 3 다이얼렉트 |
| **로컬 라우터 확장점** | `registry.ts` → `{ id: "omniroute", baseURL: "http://127.0.0.1:20129/v1", keyless: true }` | **포트 20129 고정** |
| MCP 커넥터 OAuth(PKCE) | `services/agent/src/connectors/oauth.ts` | 토큰 암호화 로컬 저장 |
| 음성(Jev/LiveKit) | `services/jev/`, `services/agent/src/live/` | 웹 음성통화 |
| 컴퓨터 제어 | `native/openlive-cu` (Rust) | 화면/클릭/입력 |

→ 따라서 **채팅·음성·스킬·세션은 재통합하지 않는다.** 라우팅/페일오버/계정·프록시 회전만 가져온다.

## 1. 후보 저장소

| 저장소 | 성격 | 언어 | 포트 | 핵심 |
|---|---|---|---|---|
| [oxiroute](https://github.com/pyr0ken/oxiroute) | 게이트웨이 재작성 | Rust | **20200** | 19 combo, OAuth 세션풀+**브라우저 지문 회전**, SOCKS5 |
| [omniroute-rs (chalaha728)](https://github.com/chalaha728-lab/omniroute-rs) | 게이트웨이 재작성 | Rust | 20129 | 40 프로바이더, MCP/RTK/guardrails/webhooks |
| [omniroute-rust (liudasheng)](https://github.com/liudasheng/omniroute-rust) | 게이트웨이 재작성 | Rust | 20129 | 146 프로바이더, Anthropic 네이티브, 10 combo, LRC, 에그레스 프록시 풀 |
| **[omniroute-rs (ngnawfal)](https://github.com/ngnawfal/omniroute-rs)** | 게이트웨이 재작성 | Rust | **20129** | **394 프로바이더/3,239 모델, 22 전략, OAuth 17, MITM 프록시, A2A/MCP** |
| [kestral](https://github.com/i-iz-adam/kestral) | 에이전트 데스크톱 | Tauri+React | — | Planning Mode 승인 흐름, 서브에이전트 격리 |
| [omniroute-tauri (chalaha728)](https://github.com/chalaha728-lab/omniroute-tauri) | Electron→Tauri 쉘 | Tauri | 20129 (참고용) | 백엔드는 Node 그대로, 쿠키로그인 미이식 |

## 2. 최종 선택: `ngnawfal/omniroute-rs`

선택 이유:
- **포트 20129** — OpenLive `registry.ts` 의 `omniroute` 항목과 **정확히 일치**(주소 수정 불필요)
- **Anthropic 네이티브(`/v1/messages`)** + OpenAI Chat/Responses + Gemini — OpenLive 3 다이얼렉트 모두 커버
- **OAuth 17 프로바이더(PKCE S256 / Device-Code) + 백그라운드 토큰 리프레시** — "OAuth 세션풀" 요구의 대부분 충족
- **MITM TLS 프록시(자체 CA) + SOCKS** — 웹 쿠키 회전까지
- **MCP 24 툴 + A2A v0.3/v1.0** — OpenLive 에이전트 툴 소스 연결 가능
- **102 tests / 14 크레이트**, 메모리 ~15–25MB, ARM64/RPi 지원
- RTK+Caveman 압축, 시맨틱 캐시, guardrails/PII vault, `jev` 라우팅 전략

## 3. 비교 분석: ngnawfal/omniroute-rs vs chalaha728-lab/omniroute-tauri

| 항목 | **ngnawfal/omniroute-rs** | **chalaha728-lab/omniroute-tauri** |
|---|---|---|
| 본질 | 게이트웨이 **재작성** | 데스크톱 **쉘 이식** |
| 백엔드 | 순수 Rust(14 크레이트) | **Node.js OmniRoute 그대로**(sidecar) |
| 메모리 | ~15–25MB | Node 서버(수백 MB) |
| 바이너리 | ~10–11MB 단일 | 설치본 ~300MB |
| 프로바이더 | **394 / 3,239 모델** | 290(원본) |
| 와이어 | 5종(OpenAI/Anthropic/Responses/Gemini/legacy) | 원본 의존 |
| 라우팅 | **22 전략** | 원본 |
| OAuth | **✅ 17종 PKCE/Device-Code** | Next.js가 처리(리다이렉트만) |
| 쿠키 세션 로그인 | ✅ MITM | ❌ **미이식** |
| 프록시 | ✅ MITM TLS + SOCKS | ❌ |
| MCP/A2A | ✅ 24툴 / v0.3·v1.0 | ❌ |
| 테스트 | 102 | 빌드 CI만 |
| OpenLive 꽂기 | **포트 일치, 바로** | 포트는 같아도 백엔드가 Node |
| 성능 이득 | **큼** | **없음** |
| 용도 | **게이트웨이 통합** | **Electron→Tauri 전환 참고** |

> **경계 확정 (2026-12-10)**
> - 게이트웨이 구현: **`ngnawfal/omniroute-rs` 만 사용.** (포트 20129, `/v1` OpenAI 호환)
> - 데스크톱 쉘(`chalaha728-lab/omniroute-tauri`): **참고만.** 코드/백엔드/프로바이더 레지스트리를 이식하지 않는다.
> - OpenLive 는 omniroute-rs 에 **HTTP 클라이언트로만** 붙는다(`registry.ts` 확장점). tauri 저장소는 의존성에 넣지 않는다.


## 4. 통합 패치안 — `registry.ts` 의 `omniroute` 항목

### 문제
현재 항목은 `keyless: true`(키 불필요). 그러나 omniroute-rs 는 **게이트웨이 인증 키**(`OMNIROUTE_API_KEY`)를 요구하거나, 키가 없으면 "all providers failed". 또한 모델 문자열이 **`provider/model`** 형식(`openai/gpt-4o`, `anthropic/claude-sonnet-4-5`)이다.

### 패치안 (권고: A안 — 기존 확장점 재사용, OpenLive-first 원칙)

```ts
// packages/harness/src/registry.ts, BUILTIN_PROVIDERS 안 (142행 근처)
{
  id: "omniroute",
  name: "OmniRoute (local)",
  protocol: "openai-chat",
  baseURL: "http://127.0.0.1:20129/v1",     // ngnawfal/omniroute-rs 기본 포트
  // keyless 제거: 게이트웨이는 API 키를 요구한다. 키가 없으면 서버에서만 환경키 사용.
  envKeys: ["OMNIROUTE_API_KEY", "OMNIROUTE_API_KEY_MASTER"],
  catalogId: undefined,                      // /v1/models 로 라이브 목록 조회
},
```

**핵심 3가지**
1. **`keyless: true` → 제거**
   - `services/agent/src/providers.ts:63` `if (!apiKey && !provider.keyless) return null;`
   - `registry.ts:289` `ready = ... || provider.keyless || hasKey || envKey(provider)`
   - `keyless`를 남기면 **키 없이 준비됨(ready)** 으로 판정 → 실제 401.
   - 제거하면 키가 설정/환경에 있을 때만 ready → UI에서 **키 필요 표시**가 정확해진다.
2. **`envKeys`** — 사용자가 `OMNIROUTE_API_KEY` 를 `.env`/설정에 넣으면 자동 ready.
   - 키는 `omniroute-rs keys create` 로 발급(대시보드 API Keys) 또는 `.env` 의 `OMNIROUTE_API_KEY`.
3. **모델 문자열 형식** — OpenLive UI 가 `provider/model` 또는 `anthropic/claude-...` 을 그대로 보내야 함.
   - `catalog.ts` 가 `/v1/models` 를 읽으므로 **모델 목록은 자동 동기화**(`catalogId` 불필요).
   - 사용자가 모델을 picker 에서 고르면 그 **id 그대로** 보내지는지 확인 필요(`providers.ts`의 model 전달 경로).

### 기동 방식 (게이트웨이 측, OpenLive 외부)
```bash
# 로컬
OMNIROUTE_API_KEY=sk-or-local-... omniroute-rs serve --port 20129
# 또는
omniroute-rs keys create --label openlive  # → sk-... 발급 후 OpenLive 설정에 입력
```

### 검증 체크리스트
- [ ] `curl http://127.0.0.1:20129/v1/models -H "Authorization: Bearer $OMNIROUTE_API_KEY"` → 200
- [ ] OpenLive 설정에서 키 입력 → 프로바이더 `ready` 표시
- [ ] 채팅 1회 → `.env` 의 `FAILOVER_ORDER` 대로 failover 확인
- [ ] `/v1/messages`(Anthropic 다이얼렉트)로도 호출되는지
- [ ] 키 없이 호출 시 **503/401 이 "키 필요" UI 로** 표시되는지(조용히 실패하지 않음)

## 5. 리스크 / 주의

| 리스크 | 설명 | 대응 |
|---|---|---|
| **ToS / 안티봇** | OAuth 다중계정·브라우저 지문/MITM 쿠키 회전은 각 AI 서비스 약관 위반·계정 정지 가능 | 개인비서 목적이면 **공식 API 키 + failover**만 사용. MITM/지문 회전은 기본 비활성 |
| **자체 CA 신뢰** | MITM 프록시는 OS 신뢰 저장소에 Root CA 설치 | 사용자가 명시적으로 켤 때만. 기본 off |
| **키 저장** | OpenLive 는 키를 서버 측 저장소/환경에 보관 | 브라우저로 내보내지 않음(이미 그 구조) |
| **라이선스** | omniroute-rs/save license 확인(README 상 MIT 계열) | 배포 전 LICENSE 파일 재확인 + NOTICE 추가 |
| **모델 형식** | `provider/model` 프리픽스 | picker 동기화 후 실제 요청 모델 확인 |

## 6. 차기 후보(참고)

- **kestral**: 게이트웨이 아님. **Planning Mode(승인 게이트)** 설계를 `native/openlive-cu` 에 적용하는 참고 자료.
- **omniroute-tauri**: 게이트웨이 아님. OpenLive Electron→Tauri 전환 시 **sidecar spawn / `electronAPI` shim / `wait_for_server`** 패턴 참고.
- **liudasheng/omniroute-rust**: ngnawfal 보다 프로바이더 적지만 대시보드 76페이지·LRC 등 참고. ngnawfal 이 포괄적으로 상위 호환.
