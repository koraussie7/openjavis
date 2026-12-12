// ⛔ OpenLive Rust 단일 거처: openlive-rs. (E4 소유)
//!
//! **원격 TTS 백엔드** — GPU(Windows RTX 3060)에서 돌리는 CosyVoice3 등을 호출한다.
//!
//! ## 왜 원격인가
//! 한국어 음성 복제 모델(CosyVoice3, Chatterbox, MOSS-TTSD)은 전부 **CUDA 전제**다.
//! 이 Mac 은 Intel x86_64 이고 PyTorch 2.3+ 가 macOS Intel wheel 을 제공하지 않는다.
//! 로컬에서 한국어 복제 TTS 를 돌릴 방법이 없어, GPU 머신을 사이드카로 둔다.
//!
//! ## 설계 경계 — 여기에 HTTP 클라이언트를 넣지 않는다
//! 이 크레이트는 **순수 계산 + 계약**만 담는다는 원칙(`ol-voice` README)을 유지한다.
//! 실제 HTTP 호출은 호출측(ol-server, reqwest 사용)이 [`RemoteTransport`] 를 구현해 주입한다.
//! 그래야 이 모듈을 의존성 없이 테스트할 수 있다.
//!
//! ## 계약 (Mac ↔ Windows)
//! ```text
//! GET  /health                       -> {ok, sample_rate, cuda}
//! POST /v1/audio/speech               (multipart/form-data)
//!        text=<합성할 문장>
//!        prompt_audio=<사용자 목소리 wav, 선택>
//!        prompt_text=<그 wav 의 실제 발화, 선택>
//!        language=<ko 등, 선택>
//!   -> 200, audio/wav (또는 x-encoding: float32 면 raw f32)
//! ```
//! 인증은 `Authorization: Bearer <token>` (또는 원본 서버 스크립트의 `auth` 헤더).
//!
//! ## 폴백 원칙
//! 원격이 죽어도 **대화가 멈추면 안 된다**. 호출측은 반드시 로컬 엔진으로 재시도하고,
//! 조용히 다른 목소리로 대체하지 않는다(사용자 혼란) — 대신 `reason` 으로 알린다.

use std::time::Duration;

/// 원격 서버 설정.
#[derive(Debug, Clone)]
pub struct RemoteConfig {
    /// 예: `http://192.168.0.10:8004`
    pub base_url: String,
    /// Bearer 토큰. 비어 있으면 인증 헤더를 보내지 않는다(로컬 개발).
    pub token: Option<String>,
    /// 연결·응답 타임아웃. GPU 서버가 바쁘면 늘린다.
    pub timeout: Duration,
    /// 이 시간 안에 응답이 없으면 폴백을 고려하도록 호출측에 알린다.
    pub soft_timeout: Duration,
}

impl Default for RemoteConfig {
    fn default() -> Self {
        Self {
            base_url: String::new(),
            token: None,
            timeout: Duration::from_secs(30),
            soft_timeout: Duration::from_millis(1500),
        }
    }
}

impl RemoteConfig {
    /// `REMOTE_TTS_URL` (+ `REMOTE_TTS_TOKEN`) 로 설정. URL 이 없으면 `None`.
    pub fn from_env() -> Option<Self> {
        let url = std::env::var("REMOTE_TTS_URL").ok().filter(|s| !s.is_empty())?;
        Some(Self {
            base_url: url.trim_end_matches('/').to_string(),
            token: std::env::var("REMOTE_TTS_TOKEN").ok().filter(|s| !s.is_empty()),
            timeout: std::env::var("REMOTE_TTS_TIMEOUT_MS")
                .ok()
                .and_then(|v| v.parse().ok())
                .map(Duration::from_millis)
                .unwrap_or(Duration::from_secs(30)),
            ..Default::default()
        })
    }

    /// 헬스 체크 URL.
    pub fn health_url(&self) -> String {
        format!("{}/health", self.base_url)
    }

    /// 합성 URL.
    pub fn speech_url(&self) -> String {
        format!("{}/v1/audio/speech", self.base_url)
    }
}

/// 합성 요청 — 호출측이 HTTP 로 옮겨 보낸다.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SpeechRequest {
    pub text: String,
    /// 사용자 목소리 샘플(WAV 바이트). 없으면 서버 기본 화자.
    pub prompt_audio: Option<Vec<u8>>,
    /// `prompt_audio` 의 실제 발화 텍스트 — zero-shot 복제에 필요.
    pub prompt_text: Option<String>,
    /// `ko`, `en` … 서버가 언어를 명시받는 경우.
    pub language: Option<String>,
}

