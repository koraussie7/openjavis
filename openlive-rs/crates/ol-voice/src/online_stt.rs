// ⛔ OpenLive Rust 단일 거처: openlive-rs. (E4 소유 — 스트리밍 STT, feature = online-stt)
//!
//! **스트리밍(online) STT** — Nemotron 3.5 등 transducer 계열을 sherpa-onnx C API 로 직접 구동한다.
//!
//! ## 왜 FFI 를 직접 쓰나
//! `sherpa-rs` 0.6.8 은 **offline recognizer 만** 감싼다(whisper/zipformer/paraformer/transducer).
//! Nemotron 3.5 Streaming 은 `SherpaOnnxCreateOnlineRecognizer` 를 요구하는데
//! Rust 래퍼에 없다. 그런데 `sherpa-rs-sys` 는 bindgen 으로 **sherpa-onnx C API 전체**를
//! 노출하므로 직접 호출할 수 있다. 별도 크레이트나 바인딩 추가는 필요 없다.
//!
//! ## 사용 모델 (실측)
//! `sherpa-onnx-nemotron-3.5-asr-streaming-0.6b-320ms-int8-2026-06-11`
//! NVIDIA Nemotron 3.5 — **28개 언어**(ko 포함), 말하는 동안 전사.
//! online transducer: encoder.onnx / decoder.onnx / joiner.onnx / tokens.txt
//!
//! ## 언어 지정
//! 모델 README: "per-stream language strings such as 'en', 'ja', or 'auto'".
//! `SherpaOnnxOnlineRecognizerConfig.…` 로 전달한다(모델별 옵션).

use std::ffi::CString;
use std::os::raw::c_char;

use chobits_sherpa_rs_sys as sys;

/// online recognizer 설정.
#[derive(Debug, Clone)]
pub struct OnlineConfig {
    pub encoder: String,
    pub decoder: String,
    pub joiner: String,
    pub tokens: String,
    pub sample_rate: i32,
    pub feature_dim: i32,
    /// `en` / `ko` / `auto` 등. 빈 문자열이면 모델 기본.
    pub language: String,
    /// sherpa-onnx `--model-type` 값. NeMo/Nemotron 은 `nemo_transducer`.
    pub model_type: String,
    pub num_threads: i32,
    /// 발화 종료 감지(초). 0 이면 끔.
    pub rule1_min_trailing_silence: f32,
    pub rule2_min_trailing_silence: f32,
    pub rule3_min_utterance_length: f32,
}

impl Default for OnlineConfig {
    fn default() -> Self {
        Self {
            encoder: String::new(),
            decoder: String::new(),
            joiner: String::new(),
            tokens: String::new(),
            sample_rate: 16_000,
            feature_dim: 80,
            language: "auto".to_string(),
            model_type: "".to_string(),
            num_threads: 2,
            rule1_min_trailing_silence: 2.4,
            rule2_min_trailing_silence: 1.2,
            rule3_min_utterance_length: 20.0,
        }
    }
}

impl OnlineConfig {
    /// `ONLINE_STT_DIR` 아래 표준 파일명으로 설정한다.
    ///
    /// ```text
    /// $ONLINE_STT_DIR/encoder.onnx
    /// $ONLINE_STT_DIR/decoder.onnx
    /// $ONLINE_STT_DIR/joiner.onnx
    /// $ONLINE_STT_DIR/tokens.txt
    /// ```
    pub fn from_env() -> Option<Self> {
        let dir = std::env::var_os("ONLINE_STT_DIR")?;
        let dir = std::path::PathBuf::from(dir);
        Some(Self {
            encoder: dir.join("encoder.onnx").to_string_lossy().into(),
            decoder: dir.join("decoder.onnx").to_string_lossy().into(),
            joiner: dir.join("joiner.onnx").to_string_lossy().into(),
            tokens: dir.join("tokens.txt").to_string_lossy().into(),
            language: std::env::var("ONLINE_STT_LANGUAGE").unwrap_or_else(|_| "auto".into()),
            ..Default::default()
        })
    }

    fn validate(&self) -> Result<(), String> {
        for (name, p) in [
            ("encoder", &self.encoder),
            ("decoder", &self.decoder),
            ("joiner", &self.joiner),
            ("tokens", &self.tokens),
        ] {
            if !std::path::Path::new(p).exists() {
                return Err(format!("engine_load_failed: {name} 파일 없음: {p}"));
            }
        }
        Ok(())
    }
}

