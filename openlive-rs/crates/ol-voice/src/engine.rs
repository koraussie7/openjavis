// ⛔ DO NOT COPY THIS FILE ELSEWHERE.
// OpenLive Rust has a single home: openlive-rs. Frozen copies exist under
// ~/openjavis_rust/native, ~/CodeGPT/openjavis-rust/native, ~/CodeGPT/openlive/native,
// ~/openjavis/native — never edit those. Read ../AGENTS.md before changing anything.

//! ol-voice::engine — `VoiceEngineProvider` 구현 (E4 전담).
//!
//! 설계: 실제 오디오 I/O 는 **호출측(콜백)** 이 담당하고, 이 모듈은
//! 엔진 선택·상태 조회·실행 위임만 맡는다. 그래야 TS 앱과 Rust 서버
//! 양쪽에서 동일한 트레이트 객체를 공유할 수 있다.
//!
//! WP4.0 스파이크 결정(issues/spike-sherpa-vs-ort.md): STT 는 sherpa-rs 를
//! 1순위로 하되, 실제 오디오 드라이버는 호출측이 주입한다.
//!
//! sherpa 연동(feat "sherpa"):
//! - TTS: chobits_sherpa_rs::tts::VitsTts — VITS 모델로 텍스트 → 오디오 샘플 → WAV 바이트
//! - STT: chobits_sherpa_rs::whisper::WhisperRecognizer — Whisper로 오디오 샘플 → 텍스트
//! 모델 경로는 환경변수에서 주입. env 변수가 없으면 기존 스텁(빈 결과)으로 폴백.

#[cfg(feature = "sherpa")]
/// `/voice/stt` 가 받는 raw PCM 의 표준 샘플레이트.
///
/// Node 원본(`services/agent/src/voice/routes.ts`)이 클라이언트에서 16kHz mono s16le 를
/// 보내도록 규정한다. WAV 가 오면 헤더에서 읽은 값을 우선한다.
pub use crate::resample::STT_SAMPLE_RATE;

/// 바이트가 raw **f32 LE** PCM 인지 판별한다.
///
/// Node/웹은 항상 f32 를 보낸다(`pcmFromBytes`: `new Float32Array(bytes.buffer)`).
/// 그런데 s16le 도 4의 배수일 수 있어 길이만으로는 구분할 수 없다.
/// 그래서 **값의 분포**를 본다:
///
/// - f32 [-1,1] 오디오를 s16le 로 해석하면 각 i16 이 -32768..32767 범위를 넓게 흩어진다
/// - 반대로 s16le 오디오를 f32 로 해석하면 대부분 **비정상 float**(NaN/Inf/1e30)이 된다
///
/// 판정: 앞부분 256샘플을 f32 로 읽어 **유한하고 |x| <= 1.5** 인 비율이 95% 이상이면 f32.
pub fn looks_like_f32_pcm(bytes: &[u8]) -> bool {
    if bytes.len() < 16 || bytes.len() % 4 != 0 {
        return false;
    }
    let n = (bytes.len() / 4).min(256);
    let mut ok = 0usize;
    for i in 0..n {
        let b = &bytes[i * 4..i * 4 + 4];
        let v = f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
        // NaN 비교는 항상 false 이므로 is_finite 로 먼저 거른다.
        if v.is_finite() && v.abs() <= 1.5 {
            ok += 1;
        }
    }
    // 전부 0 인 버퍼는 f32/s16le 어느 쪽으로 읽어도 무음이므로 f32 로 취급해도 무해하다.
    ok * 100 >= n * 95
}

use std::sync::Mutex;

use crate::chain::{resolve_stt_chain, resolve_tts_chain};
use ol_core::{BoxFut, VoiceFamily};

/// `VoiceEngineProvider` 구현체. 카탈로그와 체인 해결 규칙을 보유한다.
pub struct VoiceEngine {
    catalog: Vec<VoiceFamily>,
    #[cfg(feature = "sherpa")]
    sherpa_tts: Option<Mutex<sherpa_backend::SherpaTts>>,
    #[cfg(feature = "sherpa")]
    sherpa_stt: Option<Mutex<sherpa_backend::SherpaStt>>,
    /// 초기화 실패 사유(있으면 501 detail 에 실어 보낸다).
    init_error: Option<String>,
    /// 한국어 piper-plus 세션(ort). sherpa 로는 로드할 수 없는 5입력 모델용.
    #[cfg(feature = "ort-tts")]
    /// 전역 캐시된 세션 — ORT Environment 는 프로세스당 하나만 허용된다.
    piper_ko: Option<std::sync::Arc<Mutex<crate::ort_tts::OrtTts>>>,
}

impl VoiceEngine {
    /// 골든 카탈로그 JSON 을 파싱해 엔진을 만든다.
    pub fn from_json(json: &str) -> Result<Self, serde_json::Error> {
        let families: Vec<VoiceFamily> = serde_json::from_str(json)?;
        let mut engine = Self {
            catalog: families,
            #[cfg(feature = "sherpa")]
            sherpa_tts: None,
            #[cfg(feature = "sherpa")]
            sherpa_stt: None,
            init_error: None,
            #[cfg(feature = "ort-tts")]
            piper_ko: None,
        };
        engine.init_sherpa();
        Ok(engine)
    }

