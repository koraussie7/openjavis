// ⛔ DO NOT COPY THIS FILE ELSEWHERE.
// OpenLive Rust has a single home: openlive-rs. Frozen copies exist under
// ~/openjavis_rust/native, ~/CodeGPT/openjavis-rust/native, ~/CodeGPT/openlive/native,
// ~/openjavis/native — never edit those. Read ../AGENTS.md before changing anything.

//! ol-voice::vad — 음성 활동 감지 (Voice Activity Detection).
//!
//! 순수 함수만 제공한다. 오디오 샘플(i16 PCM) 을 받아서 어느 구간이 음성인지
//! 에너지 임계값으로 판정한다. 실제 오디오 캡처는 호출측(CPAL/rodio 등)이 담당한다.

/// 프레임(20ms 정도) 단위 VAD 결과.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameDecision {
    /// 무음/잡음
    Silence,
    /// 음성
    Speech,
}

/// VAD 백엔드 추상화 — 에너지 VAD 와 Silero 를 교체 가능하게 한다(WP4.5.1).
///
/// 왜 트레이트인가: Silero 는 ONNX 모델이 있어야 동작하고(네이티브 의존), 에너지 VAD 는
/// 순수 계산이다. 기본 빌드(`default = []`)는 **네이티브 의존 없이** 순수 VAD 만 포함해야
/// 하므로, 둘을 같은 타입으로 강제하면 안 된다. 호출측은 `Box<dyn VadBackend>` 로 받는다.
pub trait VadBackend: Send {
    /// 한 프레임을 밀어넣고 `(결정, utterance 완료 여부)` 를 돌려준다.
    ///
    /// `utterance_complete == true` 는 "직전까지 음성이었고 지금 침묵이 임계치를 넘었다"는
    /// 뜻이다. 호출측은 이 시점에 누적 PCM 을 STT 로 보낸다.
    fn feed(&mut self, pcm: &[i16]) -> (FrameDecision, bool);

    /// 현재 음성 구간 중인가.
    fn in_speech(&self) -> bool;

    /// 상태 초기화(새 세션/새 스트림).
    fn reset(&mut self);

    /// 사람이 읽을 백엔드 이름(로그/진단용). 예: `energy`, `silero`.
    fn name(&self) -> &'static str;
}

impl VadBackend for Vad {
    fn feed(&mut self, pcm: &[i16]) -> (FrameDecision, bool) {
        Vad::feed(self, pcm)
    }
    fn in_speech(&self) -> bool {
        Vad::in_speech(self)
    }
    fn reset(&mut self) {
        Vad::reset(self)
    }
    fn name(&self) -> &'static str {
        "energy"
    }
}

/// VAD 설정.
#[derive(Debug, Clone, Copy)]
pub struct VadConfig {
    /// 에너지 임계값 (0.0 ~ 1.0). 기본 0.02.
    pub energy_threshold: f32,
    /// 최소 음성 길이(프레임 수). 기본 3.
    pub min_speech_frames: usize,
    /// 최소 무음 길이(프레임 수). 기본 5.
    pub min_silence_frames: usize,
}

impl Default for VadConfig {
    fn default() -> Self {
        Self { energy_threshold: 0.02, min_speech_frames: 3, min_silence_frames: 5 }
    }
}

/// VAD 상태머신.
///
/// `feed` 로 프레임을 하나씩 밀어넣고, 음성 구간이 끝나면 `utterance_complete` 가
/// true 를 반환한다. 호출측은 이 시점에 accumulated PCM 을 STT 에 보낸다.
pub struct Vad {
    cfg: VadConfig,
    /// 현재 누적된 프레임 결정들.
    decisions: Vec<FrameDecision>,
    /// 현재 구간이 음성인가.
    in_speech: bool,
    /// 현재 연속 침묵 프레임 수.
    silence_run: usize,
    /// 현재 연속 음성 프레임 수.
    speech_run: usize,
}

impl Default for Vad {
    fn default() -> Self {
        Self::new()
    }
}

impl Vad {
    pub fn new() -> Self {
        Self::with_config(VadConfig::default())
    }

    pub fn with_config(cfg: VadConfig) -> Self {
        Self { cfg, decisions: Vec::new(), in_speech: false, silence_run: 0, speech_run: 0 }
    }

