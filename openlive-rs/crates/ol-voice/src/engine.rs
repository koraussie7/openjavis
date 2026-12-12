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

use crate::chain::{resolve_stt_chain, resolve_tts_chain};
use ol_core::{BoxFut, VoiceFamily};

/// `VoiceEngineProvider` 구현체. 카탈로그와 체인 해결 규칙을 보유한다.
pub struct VoiceEngine {
    catalog: Vec<VoiceFamily>,
}

impl VoiceEngine {
    /// 골든 카탈로그 JSON 을 파싱해 엔진을 만든다.
    pub fn from_json(json: &str) -> Result<Self, serde_json::Error> {
        let families: Vec<VoiceFamily> = serde_json::from_str(json)?;
        Ok(Self { catalog: families })
    }

    /// 카탈로그를 직접 주입해 엔진을 만든다.
    pub fn from_catalog(catalog: Vec<VoiceFamily>) -> Self {
        Self { catalog }
    }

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
        Self { catalog: Vec::new() }
    }
}

impl ol_core::VoiceEngineProvider for VoiceEngine {
    fn catalog(&self) -> BoxFut<'_, Vec<VoiceFamily>> {
        Box::pin(async { self.catalog.clone() })
    }

    /// 한 엔진으로 TTS 합성. 실제 오디오 생성은 호출측 콜백이 담당하므로
    /// 여기서는 엔진 존재 여부만 확인하고, 합성은 스텁(기본 구현)으로 둔다.
    ///
    /// 실제 구현은 호출측이 `synthesize` 결과를 받아 오디오 드라이버와 연결한다.
    fn synthesize(
        &self,
        engine: &str,
        _text: &str,
        _voice: Option<&str>,
    ) -> BoxFut<'_, Result<Vec<u8>, String>> {
        let engine = engine.to_string();
        let available = self.catalog.iter().any(|f| {
            f.variants.iter().any(|v| v.id == engine && v.runnable && v.installed)
        });
        Box::pin(async move {
            if available {
                Ok(Vec::new()) // 실제 오디오는 호출측이 생성
            } else {
                Err(format!("TTS 엔진 준비 안 됨: {engine}"))
            }
        })
    }

    /// 한 엔진으로 STT 전사. 실제 오디오 읽기는 호출측이 담당.
    fn transcribe(&self, _engine: &str, _audio: &[u8]) -> BoxFut<'_, Result<String, String>> {
        Box::pin(async { Ok(String::new()) }) // 실제 전사는 호출측이 수행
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
}