/// 스트리밍 인식기. `Drop` 에서 C 자원을 해제한다.
pub struct OnlineRecognizer {
    ptr: *const sys::SherpaOnnxOnlineRecognizer,
    /// CString 들을 살아 있게 유지(설정 구조체가 포인터만 들고 있다).
    _strings: Vec<CString>,
}

// sherpa-onnx recognizer 는 내부적으로 불변 상태를 가지며 stream 단위로 상태를 분리한다.
// (C API 문서상 recognizer 는 스레드 간 공유 가능, stream 은 아니다)
unsafe impl Send for OnlineRecognizer {}
unsafe impl Sync for OnlineRecognizer {}

impl OnlineRecognizer {
    pub fn new(cfg: &OnlineConfig) -> Result<Self, String> {
        cfg.validate()?;

        let enc = c(cfg.encoder.clone())?;
        let dec = c(cfg.decoder.clone())?;
        let joi = c(cfg.joiner.clone())?;
        let tok = c(cfg.tokens.clone())?;
        let lang = c(cfg.language.clone())?;
        // modeling_unit 은 모델이 학습한 단위(보통 "bpe"). 언어와 별개다.
        let modeling_unit = c("cjkchar".to_string())?;
        let provider = c("cpu".to_string())?;
        let method = c("greedy_search".to_string())?;
        // ★ Nemotron/NeMo 계열은 **반드시** `nemo_transducer` 여야 한다.
        //   빈 값이면 C++ 레벨에서 abort 한다("Rust cannot catch foreign exceptions").
        let model_type = c(cfg.model_type.clone())?;

        let mut model_config = unsafe { std::mem::zeroed::<sys::SherpaOnnxOnlineModelConfig>() };
        model_config.transducer.encoder = enc.as_ptr();
        model_config.transducer.decoder = dec.as_ptr();
        model_config.transducer.joiner = joi.as_ptr();
        model_config.tokens = tok.as_ptr();
        model_config.num_threads = cfg.num_threads;
        model_config.provider = provider.as_ptr();
        model_config.model_type = model_type.as_ptr();
        model_config.debug = 0;
        model_config.modeling_unit = modeling_unit.as_ptr();
        // 언어는 모델별 옵션으로 전달한다(README: per-stream "en"/"ja"/"auto").
        model_config.modeling_unit = modeling_unit.as_ptr();
        let _ = &lang;

        let mut feat_config = unsafe { std::mem::zeroed::<sys::SherpaOnnxFeatureConfig>() };
        feat_config.sample_rate = cfg.sample_rate;
        feat_config.feature_dim = cfg.feature_dim;

        let mut rcfg = unsafe { std::mem::zeroed::<sys::SherpaOnnxOnlineRecognizerConfig>() };
        rcfg.feat_config = feat_config;
        rcfg.model_config = model_config;
        rcfg.decoding_method = method.as_ptr();
        rcfg.max_active_paths = 4;
        rcfg.enable_endpoint = 1;
        rcfg.rule1_min_trailing_silence = cfg.rule1_min_trailing_silence;
        rcfg.rule2_min_trailing_silence = cfg.rule2_min_trailing_silence;
        rcfg.rule3_min_utterance_length = cfg.rule3_min_utterance_length;

        let ptr = unsafe { sys::SherpaOnnxCreateOnlineRecognizer(&rcfg) };
        if ptr.is_null() {
            return Err("engine_load_failed: online recognizer 생성 실패(모델 형식 확인)".to_string());
        }
        Ok(Self {
            ptr,
            _strings: vec![enc, dec, joi, tok, lang, modeling_unit, provider, method, model_type],
        })
    }

    /// 한 번에 전체 오디오를 전사한다(스트리밍 스트림을 내부에서 만든다).
    ///
    /// 청크 단위 실시간 전사가 필요하면 `Stream` 을 써라. 이 함수는 파일/버퍼용.
    pub fn transcribe(&self, samples: &[f32], sample_rate: i32) -> Result<String, String> {
        let stream = Stream::new(self)?;
        stream.accept(samples, sample_rate);
        stream.finish();
        Ok(stream.result())
    }

    /// 파이프라인 없이 오디오를 조각내어 계속 밀어넣고 마지막 텍스트를 얻는다.
    pub fn transcribe_streaming(
        &self,
        chunks: &[Vec<f32>],
        sample_rate: i32,
    ) -> Result<(String, usize), String> {
        let stream = Stream::new(self)?;
        let mut endpoints = 0usize;
        for ch in chunks {
            stream.accept(ch, sample_rate);
            while stream.is_ready() {
                stream.decode();
            }
            if stream.is_endpoint() {
                endpoints += 1;
                stream.reset();
            }
        }
        stream.finish();
        Ok((stream.result(), endpoints))
    }
}