    /// 카탈로그를 직접 주입해 엔진을 만든다.
    pub fn from_catalog(catalog: Vec<VoiceFamily>) -> Self {
        let mut engine = Self {
            catalog,
            #[cfg(feature = "sherpa")]
            sherpa_tts: None,
            #[cfg(feature = "sherpa")]
            sherpa_stt: None,
            init_error: None,
            #[cfg(feature = "ort-tts")]
            piper_ko: None,
        };
        engine.init_sherpa();
        #[cfg(feature = "ort-tts")]
        engine.init_piper_ko();
        engine
    }

    /// 환경변수에서 sherpa 백엔드를 초기화한다. 모델 경로가 없으면 None.
    #[cfg(feature = "sherpa")]
    /// 환경변수에서 sherpa 백엔드를 초기화한다.
    ///
    /// ★ 실패를 **조용히 버리지 않는다.** 이전 구현은 `if let Ok(..)` 로 무시해서
    ///   "모델 경로는 맞는데 왜 501 이지"를 로그 없이 추적해야 했다.
    ///   이제 실패 사유를 `init_error` 에 보관하고, `synthesize` 의 Err 메시지에 포함한다.
    fn init_sherpa(&mut self) {
        match sherpa_backend::SherpaTts::from_env() {
            Ok(tts) => self.sherpa_tts = Some(Mutex::new(tts)),
            Err(e) => {
                // 환경변수가 아예 없으면 정상(모델 미설치) 이므로 조용히 넘어간다.
                if std::env::var_os("SHERPA_TTS_MODEL").is_some() {
                    eprintln!("[ol-voice] sherpa TTS 초기화 실패: {e}");
                    self.init_error = Some(format!("engine_load_failed: TTS 초기화 실패 — {e}"));
                }
            }
        }
        match sherpa_backend::SherpaStt::from_env() {
            Ok(stt) => self.sherpa_stt = Some(Mutex::new(stt)),
            Err(e) => {
                if std::env::var_os("SHERPA_STT_ENCODER").is_some() {
                    eprintln!("[ol-voice] sherpa STT 초기화 실패: {e}");
                    self.init_error.get_or_insert(format!(
                        "engine_load_failed: STT 초기화 실패 — {e}"
                    ));
                }
            }
        }
    }

    /// 한국어 piper-plus(ort) 초기화. `PIPER_KO_MODEL` 이 있을 때만.
    #[cfg(feature = "ort-tts")]
    fn init_piper_ko(&mut self) {
        match crate::ort_tts::OrtTts::from_env() {
            Ok(Some(t)) => self.piper_ko = Some(t),
            Ok(None) => {}
            Err(e) => {
                eprintln!("[ol-voice] piper-ko 초기화 실패: {e}");
                self.init_error.get_or_insert(e);
            }
        }
    }

    #[cfg(not(feature = "sherpa"))]
    fn init_sherpa(&mut self) {}

    /// 사용 가능한 TTS 엔진 사다리를 만든다 (primary → fallback 순).
    pub fn tts_chain(&self, primary: &str, preferred: Option<&[String]>) -> Vec<String> {
        // ★ 런타임에 실제로 로드된 백엔드가 있으면 그것을 정답으로 본다.
        //
        // 카탈로그(`golden/voice_engines.json`)의 `installed` 는 **캡처 시점의 UI 상태**다.
        // 운영자는 모델을 나중에 넣고 `OPENLIVE_TTS_MODEL` 을 지정할 수 있으므로,
        // 카탈로그 플래그로 걸러버리면 "모델은 있는데 501" 이 된다(실측으로 확인).
        // 런타임 백엔드가 하나라도 로드됐으면 카탈로그를 무시하고 통과시킨다.
        // (한국어 piper-plus 는 카탈로그에 없는 엔진 이름으로도 호출된다)
        let runtime_tts = {
            #[cfg(feature = "sherpa")]
            let sherpa = self.sherpa_tts.is_some();
            #[cfg(not(feature = "sherpa"))]
            let sherpa = false;
            #[cfg(feature = "ort-tts")]
            let ko = self.piper_ko.is_some();
            #[cfg(not(feature = "ort-tts"))]
            let ko = false;
            sherpa || ko
        };
        resolve_tts_chain(primary, preferred, |id| {
            if runtime_tts {
                return true;
            }
            self.catalog.iter().any(|f| {
                f.kind == "tts"
                    && f.variants.iter().any(|v| v.id == id && v.installed && v.runnable)
            })
        })
    }

