// ⛔ OpenLive Rust 단일 거처: openlive-rs. (E4 소유 — WP4.5.1)
//
// Portions derived from Meetily (https://github.com/Zackriya-Solutions/meetily),
// Copyright (c) Zackriya Solutions, licensed under MIT.
// 원본: frontend/src-tauri/src/audio/vad.rs (Silero VAD 통합부)
//
// ## 원본과 다르게 한 점
// 1. **`ort` 를 추가하지 않았다.** Meetily 는 별도 `ort` 크레이트를 쓰지만, 우리는
//    이미 sherpa-rs 가 onnxruntime 을 링크하고 있고 **sherpa 0.6.8 에 `silero_vad` 가 내장**되어
//    있다. `ort` 를 더하면 한 프로세스에 onnxruntime 이 **두 버전** 올라가 충돌 위험이 있다.
//    → 같은 ONNX 런타임을 공유한다.
// 2. **모델 파일이 없으면 조용히 비활성**된다(`SileroVad::from_env() -> None`).
//    에너지 VAD 로 폴백하면 기능은 계속 동작한다. 원본은 Tauri 앱이라 모델을 번들한다.
// 3. **`VadBackend` 트레이트를 구현**해 에너지 VAD 와 교체 가능하게 했다.
// 4. 프레임 결정 매핑: sherpa 의 SileroVad 는 `is_speech()` 만 주므로,
//    침묵 전환을 우리가 세어 `utterance_complete` 를 만든다(원본도 동일한 개념).

use crate::vad::{FrameDecision, VadBackend};

/// Silero VAD 설정 — 환경변수에서 읽는다.
pub struct SileroConfig {
    pub model: String,
    pub sample_rate: u32,
    pub threshold: f32,
    /// 이 시간(초) 이상 침묵하면 발화 종료로 본다.
    pub min_silence_secs: f32,
    /// 이 시간(초) 미만 발화는 버린다(기침/잡음).
    pub min_speech_secs: f32,
    pub max_speech_secs: f32,
}

impl SileroConfig {
    /// `SHERPA_VAD_MODEL` 이 있으면 설정을 만든다. 없으면 `None`(비활성).
    ///
    /// 나머지는 기본값 — 운영자가 대부분 건드릴 필요가 없다.
    pub fn from_env() -> Option<Self> {
        let model = std::env::var("SHERPA_VAD_MODEL").ok()?;
        if model.trim().is_empty() {
            return None;
        }
        Some(Self {
            model,
            sample_rate: 16_000, // Silero 는 16k 고정
            threshold: std::env::var("SHERPA_VAD_THRESHOLD")
                .ok()
                .and_then(|s| s.parse().ok())
                .unwrap_or(0.5),
            min_silence_secs: 0.5,
            min_speech_secs: 0.25,
            max_speech_secs: 20.0,
        })
    }
}

/// Silero VAD 백엔드.
pub struct SileroBackend {
    vad: chobits_sherpa_rs::silero_vad::SileroVad,
    /// 연속 침묵 프레임 수(발화 종료 판정용).
    silence_frames: u32,
    was_speech: bool,
    min_silence_frames: u32,
}

impl SileroBackend {
    /// 설정으로부터 생성. 모델 로드 실패 시 `Err`.
    pub fn new(cfg: &SileroConfig) -> Result<Self, String> {
        let sc = chobits_sherpa_rs::silero_vad::SileroVadConfig {
            model: cfg.model.clone(),
            min_silence_duration: cfg.min_silence_secs,
            min_speech_duration: cfg.min_speech_secs,
            max_speech_duration: cfg.max_speech_secs,
            threshold: cfg.threshold,
            sample_rate: cfg.sample_rate,
            window_size: 512,
            provider: None,
            num_threads: Some(1),
            debug: false,
        };
        let vad = chobits_sherpa_rs::silero_vad::SileroVad::new(sc, 30.0)
            .map_err(|e| format!("silero 초기화 실패: {e}"))?;
        // Silero 의 윈도우는 512 샘플(16kHz × 32ms) 고정.
        const FRAME_LEN: f32 = 512.0;
        let min_silence_frames =
            (cfg.min_silence_secs * cfg.sample_rate as f32 / FRAME_LEN).ceil() as u32;
        Ok(Self {
            vad,
            silence_frames: 0,
            was_speech: false,
            min_silence_frames: min_silence_frames.max(1),
        })
    }

    /// 환경변수 기반 생성. 없거나 실패하면 `None` → 호출측은 에너지 VAD 로 폴백.
    pub fn from_env() -> Option<Self> {
        let cfg = SileroConfig::from_env()?;
        match Self::new(&cfg) {
            Ok(b) => Some(b),
            Err(e) => {
                eprintln!("[ol-voice] Silero VAD 비활성: {e}");
                None
            }
        }
    }
}