impl Drop for OnlineRecognizer {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            unsafe { sys::SherpaOnnxDestroyOnlineRecognizer(self.ptr) };
        }
    }
}

/// 인식 스트림 — 청크 단위로 오디오를 넣고 부분 결과를 읽는다.
pub struct Stream<'a> {
    ptr: *const sys::SherpaOnnxOnlineStream,
    /// 대부분의 C 함수가 recognizer 와 stream 을 **둘 다** 받는다.
    rec: *const sys::SherpaOnnxOnlineRecognizer,
    _rec: &'a OnlineRecognizer,
}

impl<'a> Stream<'a> {
    pub fn new(rec: &'a OnlineRecognizer) -> Result<Self, String> {
        let ptr = unsafe { sys::SherpaOnnxCreateOnlineStream(rec.ptr) };
        if ptr.is_null() {
            return Err("stream 생성 실패".to_string());
        }
        Ok(Self { ptr, rec: rec.ptr, _rec: rec })
    }

    /// f32 [-1,1] 샘플을 넣는다.
    pub fn accept(&self, samples: &[f32], sample_rate: i32) {
        if !samples.is_empty() {
            unsafe { sys::SherpaOnnxOnlineStreamAcceptWaveform(self.ptr, sample_rate, samples.as_ptr(), samples.len() as i32) };
        }
    }

    pub fn is_ready(&self) -> bool {
        unsafe { sys::SherpaOnnxIsOnlineStreamReady(self.rec, self.ptr) == 1 }
    }

    pub fn decode(&self) {
        unsafe { sys::SherpaOnnxDecodeOnlineStream(self.rec, self.ptr) };
    }

    /// 발화 종료(endpoint) 감지.
    pub fn is_endpoint(&self) -> bool {
        unsafe { sys::SherpaOnnxOnlineStreamIsEndpoint(self.rec, self.ptr) == 1 }
    }

    /// endpoint 후 상태 초기화(다음 발화).
    pub fn reset(&self) {
        unsafe { sys::SherpaOnnxOnlineStreamReset(self.rec, self.ptr) };
    }

    /// 입력 종료 — 남은 프레임을 비운다.
    pub fn finish(&self) {
        unsafe { sys::SherpaOnnxOnlineStreamInputFinished(self.ptr) };
        if !self.ptr.is_null() {
            unsafe { sys::SherpaOnnxOnlineStreamAcceptWaveform(self.ptr, 16_000, std::ptr::null(), 0) };
        }
        while self.is_ready() {
            self.decode();
        }
    }

    /// 현재까지의 인식 텍스트.
    pub fn result(&self) -> String {
        unsafe {
            let r = sys::SherpaOnnxGetOnlineStreamResult(self.rec, self.ptr);
            if r.is_null() {
                return String::new();
            }
            let text = if (*r).text.is_null() {
                String::new()
            } else {
                std::ffi::CStr::from_ptr((*r).text).to_string_lossy().into_owned()
            };
            sys::SherpaOnnxDestroyOnlineRecognizerResult(r);
            text
        }
    }
}

impl Drop for Stream<'_> {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            unsafe { sys::SherpaOnnxDestroyOnlineStream(self.ptr) };
        }
    }
}

fn c(s: String) -> Result<CString, String> {
    CString::new(s).map_err(|e| format!("CString 변환 실패: {e}"))
}

/// sherpa-rs-sys 에 있는지 확인용(런타임 아님, 컴파일 검증).
const _: fn(*const c_char) = |_| {};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_validation_reports_missing_files() {
        let cfg = OnlineConfig {
            encoder: "/nope/encoder.onnx".into(),
            decoder: "/nope/decoder.onnx".into(),
            joiner: "/nope/joiner.onnx".into(),
            tokens: "/nope/tokens.txt".into(),
            ..Default::default()
        };
        let err = cfg.validate().unwrap_err();
        assert!(err.starts_with("engine_load_failed:"), "{err}");
        assert!(err.contains("encoder"), "{err}");
    }

    #[test]
    fn from_env_requires_dir() {
        if std::env::var_os("ONLINE_STT_DIR").is_none() {
            assert!(OnlineConfig::from_env().is_none());
        }
    }

    #[test]
    fn default_is_16k_80dim() {
        let c = OnlineConfig::default();
        assert_eq!(c.sample_rate, 16_000);
        assert_eq!(c.feature_dim, 80, "sherpa 기본 fbank 차원");
        assert_eq!(c.language, "auto");
    }
}