    /// 사용 가능한 STT 엔진 사다리를 만든다 (primary → fallback 순).
    pub fn stt_chain(&self, primary: &str, preferred: Option<&[String]>) -> Vec<String> {
        let runtime_stt = {
            #[cfg(feature = "sherpa")]
            {
                self.sherpa_stt.is_some()
            }
            #[cfg(not(feature = "sherpa"))]
            {
                false
            }
        };
        resolve_stt_chain(primary, preferred, |id| {
            if runtime_stt {
                return true;
            }
            self.catalog.iter().any(|f| {
                f.kind == "asr"
                    && f.variants.iter().any(|v| v.id == id && v.installed && v.runnable)
            })
        })
    }
}

impl VoiceEngine {
    /// 합성을 **raw f32** 로. 웹/Node 계약(`octet-stream` + `x-sample-rate`)에 맞춘다.
    ///
    /// `synthesize` 는 WAV 를 돌려주지만 웹은 `Float32Array` 로 디코드하므로 WAV 를 주면
    /// 재생이 깨진다. 같은 오디오를 두 형태로 제공한다(WAV=저장/디버깅, f32=스트리밍 재생).
    pub fn synthesize_pcm(
        &self,
        engine: &str,
        text: &str,
        _voice: Option<&str>,
    ) -> BoxFut<'_, Result<(Vec<f32>, u32), String>> {
        let engine = engine.to_string();
        let text = text.to_string();
        Box::pin(async move {
            #[cfg(feature = "sherpa")]
            let sherpa_ready = self.sherpa_tts.is_some();
            #[cfg(not(feature = "sherpa"))]
            let sherpa_ready = false;
            // 한국어 piper-plus(ort)도 TTS 백엔드다. sherpa 는 이 모델을 못 쓴다.
            #[cfg(feature = "ort-tts")]
            let ko_ready = self.piper_ko.is_some();
            #[cfg(not(feature = "ort-tts"))]
            let ko_ready = false;
            let available = sherpa_ready
                || ko_ready
                || self.catalog.iter().any(|f| {
                    f.variants.iter().any(|v| v.id == engine && v.runnable && v.installed)
                });
            if !available {
                return Err(match &self.init_error {
                    Some(e) => e.clone(),
                    None => format!("no_engine: TTS 엔진 준비 안 됨: {engine}"),
                });
            }
            // ★ 한국어 piper-plus(ort)를 먼저 — sherpa 의 VitsTts 는 3입력 표준 모델만
            //   로드할 수 있어 piper-plus(5입력, sid/res)는 불가능하다. 한국어는 이 경로뿐.
            #[cfg(feature = "ort-tts")]
            if let Some(ko) = &self.piper_ko {
                let mut ko = ko
                    .lock()
                    .map_err(|e| format!("engine_load_failed: piper-ko mutex poisoned: {e}"))?;
                let out = ko.synthesize(&text, 0)?;
                return Ok((out.samples, out.sample_rate));
            }
            #[cfg(feature = "sherpa")]
            if let Some(tts) = &self.sherpa_tts {
                let mut tts = tts
                    .lock()
                    .map_err(|e| format!("engine_load_failed: TTS mutex poisoned: {e}"))?;
                return tts.synthesize_pcm(&text, 0, 1.0);
            }
            Err("engine_unimplemented: sherpa feature 미활성 — --features sherpa 로 빌드해야 합성 가능".to_string())
        })
    }

}


impl Default for VoiceEngine {
    fn default() -> Self {
        Self {
            catalog: Vec::new(),
            #[cfg(feature = "sherpa")]
            sherpa_tts: None,
            #[cfg(feature = "sherpa")]
            sherpa_stt: None,
            init_error: None,
            #[cfg(feature = "ort-tts")]
            piper_ko: None,
        }
    }
}