impl SpeechRequest {
    pub fn new(text: impl Into<String>) -> Self {
        Self { text: text.into(), ..Default::default() }
    }

    pub fn with_prompt(mut self, wav: Vec<u8>, prompt_text: impl Into<String>) -> Self {
        self.prompt_audio = Some(wav);
        self.prompt_text = Some(prompt_text.into());
        self
    }

    pub fn with_language(mut self, lang: impl Into<String>) -> Self {
        self.language = Some(lang.into());
        self
    }

    /// multipart 로 보낼 필드 목록(텍스트 필드만).
    ///
    /// 실제 바이트 인코딩은 호출측 HTTP 클라이언트가 한다 — 여기서는 **무엇을 보낼지**만 정한다.
    pub fn text_fields(&self) -> Vec<(&'static str, &str)> {
        let mut f = vec![("text", self.text.as_str())];
        if let Some(t) = &self.prompt_text {
            f.push(("prompt_text", t.as_str()));
        }
        if let Some(l) = &self.language {
            f.push(("language", l.as_str()));
        }
        f
    }
}

/// 원격 호출 실패 사유 — 호출측이 폴백 여부를 판단한다.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RemoteError {
    /// 연결 자체가 안 됨(서버 꺼짐, 방화벽).
    Unreachable(String),
    /// 인증 실패(토큰 불일치).
    Unauthorized,
    /// 서버가 5xx.
    ServerError(u16, String),
    /// 응답 형식 문제(오디오 아님).
    BadResponse(String),
    /// 타임아웃 — `soft` 면 폴백 고려, 아니면 실패.
    Timeout { soft: bool },
}

impl RemoteError {
    /// 로컬 폴백을 시도할 가치가 있는가.
    ///
    /// 인증 실패는 폴백해도 되지만(로컬 목소리로 대화 계속),
    /// 잘못된 요청은 폴백해도 같은 문제가 재발하므로 false.
    pub fn should_fallback(&self) -> bool {
        matches!(
            self,
            Self::Unreachable(_) | Self::ServerError(_, _) | Self::Timeout { .. }
        )
    }

    /// 사용자/로그에 보여줄 reason 코드.
    pub fn reason(&self) -> &'static str {
        match self {
            Self::Unreachable(_) => "remote_unreachable",
            Self::Unauthorized => "remote_unauthorized",
            Self::ServerError(_, _) => "remote_server_error",
            Self::BadResponse(_) => "remote_bad_response",
            Self::Timeout { soft: true } => "remote_soft_timeout",
            Self::Timeout { soft: false } => "remote_timeout",
        }
    }
}

impl std::fmt::Display for RemoteError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unreachable(m) => write!(f, "remote_unreachable: {m}"),
            Self::Unauthorized => write!(f, "remote_unauthorized"),
            Self::ServerError(c, m) => write!(f, "remote_server_error({c}): {m}"),
            Self::BadResponse(m) => write!(f, "remote_bad_response: {m}"),
            Self::Timeout { soft } => write!(
                f,
                "{}",
                if *soft { "remote_soft_timeout" } else { "remote_timeout" }
            ),
        }
    }
}

/// 합성 결과 — 서버가 WAV 또는 raw f32 를 준다.
#[derive(Debug, Clone, PartialEq)]
pub struct RemoteAudio {
    pub samples: Vec<f32>,
    pub sample_rate: u32,
}

impl RemoteAudio {
    /// WAV(RIFF) 또는 raw f32(LE) 응답을 샘플로 변환한다.
    ///
    /// * `RIFF` 로 시작 → 16-bit PCM WAV 로 가정하고 디코딩
    /// * 그 외 → raw f32 LE (길이가 4의 배수여야 함)
    /// * `sample_rate_hint` 는 raw 인 경우에만 쓰인다(서버 `x-sample-rate`).
    pub fn from_body(body: &[u8], sample_rate_hint: Option<u32>) -> Result<Self, RemoteError> {
        if body.is_empty() {
            return Err(RemoteError::BadResponse("빈 응답".into()));
        }
        if body.starts_with(b"RIFF") {
            return parse_wav(body);
        }
        if body.len() % 4 != 0 {
            return Err(RemoteError::BadResponse(format!(
                "raw f32 로 보기엔 길이가 4의 배수가 아니다: {} bytes",
                body.len()
            )));
        }
        let sr = sample_rate_hint.ok_or_else(|| {
            RemoteError::BadResponse("raw f32 인데 x-sample-rate 헤더가 없다".into())
        })?;
        let samples = body
            .chunks_exact(4)
            .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
            .collect();
        Ok(Self { samples, sample_rate: sr })
    }

