# 스파이크: 한국어 TTS 경로 (2026-12-12)

> 결론: **`melo_web/piper-plus.onnx` 는 sherpa-rs 로 로드할 수 없다.** 원인은 모델 결함이 아니라
> **입력 시그니처 불일치**다. 한국어 TTS 는 ① ort 직접 호출 ② sherpa 공식 한국어 모델
> ③ 기존 Node `:8121` 유지 중 하나를 골라야 한다.

## 1. 무엇이 실패했나

`SHERPA_TTS_MODEL=melo_web/piper-plus.onnx` 로 실행하면 **프로세스가 abort** 한다
(Rust panic 이 아니라 C++ 레벨 종료 → `cargo run` 출력도 남지 않는다).

원인: sherpa-rs 0.6.8 의 `VitsTts` 는 **표준 VITS 입력 3개**(`input`, `input_lengths`, `scales`)를 넣는다.
이 모델은 **입력 5개**를 요구한다:

```
input          int64 [1, n]
input_lengths  int64 [1]
scales         float32 [3]
sid            int64 [1]     ← sherpa 가 넣지 않음
res            ???           ← sherpa 가 넣지 않음
```

즉 **"모델이 이상한 것"이 아니라 "로더가 다른 계열"** 이다. `piper-plus` 는
파이퍼 포크가 아니라 **다화자(multi-speaker) 확장**이고, `sid`(화자 ID)를 명시적으로 받는다.

## 2. 지금 Node 는 어떻게 하고 있나 (동작 중)

`~/openjavis/melo_web/piper_ko_server.mjs` — **onnxruntime-web(WASM)** 로 직접 세션을 돌린다.

```js
const CFG = JSON.parse(readFileSync('piper-plus.onnx.json'));
const SR  = CFG.audio.sample_rate;      // 22050
const PID = CFG.phoneme_id_map;         // 문자 → id
feeds = { input, input_lengths, scales, sid }   // sid 지정
sess.run(feeds)
```

핵심 차이:
- **전처리를 직접** 한다 — `text.normalize('NFD')` 후 `phoneme_id_map` 으로 id 화.
  (한국어 음절 분해를 NFD 로 처리)
- **`sid` 를 준다** — sherpa-rs 의 `VitsTts::create(text, sid, speed)` 는 sid 를 받지만,
  내부적으로 모델에 넘기는 feed 텐서에는 포함되지 않는다.

## 3. 왜 espeak-ng-data 가 필요한 영어 모델은 되나

`piper-en_US-lessac-medium-int8` (검증됨: 200 + 실제 음성) 은 **espeak-ng 로 음소화**하고
입력 3개만 쓰는 **표준 VITS** 다. sherpa-rs 의 `data_dir` + `tokens.txt` 경로가 정확히 이 경우다.

```
영어: text --espeak--> phonemes --tokens.txt--> ids --VITS(3입력)--> audio   ✅
한국어: text --NFD--> phonemes --phoneme_id_map--> ids --VITS(5입력)--> audio  ❌ sherpa 경로 없음
```

## 4. 선택지

| 안 | 작업량 | 위험 | 비고 |
|---|---|---|---|
| **(a) ort 백엔드 추가** — `ort` crate 로 onnxruntime 직접 호출, Python/JS 로직을 Rust 로 이식 | 중 | 낮 | Node 스크립트를 Rust 로 그대로 옮기는 셈. 입력 4개·sid·NFD 모두 제어 가능. `issues/spike-sherpa-vs-ort.md` 의 STT 결론(ort 우위)과 방향 일치 |
| **(b) sherpa 공식 한국어 모델 도입** | 소 | 중 | sherpa 는 `ko` 지원 piper 모델을 배포하지 않는다(공식 목록: en/zh/es/fr/de 등). 커뮤니티 변환 모델은 3입력 표준이어야 함 — **검증 필요** |
| **(c) Node `:8121` 유지** | 0 | 낮 | Node 제거 목표와 정면 충돌. 임시로만 허용 |

## 5. 권고

**(a) ort 백엔드** 다. 근거:
1. sherpa-rs 로는 이 모델을 **구조적으로** 못 쓴다(sid feed 부재). 버전 업으로 해결되지 않는다.
2. Node 스크립트가 **150줄 미만**의 단순 ORT 호출이라 이식 비용이 작다.
3. STT 스파이크 결론과 같은 방향이라 **백엔드를 하나로 통일**할 수 있다.

## 6. 재현

```bash
# 영어 (성공) — 200 + RIFF
SHERPA_TTS_MODEL=~/openjavis/data/data/models/piper-en_US-lessac-medium-int8/en_US-lessac-medium.onnx \
SHERPA_TTS_TOKENS=.../tokens.txt SHERPA_TTS_DATA_DIR=.../espeak-ng-data \
DYLD_LIBRARY_PATH=target/debug ./target/debug/ol-server

# 한국어 (abort) — 프로세스 종료, 로그 없음
SHERPA_TTS_MODEL=~/openjavis/melo_web/piper-plus.onnx \
SHERPA_TTS_TOKENS=/tmp/piper_tokens.txt \
DYLD_LIBRARY_PATH=target/debug ./target/debug/ol-server
```