impl ol_core::VoiceEngineProvider for VoiceEngine {
    fn catalog(&self) -> BoxFut<'_, Vec<VoiceFamily>> {
        Box::pin(async { self.catalog.clone() })
    }

    /// 한 엔진으로 TTS 합성. sherpa feature 가 켜지고 모델이 준비되어 있으면
    /// VITS 로 실제 오디오를 생성해 WAV 바이트를 반환한다. 그렇지 않으면 스텁.
    fn synthesize(
        &self,
        engine: &str,
        text: &str,
        _voice: Option<&str>,
    ) -> BoxFut<'_, Result<Vec<u8>, String>> {
        let engine = engine.to_string();
        let text = text.to_string();
        // ★ 판정 순서: 런타임 백엔드 → 카탈로그.
        //
        // 카탈로그의 `installed` 는 캡처 시점 UI 상태라, 운영자가 모델을 나중에 넣으면
        // false 로 남는다. 런타임 백엔드가 실제로 로드됐다면 그것이 진실이다.
        // (이 순서를 뒤집으면 "모델이 있는데 501" 이 된다 — 실측으로 확인)
        #[cfg(feature = "sherpa")]
        let runtime_ready = self.sherpa_tts.is_some();
        #[cfg(not(feature = "sherpa"))]
        let runtime_ready = false;
        let available = runtime_ready
            || self.catalog.iter().any(|f| {
                f.variants.iter().any(|v| v.id == engine && v.runnable && v.installed)
            });
        Box::pin(async move {
            if !available {
                // 사유 접두어는 E2(routes_voice)가 501 reason 으로 매핑한다.
                return Err(match &self.init_error {
                    Some(e) => e.clone(),
                    None => format!("no_engine: TTS 엔진 준비 안 됨: {engine}"),
                });
            }
            #[cfg(feature = "sherpa")]
            if let Some(tts) = &self.sherpa_tts {
                let mut tts = tts
                    .lock()
                    .map_err(|e| format!("engine_load_failed: TTS mutex poisoned: {e}"))?;
                return tts.synthesize(&text, 0, 1.0);
            }
            // ★ 빈 Vec 을 Ok 로 돌려주면 호출측이 200 + 무음 오디오를 내보낸다.
            //   사용자에게는 "음성이 나오지 않는 정상 응답"으로 보이는 최악의 실패 모드다.
            //   그래서 스텁은 반드시 Err. HTTP 매핑(501)은 E2 가 한다.
            Err("engine_unimplemented: sherpa feature 미활성 — --features sherpa 로 빌드해야 합성 가능".to_string())
        })
    }

    /// 한 엔진으로 STT 전사. sherpa feature 가 켜지고 모델이 준비되어 있으면
    /// Whisper 로 실제 전사를 수행한다. 그렇지 않으면 빈 문자열.
    fn transcribe(&self, _engine: &str, audio: &[u8]) -> BoxFut<'_, Result<String, String>> {
        let audio = audio.to_vec();
        Box::pin(async move {
            #[cfg(feature = "sherpa")]
            if let Some(stt) = &self.sherpa_stt {
                // ★ 입력 형식은 **세 가지**가 올 수 있다.
                //
                //   1. WAV (RIFF) — 파일 업로드/디버깅용
                //   2. raw **f32 LE** — **Node/웹의 실제 계약**
                //      (`services/agent/src/voice/pcm.ts`: `new Float32Array(bytes.buffer)`)
                //   3. raw s16le — 외부 도구/스크립트
                //
                // 2번이 기본이다. s16le 로 잘못 읽으면 샘플 수가 절반이 되고 파형이
                // 완전히 깨져 STT 정확도가 0 이 된다(실제로 그렇게 구현돼 있었다).
                let (sample_rate, samples) = if audio.starts_with(b"RIFF") {
                    sherpa_backend::decode_wav_to_samples(&audio)?
                } else if looks_like_f32_pcm(&audio) {
                    (STT_SAMPLE_RATE, crate::resample::f32le_bytes_to_samples(&audio))
                } else {
                    (STT_SAMPLE_RATE, sherpa_backend::pcm_s16le_to_samples(&audio))
                };
                if samples.is_empty() {
                    return Err("no_engine: 오디오 샘플이 없다(빈 PCM)".to_string());
                }
                let mut stt = stt
                    .lock()
                    .map_err(|e| format!("engine_load_failed: STT mutex poisoned: {e}"))?;
                return stt.transcribe(sample_rate, &samples);
            }
            Err(match &self.init_error {
                Some(e) => e.clone(),
                None => "engine_unimplemented: sherpa feature 미활성 — --features sherpa 로 빌드해야 전사 가능".to_string(),
            })
        })
    }
}

/// 엔진 준비 상태 조회 (호출측 UI 가 버튼 활성화 등에 사용).
pub fn engine_ready(catalog: &[VoiceFamily], engine_id: &str) -> bool {
    catalog.iter().any(|f| {
        f.variants.iter().any(|v| v.id == engine_id && v.installed && v.runnable)
    })
}

/// 지원 언어 목록 조회.
pub fn engine_languages(catalog: &[VoiceFamily], engine_id: &str) -> Vec<String> {
    catalog
        .iter()
        .find_map(|f| f.variants.iter().find(|v| v.id == engine_id))
        .map(|v| v.languages.clone())
        .unwrap_or_default()
}

#[cfg(feature = "sherpa")]
mod sherpa_backend {
    use hound;
    use chobits_sherpa_rs::{
        tts::{VitsTts, VitsTtsConfig},
        whisper::{WhisperRecognizer, WhisperConfig},
    };
    use std::io::Cursor;

    /// sherpa-rs VITS TTS 백엔드.
    pub struct SherpaTts {
        tts: VitsTts,
    }

    impl SherpaTts {
        /// 환경변수에서 모델 경로를 읽어 TTS 엔진을 만든다.
        pub fn from_env() -> Result<Self, String> {
            let model = std::env::var("SHERPA_TTS_MODEL")
                .map_err(|e| format!("SHERPA_TTS_MODEL 환경변수 필요: {e}"))?;
            let tokens = std::env::var("SHERPA_TTS_TOKENS")
                .map_err(|e| format!("SHERPA_TTS_TOKENS 환경변수 필요: {e}"))?;
            let lexicon = std::env::var("SHERPA_TTS_LEXICON").unwrap_or_default();
            let dict_dir = std::env::var("SHERPA_TTS_DICT_DIR").unwrap_or_default();
            let data_dir = std::env::var("SHERPA_TTS_DATA_DIR").unwrap_or_default();

            let config = VitsTtsConfig {
                model,
                lexicon,
                dict_dir,
                tokens,
                data_dir,
                length_scale: 1.0,
                noise_scale: 0.667,
                noise_scale_w: 0.8,
                silence_scale: 0.4,
                onnx_config: Default::default(),
                tts_config: Default::default(),
            };

            let tts = VitsTts::new(config);
            Ok(Self { tts })
        }