    /// 한 프레임(PCM i16 샘플 덩어리)을 밀어넣는다.
    /// 반환: `(decision, utterance_complete)` — 완료된 utterance 가 있으면 true.
    pub fn feed(&mut self, pcm: &[i16]) -> (FrameDecision, bool) {
        let decision = if pcm.is_empty() {
            FrameDecision::Silence
        } else {
            let energy = pcm.iter().map(|&s| (s as f32).abs() / i16::MAX as f32).sum::<f32>() / pcm.len() as f32;
            if energy > self.cfg.energy_threshold {
                FrameDecision::Speech
            } else {
                FrameDecision::Silence
            }
        };

        let mut complete = false;
        match decision {
            FrameDecision::Speech => {
                self.speech_run += 1;
                self.silence_run = 0;
                if !self.in_speech && self.speech_run >= self.cfg.min_speech_frames {
                    self.in_speech = true;
                }
            }
            FrameDecision::Silence => {
                self.silence_run += 1;
                if self.in_speech && self.silence_run >= self.cfg.min_silence_frames {
                    self.in_speech = false;
                    complete = true; // utterance 끝
                }
            }
        }
        self.decisions.push(decision);
        (decision, complete)
    }

    /// 현재까지의 모든 결정을 반환.
    pub fn decisions(&self) -> &[FrameDecision] {
        &self.decisions
    }

    /// 현재 음성 구간 중인가.
    pub fn in_speech(&self) -> bool {
        self.in_speech
    }

    /// 리셋.
    pub fn reset(&mut self) {
        self.decisions.clear();
        self.in_speech = false;
        self.silence_run = 0;
        self.speech_run = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn silence_frame() -> Vec<i16> {
        vec![0; 160] // 20ms @ 8kHz
    }

    fn speech_frame() -> Vec<i16> {
        vec![5000; 160] // 충분한 에너지
    }

    #[test]
    fn silence_is_detected() {
        let mut vad = Vad::new();
        let (d, complete) = vad.feed(&silence_frame());
        assert_eq!(d, FrameDecision::Silence);
        assert!(!complete);
    }

    #[test]
    fn speech_is_detected_after_min_frames() {
        let mut vad = Vad::new();
        let mut complete = false;
        for _ in 0..3 {
            let (d, c) = vad.feed(&speech_frame());
            assert_eq!(d, FrameDecision::Speech);
            complete = c;
        }
        assert!(vad.in_speech());
        assert!(!complete);
    }

    #[test]
    fn utterance_complete_after_min_silence() {
        let mut vad = Vad::new();
        // 음성 구간 시작
        for _ in 0..3 {
            vad.feed(&speech_frame());
        }
        assert!(vad.in_speech());
        // 침묵 구간 → 완료
        let mut complete = false;
        for _ in 0..5 {
            let (_, c) = vad.feed(&silence_frame());
            complete = c;
        }
        assert!(complete);
        assert!(!vad.in_speech());
    }

    #[test]
    fn default_config_reasonable() {
        let cfg = VadConfig::default();
        assert!((0.0..=1.0).contains(&cfg.energy_threshold));
        assert!(cfg.min_speech_frames > 0);
        assert!(cfg.min_silence_frames > 0);
    }

    #[test]
    fn reset_clears_state() {
        let mut vad = Vad::new();
        vad.feed(&speech_frame());
        vad.reset();
        assert!(!vad.in_speech());
        assert!(vad.decisions().is_empty());
    }
}

#[cfg(test)]
mod backend_tests {
    use super::*;

    /// 기존 에너지 VAD 가 트레이트로도 **동일하게** 동작해야 한다(무회귀).
    #[test]
    fn energy_vad_via_trait_matches_direct() {
        let frames: Vec<Vec<i16>> = (0..12)
            .map(|i| if (3..8).contains(&i) { vec![8000; 320] } else { vec![0; 320] })
            .collect();

        let mut direct = Vad::new();
        let mut via_trait: Box<dyn VadBackend> = Box::new(Vad::new());

        for f in &frames {
            assert_eq!(direct.feed(f), via_trait.feed(f));
        }
        assert_eq!(direct.in_speech(), via_trait.in_speech());
    }

    #[test]
    fn backend_reports_its_name() {
        let b: Box<dyn VadBackend> = Box::new(Vad::new());
        assert_eq!(b.name(), "energy");
    }

    #[test]
    fn utterance_completes_after_silence_run() {
        let mut v = Vad::new();
        // 음성 5프레임 -> in_speech
        for _ in 0..5 {
            v.feed(&vec![8000; 320]);
        }
        assert!(v.in_speech());
        // 침묵 5프레임(min_silence_frames) -> 완료
        let mut completed = false;
        for _ in 0..5 {
            let (_, c) = v.feed(&vec![0; 320]);
            completed |= c;
        }
        assert!(completed);
        assert!(!v.in_speech());
    }
}
