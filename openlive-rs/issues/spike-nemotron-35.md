# 스파이크: Nemotron 3.5 Streaming STT (2026-12-12)

> 결론: **모델은 sherpa-rs-sys 0.6.8 로 구동할 수 없다.** 구현(FFI 래퍼)은 완성했으나
> C 라이브러리 버전이 모델보다 낡아 실패한다. sherpa-onnx 업그레이드 후 재시도 가치가 있다.
>
> 그 전까지 한국어 STT 는 **현재 프로덕션 경로(Node/Cohere Transcribe / Edge)** 를 유지한다.

## 왜 시도했나

스크린샷의 UI 가 `Nemotron 3.5 Streaming — 28 languages` 를 보여줬고,
`native-models.ts` 의 `NEMOTRON_35_LANGS` 에 **`ko`** 가 있었다.
우리가 실험하던 whisper-tiny 는 한국어 성능이 낮았으므로 더 나은 선택지로 보였다.

## 실패 원인 (실측)

| 항목 | 값 |
|---|---|
| 모델 출시 | **2026-06-11** |
| sherpa-rs / sherpa-rs-sys | **0.6.8** |
| 모델 구성 | encoder.int8(657MB) + decoder.int8(15MB) + joiner.int8(9.5MB) + tokens.txt |
| 토큰 | 13,088개, 그중 41개가 언어 태그(`<ko-KR>`, `<en-US>` …) |

시도한 설정과 결과:

1. `model_type="nemo_transducer"`, `modeling_unit="bpe"`
   → C++ **abort** (Rust 가 foreign exception 을 못 잡음)
2. `model_type=""` (자동 감지), `modeling_unit="bpe"`
   → sherpa C API `Validate()` 실패:
     `bpe_vocab: '' does not exist`
3. `modeling_unit=""`
   → 다시 abort

**핵심:** 이 모델은 `bpe.vocab` 을 요구하는데 배포본에 **그 파일이 없다**.
더 새로운 sherpa-onnx 는 언어 태그 토큰으로 BPE 를 대체하는 경로를 지원하지만,
0.6.8 의 `Validate()` 는 이를 허용하지 않는다.

## 구현 산출물 (버전 업 시 재사용)

`crates/ol-voice/src/online_stt.rs` — feature `online-stt`

- `sherpa-rs-sys` 의 bindgen 바인딩으로 **online recognizer C API 직접 호출**
  (sherpa-rs 의 Rust 래퍼에는 offline 만 있다)
- `OnlineRecognizer::new/transcribe/transcribe_streaming`
- `Stream`: accept / is_ready / decode / is_endpoint / reset / finish / result
- `Drop` 에서 C 자원 해제
- 테스트 3건(설정 검증, env, 기본값) — 라이브러리 버전과 무관하게 유효

이 코드는 **sherpa-onnx 만 올리면 그대로 동작**한다. 모델 로딩 경로가 C API 표준이다.

## 다음에 할 일

1. `sherpa-rs-sys` 를 최신(=모델 지원) 버전으로 올린다.
   - 주의: sherpa 가 onnxruntime 을 링크하므로, 올릴 때 ORT 버전도 함께 움직인다.
     `ol-voice` 의 `ort-tts`(load-dynamic)와 충돌하지 않는지 재확인 필요.
2. 그 상태에서 `online_stt` 예제로 한국어 인식률 측정.
3. 여전히 부족하면 `whisper-small`(한국어) 또는 한국어 특화 ASR 비교.

## 현재 한국어 STT 권장

- **제품 경로 유지**: Node 에이전트의 Cohere Transcribe / Edge (UI 에서 Active)
- Rust 로 이전하려면 위 1번(버전 업)이 선행 조건