        /// 텍스트를 WAV 오디오 바이트로 합성한다.
        pub fn synthesize(
            &mut self,
            text: &str,
            sid: i32,
            speed: f32,
        ) -> Result<Vec<u8>, String> {
            let audio = self
                .tts
                .create(text, sid, speed)
                .map_err(|e| format!("VitsTts::create 실패: {e:?}"))?;
            encode_wav(&audio.samples, audio.sample_rate)
        }

        /// 합성 결과를 **WAV 없이** 원시 f32 로 돌려준다.
        ///
        /// 왜 필요한가: 웹/Node 의 `/voice/tts` 계약은
        /// `content-type: application/octet-stream` + `x-sample-rate` 헤더 +
        /// **raw f32 본문**이다(`apps/web/src/lib/live/models.ts`).
        /// WAV 를 보내면 웹은 `Float32Array` 로 디코드하므로 재생이 깨진다.
        pub fn synthesize_pcm(
            &mut self,
            text: &str,
            sid: i32,
            speed: f32,
        ) -> Result<(Vec<f32>, u32), String> {
            let audio = self
                .tts
                .create(text, sid, speed)
                .map_err(|e| format!("VitsTts::create 실패: {e:?}"))?;
            Ok((audio.samples, audio.sample_rate))
        }
    }

    /// STT 백엔드 — Whisper(다국어) 또는 Transducer(한국어 zipformer 등).
    ///
    /// 모델에 따라 필요한 설정이 다르므로 **환경변수로 선택**한다:
    /// - `SHERPA_STT_JOINER` 가 있으면 **Transducer** (zipformer-korean 등)
    /// - 없으면 **Whisper** (encoder/decoder/tokens)
    ///
    /// 실측(2026-12): zipformer-korean 은 4문장 중 3개 완벽, 1개 1글자 오차.
    /// Whisper-tiny 는 한국어에서 거의 인식하지 못했다.
    enum SttEngine {
        Whisper(WhisperRecognizer),
        Transducer(chobits_sherpa_rs::transducer::TransducerRecognizer),
    }

    pub struct SherpaStt {
        engine: SttEngine,
    }
    impl SherpaStt {
        /// 환경변수에서 모델 경로를 읽어 엔진을 만든다(Transducer 우선).
        pub fn from_env() -> Result<Self, String> {
            // ★ Transducer 가 지정되면 그것을 쓴다(한국어 품질이 훨씬 좋다).
            if let Ok(joiner) = std::env::var("SHERPA_STT_JOINER") {
                let encoder = std::env::var("SHERPA_STT_ENCODER")
                    .map_err(|e| format!("SHERPA_STT_ENCODER 필요: {e}"))?;
                let decoder = std::env::var("SHERPA_STT_DECODER")
                    .map_err(|e| format!("SHERPA_STT_DECODER 필요: {e}"))?;
                let tokens = std::env::var("SHERPA_STT_TOKENS")
                    .map_err(|e| format!("SHERPA_STT_TOKENS 필요: {e}"))?;
                let cfg = chobits_sherpa_rs::transducer::TransducerConfig {
                    encoder,
                    decoder,
                    joiner,
                    tokens,
                    model_type: "transducer".to_string(),
                    modeling_unit: std::env::var("SHERPA_STT_MODELING_UNIT")
                        .unwrap_or_else(|_| "bpe".to_string()),
                    bpe_vocab: std::env::var("SHERPA_STT_BPE_VOCAB").unwrap_or_default(),
                    num_threads: std::env::var("SHERPA_STT_NUM_THREADS")
                        .ok().and_then(|v| v.parse().ok()).unwrap_or(2),
                    provider: std::env::var("SHERPA_STT_PROVIDER").ok(),
                    ..Default::default()
                };
                let rec = chobits_sherpa_rs::transducer::TransducerRecognizer::new(cfg)
                    .map_err(|e| format!("engine_load_failed: Transducer 생성 실패: {e:?}"))?;
                return Ok(Self { engine: SttEngine::Transducer(rec) });
            }

            let encoder = std::env::var("SHERPA_STT_ENCODER")
                .map_err(|e| format!("SHERPA_STT_ENCODER 환경변수 필요: {e}"))?;
            let decoder = std::env::var("SHERPA_STT_DECODER")
                .map_err(|e| format!("SHERPA_STT_DECODER 환경변수 필요: {e}"))?;
            let tokens = std::env::var("SHERPA_STT_TOKENS")
                .map_err(|e| format!("SHERPA_STT_TOKENS 환경변수 필요: {e}"))?;

            let config = WhisperConfig {
                decoder,
                encoder,
                tokens,
                language: std::env::var("SHERPA_STT_LANGUAGE")
                    .unwrap_or_else(|_| "auto".to_string()),
                bpe_vocab: std::env::var("SHERPA_STT_BPE_VOCAB").ok(),
                tail_paddings: std::env::var("SHERPA_STT_TAIL_PADDINGS")
                    .ok()
                    .and_then(|v| v.parse().ok()),
                provider: std::env::var("SHERPA_STT_PROVIDER").ok(),
                num_threads: std::env::var("SHERPA_STT_NUM_THREADS")
                    .ok()
                    .and_then(|v| v.parse().ok()),
                debug: false,
            };

            let recognizer = WhisperRecognizer::new(config)
                .map_err(|e| format!("WhisperRecognizer::new 실패: {e:?}"))?;
            Ok(Self { engine: SttEngine::Whisper(recognizer) })
        }

