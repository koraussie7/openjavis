# E4 WP4.4 전달 지시 — 실 엔진 최종 연동 ("마지막 조각")

> WORK ROOT: `/Users/brianyeon/openjavis_rust/openlive-rs` (branch `rust`, HEAD 기준)
> 상위: `PLAN-4agents-parallel.md` WP4.4 · 규칙: §7(자기 소유만), §0-1/0-2(WORK ROOT/오리진 읽기전용)

## 목표
`POST /voice/tts`·`POST /voice/stt` 를 **501 → 실제 200**(오디오 WAV / 텍스트)으로.
모델이 없는 환경에서는 **501(자기설명) 유지** — 게이트 무관, Node 노출 위험 없음.

## 현재 코드(실측)
- `crates/ol-voice/src/engine.rs` (E4 소유)
  - `SherpaTts::from_env()` — `SHERPA_TTS_MODEL/TOKENS/LEXICON/DICT_DIR/DATA_DIR`
  - `SherpaStt::from_env()` — `SHERPA_STT_ENCODER/DECODER/TOKENS/LANGUAGE/BPE_VOCAB/...`
  - `VoiceEngineProvider::synthesize(engine,text,voice)` → sherpa_tts 있으면 VITS 실합성, 없으면 빈 벡터(스텁)
  - `VoiceEngineProvider::transcribe(engine,audio)` → sherpa_stt 있으면 Whisper 실전사, 없으면 빈 문자열
  - WAV `encode_wav`/`decode_wav_to_samples` (roundtrip 테스트 통과, feature `sherpa`)
- `crates/ol-server/src/routes_voice.rs` (E2 소유)
  - `/voice/tts`·`/voice/stt` 현재 `engine_unimplemented` 501 반환

## 작업 (E4 → E2 순서)
1. **E4 (engine.rs)**
   - `from_env` 모델 로드 실패를 **명확한 reason**(`no_engine` 모델없음 / `engine_load_failed`)으로 구분해 반환.
   - `synthesize`: 스텁(빈 벡터) 대신, sherpa 없거나 모델 미로드면 **Err**(호출측이 501로 매핑). 빈 오디오 200 금지.
   - `transcribe`: 동일 — 스텁 빈 문자열 대신 Err.
   - PCM 입력 경로(`/voice/stt` raw PCM)와 WAV 경로 둘 다 지원: PCM이면 `encode_wav` 거치지 말고 직접 sample 변환.
2. **E2 (routes_voice.rs)**
   - `Err(reason)` 을 501 `{error:"not_implemented", owner:"E4", reason}` 로 매핑(현 계약 유지).
   - 성공 시 tts=`200` + `Content-Type: audio/wav`(RIFF), stt=`200` + `{text}`.
   - sherpa 빌드 여부는 런타임 기능 플래그가 아니라 **에러 reason** 으로 판정(모델 없으면 501).
3. **빌드/배포**
   - 서버를 `--features sherpa` 로 빌드하는 경로를 `deploy/` 에 기록(docker/launchd). 워크스페이스 기본은 off 유지.
   - 모델 파일 위치·env 계약을 `deploy/` README 에 문서화(모델은 커밋 금지, 런타임 경로 주입).

## 검증
- `cargo test -p ol-voice` 36 / `--features sherpa` 38 유지.
- `cargo test -p ol-server` 초록(tts/stt 200·501 케이스 추가).
- 실서버: tts 유효요청 200 + `RIFF` 매직, stt WAV 업로드 200 + `{text}`; 모델 없으면 501 유지.

## 금지
- 모델 바이너리·ONNX 를 git 에 커밋 금지(gitignore).
- 오리진(`~/openjavis`) 수정 금지. `routes_voice.rs` 는 E2, `engine.rs` 는 E4 소유 — 서로 파일 침범 금지.
- WP2.3/2.4(게이트 이후) 손대지 말 것.