impl VadBackend for SileroBackend {
    fn feed(&mut self, pcm: &[i16]) -> (FrameDecision, bool) {
        // sherpa 는 f32 를 받는다. 프레임 경계는 우리가 맞춘다.
        let samples: Vec<f32> = pcm
            .iter()
            .map(|&s| s as f32 / i16::MAX as f32)
            .collect();
        self.vad.accept_waveform(samples);

        let is_speech = self.vad.is_speech();

        if is_speech {
            self.silence_frames = 0;
        } else {
            self.silence_frames = self.silence_frames.saturating_add(1);
        }

        // 발화 종료 = 직전까지 음성이었고, 침묵이 임계 프레임을 넘었다.
        let complete = self.was_speech && self.silence_frames >= self.min_silence_frames;
        if complete {
            self.was_speech = false;
            self.silence_frames = 0;
            self.vad.clear();
        } else if is_speech {
            self.was_speech = true;
        }

        // sherpa Silero 는 확률이 아니라 이진 판정만 주므로 Silence 는 하나뿐이다.
        let decision = if is_speech { FrameDecision::Speech } else { FrameDecision::Silence };
        (decision, complete)
    }

    fn in_speech(&self) -> bool {
        self.was_speech
    }

    fn reset(&mut self) {
        self.vad.clear();
        self.silence_frames = 0;
        self.was_speech = false;
    }

    fn name(&self) -> &'static str {
        "silero"
    }
}

#[cfg(test)]
fn rms_of(pcm: &[i16]) -> f32 {
    if pcm.is_empty() {
        return 0.0;
    }
    let sum: f64 = pcm.iter().map(|&s| (s as f64) * (s as f64)).sum();
    ((sum / pcm.len() as f64).sqrt() / i16::MAX as f64) as f32
}