        /// 오디오 샘플을 텍스트로 전사한다.
        pub fn transcribe(&mut self, sample_rate: u32, samples: &[f32]) -> Result<String, String> {
            match &mut self.engine {
                SttEngine::Whisper(r) => Ok(r.transcribe(sample_rate, samples).text),
                SttEngine::Transducer(r) => Ok(r.transcribe(sample_rate, samples)),
            }
        }
    }

    /// f32 샘플을 16-bit PCM WAV 바이트로 인코딩한다.
    pub fn encode_wav(samples: &[f32], sample_rate: u32) -> Result<Vec<u8>, String> {
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut buf = Vec::new();
        let mut writer =
            hound::WavWriter::new(Cursor::new(&mut buf), spec).map_err(|e| format!("WavWriter 실패: {e}"))?;
        for &s in samples {
            let s = s.clamp(-1.0, 1.0);
            writer
                .write_sample((s * i16::MAX as f32) as i16)
                .map_err(|e| format!("write_sample 실패: {e}"))?;
        }
        writer.finalize().map_err(|e| format!("WAV finalize 실패: {e}"))?;
        Ok(buf)
    }

    /// raw PCM(s16le, mono) → f32 샘플. 홀수 바이트는 버린다.
    ///
    /// `/voice/stt` 의 body 는 WAV 가 아니라 **헤더 없는 PCM** 이다(실측 계약).
    /// 이 함수가 없으면 hound 가 "RIFF 헤더 없음" 으로 실패해 STT 가 항상 501 이 된다.
    pub fn pcm_s16le_to_samples(pcm: &[u8]) -> Vec<f32> {
        // 구현은 resample 모듈로 단일화했다(중복 제거, WP4.5.0).
        crate::resample::pcm_i16_to_f32(pcm)
    }

    /// WAV 바이트를 (sample_rate, f32 samples) 로 디코딩한다.
    pub fn decode_wav_to_samples(wav_bytes: &[u8]) -> Result<(u32, Vec<f32>), String> {
        use std::io::Cursor;
        let reader = hound::WavReader::new(Cursor::new(wav_bytes))
            .map_err(|e| format!("WAV reader 실패: {e}"))?;
        let spec = reader.spec();
        let sample_rate = spec.sample_rate;
        let samples: Vec<f32> = match spec.sample_format {
            hound::SampleFormat::Int => match spec.bits_per_sample {
                16 => reader
                    .into_samples::<i16>()
                    .map(|s| s.map(|v| v as f32 / i16::MAX as f32).unwrap_or(0.0))
                    .collect(),
                32 => reader
                    .into_samples::<i32>()
                    .map(|s| s.map(|v| v as f32 / i32::MAX as f32).unwrap_or(0.0))
                    .collect(),
                _ => {
                    return Err(format!(
                        "지원하지 않는 비트 깊이: {}",
                        spec.bits_per_sample
                    ))
                }
            },
            hound::SampleFormat::Float => reader
                .into_samples::<f32>()
                .map(|s| s.unwrap_or(0.0))
                .collect(),
        };
        Ok((sample_rate, samples))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ol_core::VoiceEngineProvider;

    const CATALOG_JSON: &str = r#"[
        {"family":"nemotron","kind":"asr","name":"Nemotron","variants":[
            {"id":"nemotron-en-160ms-int8","name":"Nemotron 160ms","runnable":true,"installed":true,"languages":["en"],"size_bytes":100,"quality":"fast","legacy_id":"nemotron"}
        ]},
        {"family":"edge","kind":"tts","name":"Edge TTS","variants":[
            {"id":"edge-tts-ko","name":"Edge Korean","runnable":true,"installed":false,"languages":["ko"],"size_bytes":0,"quality":"network"}
        ]}
    ]"#;

    #[test]
    fn from_json_parses_catalog() {
        let eng = VoiceEngine::from_json(CATALOG_JSON).unwrap();
        assert_eq!(eng.catalog.len(), 2);
        assert_eq!(eng.catalog[0].family, "nemotron");
        assert_eq!(eng.catalog[0].kind, "asr");
        assert_eq!(eng.catalog[1].family, "edge");
        assert_eq!(eng.catalog[1].kind, "tts");
    }

