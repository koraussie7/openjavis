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
//! - TTS: sherpa_rs::tts::VitsTts — VITS 모델로 텍스트 → 오디오 샘플 → WAV 바이트
//! - STT: sherpa_rs::whisper::WhisperRecognizer — Whisper로 오디오 샘플 → 텍스트
//! 모델 경로는 환경변수에서 주입. env 변수가 없으면 기존 스텁(빈 결과)으로 폴백.

#[cfg(feature = "sherpa")]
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
        };
        engine.init_sherpa();
        engine
    }

    /// 환경변수에서 sherpa 백엔드를 초기화한다. 모델 경로가 없으면 None.
    #[cfg(feature = "sherpa")]
    fn init_sherpa(&mut self) {
        if let Ok(tts) = sherpa_backend::SherpaTts::from_env() {
            self.sherpa_tts = Some(Mutex::new(tts));
        }
        if let Ok(stt) = sherpa_backend::SherpaStt::from_env() {
            self.sherpa_stt = Some(Mutex::new(stt));
        }
    }

    #[cfg(not(feature = "sherpa"))]
    fn init_sherpa(&mut self) {}

    /// 사용 가능한 TTS 엔진 사다리를 만든다 (primary → fallback 순).
    pub fn tts_chain(&self, primary: &str, preferred: Option<&[String]>) -> Vec<String> {
        resolve_tts_chain(primary, preferred, |id| {
            self.catalog.iter().any(|f| {
                f.kind == "tts"
                    && f.variants.iter().any(|v| v.id == id && v.installed && v.runnable)
            })
        })
    }

    /// 사용 가능한 STT 엔진 사다리를 만든다 (primary → fallback 순).
    pub fn stt_chain(&self, primary: &str, preferred: Option<&[String]>) -> Vec<String> {
        resolve_stt_chain(primary, preferred, |id| {
            self.catalog.iter().any(|f| {
                f.kind == "asr"
                    && f.variants.iter().any(|v| v.id == id && v.installed && v.runnable)
            })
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
        let available = self.catalog.iter().any(|f| {
            f.variants.iter().any(|v| v.id == engine && v.runnable && v.installed)
        });
        Box::pin(async move {
            if !available {
                return Err(format!("TTS 엔진 준비 안 됨: {engine}"));
            }
            // sherpa 백엔드가 있으면 실제 합성
            #[cfg(feature = "sherpa")]
            if let Some(tts) = &self.sherpa_tts {
                let mut tts = tts.lock().map_err(|e| format!("TTS mutex poisoned: {e}"))?;
                return tts.synthesize(&text, 0, 1.0);
            }
            // 스텁: 빈 오디오 (호출측이 오디오 드라이버와 연결)
            Ok(Vec::new())
        })
    }

    /// 한 엔진으로 STT 전사. sherpa feature 가 켜지고 모델이 준비되어 있으면
    /// Whisper 로 실제 전사를 수행한다. 그렇지 않으면 빈 문자열.
    fn transcribe(&self, _engine: &str, audio: &[u8]) -> BoxFut<'_, Result<String, String>> {
        let audio = audio.to_vec();
        Box::pin(async move {
            #[cfg(feature = "sherpa")]
            if let Some(stt) = &self.sherpa_stt {
                match sherpa_backend::decode_wav_to_samples(&audio) {
                    Ok((sample_rate, samples)) => {
                        let mut stt = stt.lock().map_err(|e| format!("STT mutex poisoned: {e}"))?;
                        return stt.transcribe(sample_rate, &samples);
                    }
                    Err(e) => return Err(e),
                }
            }
            // 스텁: 빈 전사
            Ok(String::new())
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
    use sherpa_rs::{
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
    }

    /// sherpa-rs Whisper STT 백엔드.
    pub struct SherpaStt {
        recognizer: WhisperRecognizer,
    }

    impl SherpaStt {
        /// 환경변수에서 모델 경로를 읽어 Whisper 엔진을 만든다.
        pub fn from_env() -> Result<Self, String> {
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
            Ok(Self { recognizer })
        }

        /// 오디오 샘플을 텍스트로 전사한다.
        pub fn transcribe(&mut self, sample_rate: u32, samples: &[f32]) -> Result<String, String> {
            let result = self.recognizer.transcribe(sample_rate, samples);
            Ok(result.text)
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

    #[tokio::test]
    async fn transcribe_returns_string() {
        let eng = VoiceEngine::from_json(CATALOG_JSON).unwrap();
        let r = eng.transcribe("nemotron-en-160ms-int8", &[0, 1, 2]).await;
        assert!(r.is_ok());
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