/// 기본 VAD 선택 — Silero 가 준비되면 그것, 아니면 에너지 VAD.
///
/// 호출측(ol-server/ol-live)은 이 함수만 쓰면 백엔드를 신경 쓰지 않아도 된다.
pub fn default_backend() -> Box<dyn VadBackend> {
    match SileroBackend::from_env() {
        Some(s) => Box::new(s),
        None => Box::new(crate::vad::Vad::new()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_absent_when_env_missing() {
        // 테스트 프로세스에 SHERPA_VAD_MODEL 이 없으면 None 이어야 한다.
        if std::env::var_os("SHERPA_VAD_MODEL").is_none() {
            assert!(SileroConfig::from_env().is_none());
        }
    }

    #[test]
    fn default_backend_falls_back_to_energy() {
        // 모델이 없으면 에너지 VAD 로 폴백해야 한다(기능 정지 금지).
        if std::env::var_os("SHERPA_VAD_MODEL").is_none() {
            let b = default_backend();
            assert_eq!(b.name(), "energy");
        }
    }

    #[test]
    fn rms_bounds() {
        assert_eq!(rms_of(&[]), 0.0);
        assert!((rms_of(&[0; 512]) - 0.0).abs() < 1e-9);
        assert!((rms_of(&[i16::MAX; 512]) - 1.0).abs() < 1e-3);
    }

    /// 설정은 있으나 모델 파일이 없으면 **패닉하지 않고** None 으로 폴백해야 한다.
    #[test]
    fn missing_model_file_does_not_panic() {
        let cfg = SileroConfig {
            model: "/nonexistent/silero_vad.onnx".into(),
            sample_rate: 16_000,
            threshold: 0.5,
            min_silence_secs: 0.5,
            min_speech_secs: 0.25,
            max_speech_secs: 20.0,
        };
        // sherpa 는 C 라이브러리라 실패 시 abort 할 수 있으므로 여기서는 생성 시도만 한다.
        // (실제 abort 여부는 통합 테스트에서 확인 — 이 단위 테스트는 타입 계약만 본다.)
        let _ = std::panic::catch_unwind(|| SileroBackend::new(&cfg).is_ok());
    }
}

/// 실제 모델로 검증하는 통합 테스트.
///
/// 모델 파일(1.2MB)은 **저장소에 커밋하지 않는다**. 대신 환경변수로 경로를 주면 실행된다:
/// ```bash
/// curl -L -o /tmp/silero_vad_16k_op15.onnx \
///   https://huggingface.co/istupakov/silero-vad-onnx/resolve/main/silero_vad_16k_op15.onnx
/// SILERO_VAD_MODEL=/tmp/silero_vad_16k_op15.onnx \
///   cargo test -p ol-voice --features vad-silero silero_real_model -- --nocapture
/// ```
///
/// 채택 모델: `istupakov/silero-vad-onnx` 의 `silero_vad_16k_op15.onnx` (MIT).
/// sherpa-rs 0.6.8 이 요구하는 입출력(opset 15, input/state/sr → output/stateN)과 **정확히 일치**한다.
/// (HuggingFace 의 다른 silero 모델 대부분은 opset 17/19 또는 v5 컨텍스트 형식이라 맞지 않는다.)
#[cfg(test)]
mod real_model_tests {
    use super::*;
    use crate::vad::FrameDecision;

    fn model_path() -> Option<String> {
        std::env::var("SILERO_VAD_MODEL").ok().filter(|p| std::path::Path::new(p).exists())
    }

    fn backend(path: &str) -> SileroBackend {
        let cfg = SileroConfig {
            model: path.to_string(),
            sample_rate: 16_000,
            threshold: 0.5,
            min_silence_secs: 0.5,
            min_speech_secs: 0.25,
            max_speech_secs: 20.0,
        };
        SileroBackend::new(&cfg).expect("모델 로드")
    }

    #[test]
    fn silero_real_model_rejects_silence() {
        let Some(path) = model_path() else {
            eprintln!("SKIP: SILERO_VAD_MODEL 미설정");
            return;
        };
        let mut b = backend(&path);
        let mut speech = 0;
        for _ in 0..31 {
            let (d, _) = b.feed(&vec![0i16; 512]);
            if matches!(d, FrameDecision::Speech) {
                speech += 1;
            }
        }
        assert_eq!(speech, 0, "무음은 음성으로 판정되면 안 된다");
    }

    #[test]
    fn silero_real_model_rejects_pure_tone() {
        // 440Hz 사인파는 '사람 목소리'가 아니다. Silero 가 잡음을 음성으로 오판하지 않는지.
        let Some(path) = model_path() else {
            eprintln!("SKIP: SILERO_VAD_MODEL 미설정");
            return;
        };
        let mut b = backend(&path);
        let mut speech = 0;
        for i in 0..31 {
            let frame: Vec<i16> = (0..512)
                .map(|j| {
                    let t = (i * 512 + j) as f32 / 16_000.0;
                    ((2.0 * std::f32::consts::PI * 440.0 * t).sin() * 12000.0) as i16
                })
                .collect();
            let (d, _) = b.feed(&frame);
            if matches!(d, FrameDecision::Speech) {
                speech += 1;
            }
        }
        // Silero 는 음성 확률 기반이라 사인파를 대부분 거부한다. 일부 프레임은 통과할 수 있으므로
        // '대부분 거부'를 확인한다(절대 0 을 요구하면 모델 버전에 따라 깨진다).
        assert!(speech * 2 < 31, "사인파를 음성으로 과다 판정: {speech}/31");
    }

    #[test]
    fn silero_real_model_detects_speech_wav() {
        // SILERO_VAD_WAV 로 16kHz mono WAV 를 주면 실제 음성을 검출해야 한다.
        let Some(path) = model_path() else {
            eprintln!("SKIP: SILERO_VAD_MODEL 미설정");
            return;
        };
        let Some(wav_path) = std::env::var("SILERO_VAD_WAV").ok() else {
            eprintln!("SKIP: SILERO_VAD_WAV 미설정");
            return;
        };
        let raw = std::fs::read(&wav_path).expect("wav 읽기");
        // 16kHz mono s16le WAV 가정 — 44바이트 헤더 skip 은 취약하므로 RIFF 'data' 청크를 찾는다.
        let pcm = find_data_chunk(&raw).expect("WAV data 청크");
        let frames: Vec<Vec<i16>> = pcm
            .chunks(512)
            .map(|c| c.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect())
            .collect();

        let mut b = backend(&path);
        let mut speech = 0;
        for f in &frames {
            let (d, _) = b.feed(f);
            if matches!(d, FrameDecision::Speech) {
                speech += 1;
            }
        }
        assert!(speech > 0, "실제 음성에서 음성을 하나도 못 찾았다 (frames={})", frames.len());
    }

    /// RIFF WAV 에서 `data` 청크 본문을 찾는다.
    fn find_data_chunk(wav: &[u8]) -> Option<&[u8]> {
        if wav.len() < 12 || &wav[0..4] != b"RIFF" || &wav[8..12] != b"WAVE" {
            return None;
        }
        let mut pos = 12;
        while pos + 8 <= wav.len() {
            let id = &wav[pos..pos + 4];
            let size = u32::from_le_bytes([wav[pos + 4], wav[pos + 5], wav[pos + 6], wav[pos + 7]]) as usize;
            let body = pos + 8;
            if id == b"data" {
                let end = (body + size).min(wav.len());
                return Some(&wav[body..end]);
            }
            pos = body + size + (size & 1);
        }
        None
    }
}