    #[test]
    fn tts_chain_respects_primary_and_availability() {
        let eng = VoiceEngine::from_json(CATALOG_JSON).unwrap();
        // edge-tts-ko 는 installed=false 이므로 체인에서 제외됨
        let chain = eng.tts_chain("edge-tts-ko", None);
        assert!(!chain.contains(&"edge-tts-ko".to_string()), "설치 안 된 엔진은 제외");
    }

    #[test]
    fn stt_chain_keeps_asr_only() {
        let eng = VoiceEngine::from_json(CATALOG_JSON).unwrap();
        let chain = eng.stt_chain("nemotron-en-160ms-int8", None);
        assert_eq!(chain[0], "nemotron-en-160ms-int8");
    }

    #[test]
    fn engine_ready_checks_installed_and_runnable() {
        let eng = VoiceEngine::from_json(CATALOG_JSON).unwrap();
        assert!(engine_ready(&eng.catalog, "nemotron-en-160ms-int8"));
        assert!(!engine_ready(&eng.catalog, "edge-tts-ko")); // installed=false
        assert!(!engine_ready(&eng.catalog, "nonexistent"));
    }

    #[test]
    fn engine_languages_returns_variant_languages() {
        let eng = VoiceEngine::from_json(CATALOG_JSON).unwrap();
        assert_eq!(
            engine_languages(&eng.catalog, "nemotron-en-160ms-int8"),
            vec!["en".to_string()]
        );
        assert!(engine_languages(&eng.catalog, "nonexistent").is_empty());
    }

    #[tokio::test]
    async fn catalog_returns_cloned() {
        let eng = VoiceEngine::from_json(CATALOG_JSON).unwrap();
        let cats = eng.catalog().await;
        assert_eq!(cats.len(), 2);
    }

    #[tokio::test]
    async fn synthesize_unavailable_engine_errors() {
        let eng = VoiceEngine::from_json(CATALOG_JSON).unwrap();
        let r = eng.synthesize("edge-tts-ko", "hello", None).await;
        assert!(r.is_err(), "설치 안 된 TTS 엔진은 에러");
    }

    /// ★ 회귀 방지: `sherpa` feature 없이 **빈 문자열 Ok** 을 반환하면 안 된다.
    ///
    /// 이전에는 `Ok(String::new())` 였고, 그 결과 `/voice/stt` 가 200 + 빈 자막을 냈다.
    /// 사용자에게는 "인식했는데 아무 말도 안 했다"로 보이는 최악의 실패 모드다.
    /// 이제는 반드시 `Err(engine_unimplemented:...)`.
    #[cfg(not(feature = "sherpa"))]
    #[tokio::test]
    async fn transcribe_without_feature_errors_not_empty_ok() {
        let eng = VoiceEngine::from_json(CATALOG_JSON).unwrap();
        let r = eng.transcribe("nemotron-en-160ms-int8", &[0, 1, 2, 3]).await;
        let err = r.expect_err("feature 없이는 Err 여야 한다(빈 Ok 금지)");
        assert!(err.starts_with("engine_unimplemented:"), "사유 접두어: {err}");
    }

    /// 같은 이유로 TTS 스텁도 Ok(빈 Vec) → Err 이어야 한다.
    #[cfg(not(feature = "sherpa"))]
    #[tokio::test]
    async fn synthesize_without_feature_errors_not_empty_ok() {
        let eng = VoiceEngine::from_json(CATALOG_JSON).unwrap();
        let r = eng.synthesize("supertonic-3", "안녕", None).await;
        // 엔진이 설치돼 있지 않으면 no_engine, 설치돼 있으면 engine_unimplemented.
        match r {
            Ok(bytes) => panic!("빈 결과를 Ok 로 반환하면 안 된다 (len={})", bytes.len()),
            Err(e) => assert!(
                e.starts_with("no_engine:") || e.starts_with("engine_unimplemented:"),
                "사유 접두어 필요: {e}"
            ),
        }
    }

    /// ★ 회귀 방지: Node/웹은 **f32** 를 보낸다. s16le 로 읽으면 파형이 깨진다.
    #[test]
    fn detects_f32_pcm_from_node() {
        // Node `pcmFromBytes`: Float32Array.buffer 를 그대로 보낸다.
        let mut bytes = Vec::new();
        for i in 0..512 {
            let v = ((i as f32) * 0.01).sin() * 0.5; // [-0.5, 0.5]
            bytes.extend_from_slice(&v.to_le_bytes());
        }
        assert!(looks_like_f32_pcm(&bytes), "f32 오디오를 f32 로 인식해야 한다");
    }

    #[test]
    fn detects_s16le_pcm_not_mistaken_for_f32() {
        // s16le 오디오(진폭 큰 사인파)를 f32 로 읽으면 대부분 비정상 float 이 된다.
        let mut bytes = Vec::new();
        for i in 0..1024 {
            let v = (((i as f64) * 0.05).sin() * 20000.0) as i16;
            bytes.extend_from_slice(&v.to_le_bytes());
        }
        assert!(!looks_like_f32_pcm(&bytes), "s16le 를 f32 로 오판하면 안 된다");
    }