    pub fn duration_secs(&self) -> f32 {
        if self.sample_rate == 0 {
            0.0
        } else {
            self.samples.len() as f32 / self.sample_rate as f32
        }
    }
}

/// 16-bit PCM WAV 최소 파서 — `data` 청크를 찾아 f32 로.
fn parse_wav(w: &[u8]) -> Result<RemoteAudio, RemoteError> {
    if w.len() < 12 || &w[8..12] != b"WAVE" {
        return Err(RemoteError::BadResponse("RIFF 이지만 WAVE 아님".into()));
    }
    let mut pos = 12;
    let mut sample_rate = 0u32;
    let mut channels = 1u16;
    let mut bits = 16u16;
    while pos + 8 <= w.len() {
        let id = &w[pos..pos + 4];
        let size = u32::from_le_bytes([w[pos + 4], w[pos + 5], w[pos + 6], w[pos + 7]]) as usize;
        let body = pos + 8;
        match id {
            b"fmt " => {
                if size >= 16 && body + 16 <= w.len() {
                    channels = u16::from_le_bytes([w[body + 2], w[body + 3]]);
                    sample_rate = u32::from_le_bytes([w[body + 4], w[body + 5], w[body + 6], w[body + 7]]);
                    bits = u16::from_le_bytes([w[body + 14], w[body + 15]]);
                }
            }
            b"data" => {
                let end = (body + size).min(w.len());
                if bits != 16 {
                    return Err(RemoteError::BadResponse(format!(
                        "{bits}-bit WAV 는 지원하지 않는다(16-bit PCM 만)"
                    )));
                }
                let raw = &w[body..end];
                let mut samples = Vec::with_capacity(raw.len() / 2);
                for c in raw.chunks_exact(2) {
                    samples.push(i16::from_le_bytes([c[0], c[1]]) as f32 / i16::MAX as f32);
                }
                // 스테레오면 다운믹스(모노 평균).
                if channels == 2 {
                    let mono: Vec<f32> = samples.chunks(2).map(|p| {
                        if p.len() == 2 { (p[0] + p[1]) * 0.5 } else { p[0] }
                    }).collect();
                    return Ok(RemoteAudio { samples: mono, sample_rate });
                }
                if sample_rate == 0 {
                    return Err(RemoteError::BadResponse("WAV 에 sample_rate 가 없다".into()));
                }
                return Ok(RemoteAudio { samples, sample_rate });
            }
            _ => {}
        }
        pos = body + size + (size & 1);
    }
    Err(RemoteError::BadResponse("WAV 에 data 청크가 없다".into()))
}

/// 헬스 응답.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RemoteHealth {
    pub ok: bool,
    pub sample_rate: u32,
    pub cuda: bool,
}

