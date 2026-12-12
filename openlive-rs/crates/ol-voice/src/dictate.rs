// ⛔ DO NOT COPY THIS FILE ELSEWHERE.
// OpenLive Rust has a single home: openlive-rs. Frozen copies exist under
// ~/openjavis_rust/native, ~/CodeGPT/openjavis-rust/native, ~/CodeGPT/openlive/native,
// ~/openjavis/native — never edit those. Read ../AGENTS.md before changing anything.

//! ol-voice::dictate — 받아쓰기 파이프라인.
//!
//! VAD(음성 활동 감지) 로 음성 구간을 잘라내고, STT 엔진으로 전사해 텍스트를
//! 돌려준다. 실제 오디오 캡처와 STT 실행은 호출측(콜백/트레이트 객체)이 담당한다.

use crate::vad::Vad;
use ol_core::VoiceEngineProvider;

/// 받아쓰기 세션 상태.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DictateState {
    /// 대기 중 (음성 구간 아님)
    Idle,
    /// 음성 구간 수집 중
    Listening,
    /// utterance 완료, STT 대기 중
    Transcribing,
}

/// 받아쓰기 결과.
#[derive(Debug, Clone, PartialEq)]
pub struct DictateResult {
    /// 전사된 텍스트.
    pub text: String,
    /// 사용한 STT 엔진 id.
    pub engine: String,
}

/// 받아쓰기 파이프라인.
///
/// `Vad` 로 프레임을 밀어넣고, utterance 가 완료되면 지정한 STT 엔진으로 전사한다.
pub struct Dictate<'a> {
    vad: Vad,
    engine: &'a dyn VoiceEngineProvider,
    engine_id: String,
    /// 현재 utterance 에 수집된 PCM (실제 오디오는 호출측이 보유, 여기서는 길이만 추적).
    pcm_len: usize,
    state: DictateState,
}

impl<'a> Dictate<'a> {
    pub fn new(engine: &'a dyn VoiceEngineProvider, engine_id: impl Into<String>) -> Self {
        Self { vad: Vad::new(), engine, engine_id: engine_id.into(), pcm_len: 0, state: DictateState::Idle }
    }

    /// PCM 샘플을 공급한다. utterance 가 완료되면 `Some(Vec<i16>)` 로 누적된 PCM 길이를
    /// 알린다(실제 오디오 버퍼는 호출측이 관리).
    pub fn feed_pcm(&mut self, pcm: &[i16]) -> Option<usize> {
        let (_decision, complete) = self.vad.feed(pcm);
        self.pcm_len += pcm.len();
        if complete {
            let len = self.pcm_len;
            self.pcm_len = 0;
            self.state = DictateState::Transcribing;
            Some(len)
        } else {
            match self.vad.in_speech() {
                true => self.state = DictateState::Listening,
                false => self.state = DictateState::Idle,
            }
            None
        }
    }

    /// 완료된 utterance 를 STT 로 전사한다.
    pub async fn transcribe(&mut self, audio: &[i16]) -> Result<DictateResult, String> {
        let pcm_bytes: Vec<u8> = audio.iter().flat_map(|&s| s.to_le_bytes()).collect();
        let text = self.engine.transcribe(&self.engine_id, &pcm_bytes).await?;
        self.state = DictateState::Idle;
        Ok(DictateResult { text, engine: self.engine_id.clone() })
    }

    pub fn state(&self) -> DictateState {
        self.state
    }

    pub fn reset(&mut self) {
        self.vad.reset();
        self.pcm_len = 0;
        self.state = DictateState::Idle;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vad::Vad;
    use ol_core::{BoxFut, VoiceEngineProvider, VoiceFamily};

    struct FakeEngine;

    impl VoiceEngineProvider for FakeEngine {
        fn catalog(&self) -> BoxFut<'_, Vec<VoiceFamily>> {
            Box::pin(async { Vec::new() })
        }
        fn synthesize(&self, _e: &str, _t: &str, _v: Option<&str>) -> BoxFut<'_, Result<Vec<u8>, String>> {
            Box::pin(async { Ok(Vec::new()) })
        }
        fn transcribe(&self, _e: &str, _a: &[u8]) -> BoxFut<'_, Result<String, String>> {
            Box::pin(async { Ok("transcribed text".to_string()) })
        }
    }

    #[test]
    fn vad_state_transitions() {
        let mut vad = Vad::new();
        // 음성 3 프레임 → 말하기 시작
        for _ in 0..3 {
            let (_, complete) = vad.feed(&[5000; 160]);
            assert!(!complete);
        }
        assert!(vad.in_speech());
        // 침묵 5 프레임 → utterance 완료
        let mut complete = false;
        for _ in 0..5 {
            let (_, c) = vad.feed(&[0; 160]);
            complete = c;
        }
        assert!(complete);
        assert!(!vad.in_speech());
    }

    #[test]
    fn dictate_feeds_pcm_and_detects_complete() {
        let engine = FakeEngine;
        let mut d = Dictate::new(&engine, "test-stt");
        assert_eq!(d.state(), DictateState::Idle);

        // 음성 3 프레임 공급
        for _ in 0..3 {
            assert!(d.feed_pcm(&[5000; 160]).is_none());
        }
        assert_eq!(d.state(), DictateState::Listening);

        // 침묵 5 프레임 → utterance 완료
        let mut completed = false;
        for _ in 0..5 {
            if let Some(len) = d.feed_pcm(&[0; 160]) {
                assert_eq!(len, 3 * 160 + 5 * 160);
                completed = true;
            }
        }
        assert!(completed);
        assert_eq!(d.state(), DictateState::Transcribing);
    }

    #[tokio::test]
    async fn transcribe_returns_result() {
        let engine = FakeEngine;
        let mut d = Dictate::new(&engine, "test-stt");
        let result = d.transcribe(&[0; 160]).await.unwrap();
        assert_eq!(result.text, "transcribed text");
        assert_eq!(result.engine, "test-stt");
        assert_eq!(d.state(), DictateState::Idle);
    }
}
