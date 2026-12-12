# Chatterbox TTS 통합 설계 (한국어 음성 복제)

> 상태: **후보 확정, CPU 실측 진행 중**
> 대상: [`devnen/Chatterbox-TTS-Server`](https://github.com/devnen/Chatterbox-TTS-Server) (MIT) /
> 모델 [`ResembleAI/chatterbox`](https://huggingface.co/ResembleAI/chatterbox) (MIT)

## 1. 왜 이 후보인가

5개 후보를 실측 비교한 결과, **한국어 + 음성 복제를 동시에 만족하는 것은 Chatterbox 뿐**이다.

| 저장소 | 한국어 | 복제 | 라이선스 | 판정 |
|---|---|---|---|---|
| **Chatterbox ML** | ✅ `ko` (23개 언어) | ✅ zero-shot | MIT | **채택** |
| OpenVoice V2 | ✅ `kr.pth` | ✅ (음색만) | MIT | 차선 |
| LuxTTS | ❌ (영문 토큰 360개) | ✅ | Apache-2.0 | 영어 전용 |
| VieNeu-TTS | ❌ (베트남어) | ✅ (v4 비공개) | ? | 언어 불일치 |
| FurkanGozukara/Stable-Diffusion | — | — | GPL-3.0 | 튜토리얼(엔진 아님) |

### 실측 근거

- HF API: `license: mit`, `language: [ar da de el en es fi fr he hi it ja ko ms nl no pl pt ru sv sw tr zh]`
- 모델 카드: `multilingual_model.generate(text, language_id="ko")`
- "cross-language voice cloning" — **한국어 목소리로 영어 발화 가능**
- 다운로드 397만, 벤치마크에서 ElevenLabs 대비 선호 보고

## 2. 모델 구성 (실측)

| 파일 | 크기 | 역할 |
|---|---|---|
| `t3_mtl23ls_v3.safetensors` | 2.0 GB | T3 (Llama3 백본, 23개 언어) |
| `s3gen_v3.safetensors` | 1.0 GB | s3gen (스피치 토큰 → 멜) |
| `ve.safetensors` | 5.4 MB | voice encoder (복제용) |
| `conds.pt` | 107 KB | 기본 조건 |
| `mtl_tokenizer.json` / `grapheme_mtl_merged_expanded_v1.json` | — | 다국어 토크나이저 |

**총 약 3.2 GB.** LuxTTS(131MB)·오픈보이스(131MB converter)보다 훨씬 크다.

## 3. 아키텍처 — 왜 별도 프로세스인가

우리 `ol-server` 는 **순수 Rust** 다(sherpa / ort). Chatterbox 는 **PyTorch** 이므로
같은 프로세스에 넣을 수 없다.

```
브라우저 → Next(:3000) → Rust ol-server(:8899)
                            ├─ sherpa  (영어 TTS, STT)
                            ├─ ort     (한국어 TTS piper-plus, Nemotron FFI)
                            └─ Chatterbox(:8004, Python)   ← 음성 복제 전용
```

**이 패턴은 이미 존재한다**: 기존 Node 경로가 `piper_ko_server.mjs`(:8121)를
프록시하고 있었다. 즉 "작은 Python 사이드카"는 이 프로젝트의 기존 관례다.

### 경계 원칙 (지킬 것)

1. **음성 복제가 요청될 때만** Chatterbox 를 호출한다. 기본 TTS 는 sherpa/ort 로 처리.
2. Chatterbox 가 죽어도 **기본 TTS 는 계속 동작**해야 한다(회로 차단).
3. 모델(3.2GB)은 **저장소에 넣지 않는다**. 서버 시작 시 HF 캐시에 받는다.
4. 응답은 **raw f32 + octet-stream + x-sample-rate** — 기존 TTS 계약과 동일.

## 4. API 계약 (제안)

### 음성 프로필 등록

```
POST /voice/profile
  body: audio (raw f32, 10~30초 권장)
  → 200 { "profileId": "...", "durationSec": 12.3, "sampleRate": 24000 }
```

내부: Chatterbox `audio_prompt_path` 로 참조 오디오 전달.
프로필은 **최소 정보만** 저장(사용자 동의 필요).

### 복제 TTS

```
POST /voice/tts
  body: { "text": "안녕하세요", "engine": "chatterbox", "profileId": "..." }
  → 200 octet-stream (raw f32) + x-sample-rate + x-voice-engine: chatterbox
```

### 폴백

Chatterbox 미기동/타임아웃 시:
- `503` + `{"error":"clone_unavailable","fallback":"piper"}` — 호출측이 기본 TTS 로 재시도
- **조용히 다른 목소리로 대체하지 않는다**(사용자 혼란).

## 5. 리스크

| 리스크 | 영향 | 완화 |
|---|---|---|
| **CPU 속도** | 0.5B, Intel → RTF > 1 가능 | **실측 필요**. 실시간 대화에는 부적합할 수 있음 |
| **워터마크 강제** | Perth 불가시 워터마크 제거 불가 | 고지. 오히려 남용 방지에 유리 |
| **한국어 품질** | 전용 파인튜닝 없음(중/스/포/힌디만) | 실측 후 판단 |
| **의존성** | Python 3.10~3.11, torch | 사이드카로 격리 |
| **메모리** | 3.2GB 모델 + torch | 32GB 기기에서 여유 있음 |
| **프라이버시** | 사용자 목소리 저장 | 프로필 암호화, 삭제 API 필수 |
| **남용** | 타인 목소리 복제 | 등록 시 동의 확인 UI (웹 측) |

## 6. 실측 계획

1. `.venv` 에 `chatterbox-tts` 설치 (Python 3.13 호환 확인)
2. CPU 로 한국어 1문장 합성 → **소요 시간** 측정
3. 복제: 참조 오디오 10초 → 같은 문장 재합성 → **화자 유사도** 청취 판단
4. 결과를 이 문서에 기록

## 7. 다음 단계

- [ ] CPU 실측 완료
- [ ] RTF ≤ 0.5 면 실시간 대화 가능 → `/voice/tts` 에 `engine: "chatterbox"` 추가
- [ ] RTF > 1 이면 **비실시간 경로만**(예: 알림 음성, 사전 생성)으로 제한
- [ ] 음성 프로필 저장/삭제 API (E2)
- [ ] 웹 UI 동의 흐름 (앱 측)