impl RemoteHealth {
    /// `{ok, sample_rate, cuda}` JSON 을 관대하게 읽는다(키가 없어도 기본값).
    pub fn from_json(v: &serde_json::Value) -> Self {
        Self {
            ok: v.get("ok").and_then(|x| x.as_bool()).unwrap_or(false),
            sample_rate: v.get("sample_rate").and_then(|x| x.as_u64()).unwrap_or(0) as u32,
            cuda: v.get("cuda").and_then(|x| x.as_bool()).unwrap_or(false),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_from_env_requires_url() {
        // 테스트 프로세스에 REMOTE_TTS_URL 이 없으면 None.
        if std::env::var_os("REMOTE_TTS_URL").is_none() {
            assert!(RemoteConfig::from_env().is_none());
        }
    }

    #[test]
    fn urls_are_joined_without_double_slash() {
        let c = RemoteConfig { base_url: "http://h:8004".into(), ..Default::default() };
        assert_eq!(c.health_url(), "http://h:8004/health");
        assert_eq!(c.speech_url(), "http://h:8004/v1/audio/speech");
    }

    #[test]
    fn speech_fields_include_optional_parts() {
        let r = SpeechRequest::new("안녕").with_language("ko");
        assert_eq!(r.text_fields(), vec![("text", "안녕"), ("language", "ko")]);

        let r2 = SpeechRequest::new("hi").with_prompt(vec![0; 4], "hello");
        let f = r2.text_fields();
        assert!(f.contains(&("prompt_text", "hello")));
        assert!(!f.iter().any(|(k, _)| *k == "language"));
    }

    #[test]
    fn raw_f32_body_decodes_with_hint() {
        let mut b = Vec::new();
        for v in [0.0f32, 0.5, -0.5] { b.extend_from_slice(&v.to_le_bytes()); }
        let a = RemoteAudio::from_body(&b, Some(24000)).unwrap();
        assert_eq!(a.samples, vec![0.0, 0.5, -0.5]);
        assert_eq!(a.sample_rate, 24000);
    }

    #[test]
    fn raw_f32_without_rate_is_error() {
        let mut b = Vec::new();
        for v in [0.0f32, 0.5] { b.extend_from_slice(&v.to_le_bytes()); }
        let e = RemoteAudio::from_body(&b, None).unwrap_err();
        assert!(matches!(e, RemoteError::BadResponse(_)));
        assert_eq!(e.reason(), "remote_bad_response");
    }

    #[test]
    fn mono_16bit_wav_parses() {
        // 24kHz, 1채널, 16비트, 샘플 3개
        let sr = 24_000u32; let pcm: [i16; 3] = [0, 16384, -16384];
        let mut data = Vec::new();
        for s in pcm { data.extend_from_slice(&s.to_le_bytes()); }
        let mut w = Vec::new();
        w.extend_from_slice(b"RIFF");
        w.extend_from_slice(&((36 + data.len()) as u32).to_le_bytes());
        w.extend_from_slice(b"WAVEfmt ");
        w.extend_from_slice(&16u32.to_le_bytes());
        w.extend_from_slice(&1u16.to_le_bytes());
        w.extend_from_slice(&1u16.to_le_bytes());
        w.extend_from_slice(&sr.to_le_bytes());
        w.extend_from_slice(&(sr * 2).to_le_bytes());
        w.extend_from_slice(&2u16.to_le_bytes());
        w.extend_from_slice(&16u16.to_le_bytes());
        w.extend_from_slice(b"data");
        w.extend_from_slice(&(data.len() as u32).to_le_bytes());
        w.extend_from_slice(&data);

        let a = RemoteAudio::from_body(&w, None).unwrap();
        assert_eq!(a.sample_rate, sr);
        assert_eq!(a.samples.len(), 3);
        assert!((a.samples[1] - 0.5).abs() < 1e-3);
        assert!((a.duration_secs() - 3.0 / 24000.0).abs() < 1e-6);
    }

    #[test]
    fn stereo_wav_is_downmixed() {
        let sr = 16000u32;
        let interleaved: [i16; 4] = [16384, -16384, 8192, 8192]; // L,R,L,R
        let mut data = Vec::new();
        for s in interleaved { data.extend_from_slice(&s.to_le_bytes()); }
        let mut w = Vec::new();
        w.extend_from_slice(b"RIFF"); w.extend_from_slice(&((36+data.len()) as u32).to_le_bytes());
        w.extend_from_slice(b"WAVEfmt "); w.extend_from_slice(&16u32.to_le_bytes());
        w.extend_from_slice(&1u16.to_le_bytes()); w.extend_from_slice(&2u16.to_le_bytes());
        w.extend_from_slice(&sr.to_le_bytes()); w.extend_from_slice(&(sr*4).to_le_bytes());
        w.extend_from_slice(&4u16.to_le_bytes()); w.extend_from_slice(&16u16.to_le_bytes());
        w.extend_from_slice(b"data"); w.extend_from_slice(&(data.len() as u32).to_le_bytes());
        w.extend_from_slice(&data);

        let a = RemoteAudio::from_body(&w, None).unwrap();
        assert_eq!(a.samples.len(), 2, "스테레오는 모노로 평균");
        assert!(a.samples[0].abs() < 1e-3, "L+(-L) 평균은 0");
    }

    #[test]
    fn empty_body_is_bad_response() {
        assert!(matches!(RemoteAudio::from_body(&[], Some(24000)), Err(RemoteError::BadResponse(_))));
    }

    #[test]
    fn fallback_policy() {
        assert!(RemoteError::Unreachable("x".into()).should_fallback());
        assert!(RemoteError::ServerError(500, "x".into()).should_fallback());
        assert!(RemoteError::Timeout { soft: true }.should_fallback());
        // 인증 실패는 폴백하지 않는다 — 토큰 설정 오류를 숨기면 안 된다.
        assert!(!RemoteError::Unauthorized.should_fallback());
        assert!(!RemoteError::BadResponse("x".into()).should_fallback());
    }

    #[test]
    fn health_parses_leniently() {
        let h = RemoteHealth::from_json(&serde_json::json!({"ok": true, "sample_rate": 24000, "cuda": true}));
        assert!(h.ok && h.cuda);
        assert_eq!(h.sample_rate, 24000);
        let h2 = RemoteHealth::from_json(&serde_json::json!({}));
        assert!(!h2.ok);
    }
}