    #[test]
    fn silence_is_treated_as_f32() {
        // 전부 0 은 어느 쪽으로 읽어도 무음이므로 f32 로 취급해도 무해.
        assert!(looks_like_f32_pcm(&vec![0u8; 2048]));
    }

    #[test]
    fn odd_length_is_not_f32() {
        assert!(!looks_like_f32_pcm(&[0u8; 4095]));
        assert!(!looks_like_f32_pcm(&[0u8; 8]));
    }

    #[test]
    fn wav_header_is_not_mistaken_for_f32_pcm() {
        // 실제 16비트 PCM WAV 바이트로 만든다(헤더만 0 으로 채우면 '전부 0' 이라
        // f32/s16 구분이 무의미해져 테스트가 무의미해진다 — 실제로 그렇게 틀렸었다).
        //
        // RIFF .... WAVE fmt 16 PCM(1) mono 16kHz | data <n>
        let sample_rate: u32 = 16_000;
        let data: Vec<i16> = (0..2048).map(|i| (((i as f64) * 0.05).sin() * 20000.0) as i16).collect();
        let data_bytes: Vec<u8> = data.iter().flat_map(|v| v.to_le_bytes()).collect();
        let mut wav = Vec::new();
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&((36 + data_bytes.len()) as u32).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());      // fmt chunk size
        wav.extend_from_slice(&1u16.to_le_bytes());       // PCM
        wav.extend_from_slice(&1u16.to_le_bytes());       // mono
        wav.extend_from_slice(&sample_rate.to_le_bytes());
        wav.extend_from_slice(&(sample_rate * 2).to_le_bytes()); // byte rate
        wav.extend_from_slice(&2u16.to_le_bytes());       // block align
        wav.extend_from_slice(&16u16.to_le_bytes());      // bits
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&(data_bytes.len() as u32).to_le_bytes());
        wav.extend_from_slice(&data_bytes);

        // WAV 는 RIFF 로 먼저 분기되므로 이 휴리스틱은 s16le 로 판정해야 한다.
        assert!(!looks_like_f32_pcm(&wav), "실제 WAV 본문을 f32 로 오판하면 안 된다");
    }

    /// raw PCM 디코딩 — `/voice/stt` 가 WAV 없이 동작하려면 필수.
    #[test]
    fn pcm_s16le_decoding() {
        #[cfg(feature = "sherpa")]
        {
            // +1.0, 0.0, -1.0 에 해당하는 s16le
            let pcm = [0xff, 0x7f, 0x00, 0x00, 0x01, 0x80];
            let s = sherpa_backend::pcm_s16le_to_samples(&pcm);
            assert_eq!(s.len(), 3);
            assert!((s[0] - 1.0).abs() < 1e-4);
            assert!(s[1].abs() < 1e-6);
            assert!((s[2] + 1.0).abs() < 1e-4);
            // 홀수 바이트는 버린다
            assert_eq!(sherpa_backend::pcm_s16le_to_samples(&[1, 2, 3]).len(), 1);
        }
    }

    #[cfg(feature = "sherpa")]
    mod sherpa_tests {
        use super::*;

        /// WAV 헤더 + 16-bit PCM 샘플을 생성해 테스트용 오디오를 만든다.
        fn make_test_wav(samples: &[f32], sample_rate: u32) -> Vec<u8> {
            use std::io::Cursor;
            let mut buf = Vec::new();
            let spec = hound::WavSpec {
                channels: 1,
                sample_rate,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            };
            let mut writer = hound::WavWriter::new(Cursor::new(&mut buf), spec).unwrap();
            for &s in samples {
                let s = s.clamp(-1.0, 1.0);
                writer.write_sample((s * i16::MAX as f32) as i16).unwrap();
            }
            writer.finalize().unwrap();
            buf
        }

        #[test]
        fn decode_wav_roundtrip() {
            let samples: Vec<f32> = vec![0.1, -0.2, 0.3, -0.4, 0.5];
            let wav = make_test_wav(&samples, 16000);
            let (rate, decoded) = sherpa_backend::decode_wav_to_samples(&wav).unwrap();
            assert_eq!(rate, 16000);
            assert_eq!(decoded.len(), samples.len());
            for (a, b) in samples.iter().zip(decoded.iter()) {
                assert!((a - b).abs() < 0.001, "{a} vs {b}");
            }
        }

        #[test]
        fn encode_wav_roundtrip() {
            let samples: Vec<f32> = vec![0.1, -0.2, 0.3];
            let wav = sherpa_backend::encode_wav(&samples, 16000).unwrap();
            let (rate, decoded) = sherpa_backend::decode_wav_to_samples(&wav).unwrap();
            assert_eq!(rate, 16000);
            assert_eq!(decoded.len(), samples.len());
        }
    }
}
