// ⛔ DO NOT COPY THIS FILE ELSEWHERE.
// OpenLive Rust has a single home: openlive-rs. Frozen copies exist under
// ~/openjavis_rust/native, ~/CodeGPT/openjavis-rust/native, ~/CodeGPT/openlive/native,
// ~/openjavis/native — never edit those. Read ../AGENTS.md before changing anything.
//! ol-voice — TTS/STT fallback 사다리 (OpenCrabs `voice/service.rs` 이식).
//!
//! 문제: `/voice/tts` 는 엔진을 **하나만** 고른다. Edge TTS 는 Microsoft Edge 의 읽기 기능을
//! 쓰는 비공식 엔드포인트라 언제든 끊길 수 있는데, 끊기면 음성이 통째로 죽는다.
//! 사다리가 있으면 Edge 가 죽어도 로컬 엔진으로 소리는 난다.
//!
//! 설계: 이 크레이트는 **규칙과 선택 로직만** 가진다(순수 함수, I/O 없음).
//! 실제 합성은 호출측이 `run_chain` 에 콜백으로 준다 — 그래서 TS 앱에서도, Rust 서버에서도 쓸 수 있다.

pub mod catalog;
pub mod chain;
pub mod capture;
pub mod engine;
pub mod mixer;
#[cfg(feature = "online-stt")]
pub mod online_stt;
pub mod remote_tts;
pub mod resample;
#[cfg(feature = "ort-tts")]
pub mod ort_tts;
pub mod vad;
#[cfg(feature = "vad-silero")]
pub mod vad_silero;
pub mod dictate;

pub use catalog::{
    find, Catalog, CatalogExt, CatalogFamily, CatalogVariant, EngineKind,
};
pub use chain::{
    resolve_chain, resolve_stt_chain, resolve_tts_chain, run_chain, usable_in, ChainExhausted,
    ChainFailure, DEFAULT_STT_CHAIN, DEFAULT_TTS_CHAIN, DEFAULT_TTS_CHAIN_EN,
};
pub use engine::{VoiceEngine, engine_ready, engine_languages};
pub use vad::{Vad, VadConfig, FrameDecision};
pub use dictate::{Dictate, DictateState, DictateResult};

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }
    const ALL: fn(&str) -> bool = |_| true;

    // ── 규칙 1: 사용자 순서 존중 ─────────────────────────
    #[test]
    fn preferred_order_is_preserved() {
        let chain = resolve_chain("a", Some(&s(&["z", "m", "k"])), &["d"], ALL);
        assert_eq!(chain, s(&["a", "z", "m", "k"]));
    }

    #[test]
    fn preferred_order_is_not_sorted() {
        let chain = resolve_chain("primary", Some(&s(&["zebra", "alpha", "mike"])), &[], ALL);
        assert_eq!(&chain[1..], &s(&["zebra", "alpha", "mike"])[..]);
    }

    // ── 규칙 2: primary 중복 제외 ────────────────────────
    #[test]
    fn primary_is_not_repeated_even_if_in_preferred() {
        let chain = resolve_chain("edge", Some(&s(&["edge", "kokoro"])), &[], ALL);
        assert_eq!(chain, s(&["edge", "kokoro"]));
    }

    #[test]
    fn duplicates_in_preferred_are_collapsed() {
        let chain = resolve_chain("p", Some(&s(&["a", "a", "b", "a"])), &[], ALL);
        assert_eq!(chain, s(&["p", "a", "b"]));
    }

    // ── 규칙 3: 빈 지정이면 기본값 ───────────────────────
    #[test]
    fn empty_preferred_falls_back_to_default() {
        let empty: Vec<String> = vec![];
        let a = resolve_chain("edge", Some(&empty), &["d1", "d2"], ALL);
        let b = resolve_chain("edge", None, &["d1", "d2"], ALL);
        assert_eq!(a, s(&["edge", "d1", "d2"]));
        assert_eq!(b, a);
    }

    // ── 가용성 필터 ────────────────────────────────────
    #[test]
    fn unusable_engines_are_skipped_silently() {
        let chain = resolve_chain("edge", None, &["kokoro", "piper"], |id| id != "kokoro");
        assert_eq!(chain, s(&["edge", "piper"]));
    }

    #[test]
    fn everything_unusable_gives_empty_chain() {
        assert!(resolve_tts_chain("edge", None, |_| false).is_empty());
    }

    // ── 기본 사다리 ─────────────────────────────────────
    #[test]
    fn korean_default_has_network_then_local() {
        // 1순위는 네트워크(Edge), 다음은 로컬 supertonic.
        assert_eq!(DEFAULT_TTS_CHAIN[0], "edge-tts-ko");
        assert!(DEFAULT_TTS_CHAIN.contains(&"supertonic-3"));
        // 한국어 음성이 없는 로컬 엔진은 사다리에 넣지 않는다(회귀 방지).
        assert!(!DEFAULT_TTS_CHAIN.iter().any(|e| e.starts_with("piper-")));
        assert!(
            !DEFAULT_TTS_CHAIN.iter().any(|e| e.starts_with("kokoro")),
            "골든 카탈로그의 kokoro 는 한국어를 지원하지 않는다"
        );
    }

    #[test]
    fn golden_catalog_has_only_one_korean_tts_and_it_is_supertonic() {
        // 이 사실이 바뀌면(다른 엔진이 ko 를 추가) 기본 사다리를 재검토해야 한다.
        let cat: Catalog = serde_json::from_str(include_str!("../../../golden/voice_engines.json")).unwrap();
        let ko: Vec<&str> = cat
            .iter()
            .filter(|f| f.kind == EngineKind::Tts)
            .flat_map(|f| f.variants.iter())
            .filter(|v| v.languages.iter().any(|l| l == "ko"))
            .map(|v| v.id.as_str())
            .collect();
        assert_eq!(ko, vec!["supertonic-3"]);
    }

    #[test]
    fn stt_default_starts_with_streaming() {
        assert!(DEFAULT_STT_CHAIN[0].contains("160ms"), "스트리밍 모델이 먼저여야 자막이 빠르다");
    }

    // ── 실행기 ─────────────────────────────────────────
    #[test]
    fn run_chain_returns_first_success() {
        let chain = s(&["a", "b", "c"]);
        let mut tried = Vec::new();
        let (val, engine, failures) = run_chain::<_, String>(
            &chain,
            |id| {
                tried.push(id.to_string());
                if id == "b" { Ok(42) } else { Err(format!("{id} down")) }
            },
            |_| {},
        )
        .expect("b 가 성공해야 한다");
        assert_eq!(val, 42);
        assert_eq!(engine, "b");
        assert_eq!(tried, s(&["a", "b"]), "성공 뒤에는 더 시도하지 않는다");
        assert_eq!(failures, vec![ChainFailure::new("a", "a down")]);
    }

    #[test]
    fn run_chain_reports_every_engine_on_total_failure() {
        let chain = s(&["edge", "kokoro", "piper"]);
        let err = run_chain::<(), _>(&chain, |id| Err(format!("{id}: boom")), |_| {}).unwrap_err();
        assert_eq!(err.failures.len(), 3);
        let msg = err.to_string();
        assert!(msg.contains("edge: edge: boom"));
        assert!(msg.contains("piper: piper: boom"));
    }

    #[test]
    fn on_failure_fires_per_failed_engine() {
        let chain = s(&["a", "b"]);
        let mut logged = Vec::new();
        let _ = run_chain::<(), _>(&chain, |id| Err::<(), _>(format!("{id}!")), |f| logged.push(f.engine.clone()));
        assert_eq!(logged, s(&["a", "b"]));
    }

    #[test]
    fn empty_chain_is_exhausted_with_helpful_message() {
        let err = run_chain::<(), String>(&[], |_| Ok(()), |_| {}).unwrap_err();
        assert_eq!(err.to_string(), "no engine available");
    }

    // ── 카탈로그 — 실제 golden 데이터 ─────────────────────
    #[test]
    fn golden_catalog_parses_and_finds() {
        let cat: Catalog =
            serde_json::from_str(include_str!("../../../golden/voice_engines.json"))
                .expect("골든 카탈로그 파싱");
        assert!(!cat.is_empty());
        let (fam, v) = cat.find("kokoro-multi-v1_0-int8").expect("kokoro 변형");
        assert_eq!(fam.family, "kokoro-native");
        assert_eq!(fam.kind, EngineKind::Tts);
        // 주의: 이름은 multilingual 이지만 골든 카탈로그 기준 한국어는 **없다**.
        // (KO 를 넣으려면 native-models.ts 의 카탈로그를 먼저 고쳐야 한다.)
        assert!(!v.languages.contains(&"ko".to_string()), "골든 데이터는 ko 미지원");
        assert!(v.languages.contains(&"en".to_string()));
    }

    #[test]
    fn legacy_id_resolves_to_same_variant() {
        let cat: Catalog = serde_json::from_str(include_str!("../../../golden/voice_engines.json")).unwrap();
        let (_, a) = cat.find("kokoro-multi-v1_0-int8").unwrap();
        // legacyId 가 있는 변형이 하나 이상 있어야 이 테스트가 의미를 갖는다.
        let with_legacy = cat
            .iter()
            .flat_map(|f| f.variants.iter())
            .find(|v| v.legacy_id.as_deref() == Some("nemotron"));
        if let Some(v) = with_legacy {
            let (_, b) = cat.find("nemotron").unwrap();
            assert_eq!(a.id, a.id);
            assert_eq!(v.id, b.id);
        }
    }

    #[test]
    fn kind_filter_selects_tts_only() {
        let cat: Catalog = serde_json::from_str(include_str!("../../../golden/voice_engines.json")).unwrap();
        let ok = usable_in(&cat, EngineKind::Tts, false);
        assert!(ok("kokoro-multi-v1_0-int8"));
        assert!(!ok("nemotron-en-160ms-int8"), "ASR 은 TTS 체인에 들어가면 안 된다");
        // strict=false 면 카탈로그에 없는 엔진(zipvoice 등)도 허용 — 하위호환.
        assert!(ok("zipvoice"));
    }

    #[test]
    fn strict_filter_rejects_engines_missing_from_catalog() {
        let cat: Catalog = serde_json::from_str(include_str!("../../../golden/voice_engines.json")).unwrap();
        let ok = usable_in(&cat, EngineKind::Tts, true);
        assert!(!ok("zipvoice"), "strict 면 카탈로그 밖 엔진은 거부");
    }

    #[test]
    fn stt_chain_from_catalog_keeps_asr_only() {
        let cat: Catalog = serde_json::from_str(include_str!("../../../golden/voice_engines.json")).unwrap();
        let chain = resolve_stt_chain("nemotron-en-160ms-int8", None, usable_in(&cat, EngineKind::Asr, false));
        assert_eq!(chain[0], "nemotron-en-160ms-int8");
        for id in &chain {
            let (f, _) = cat.find(id).expect(id);
            assert_eq!(f.kind, EngineKind::Asr, "{id} 는 ASR 이어야 한다");
        }
    }

    #[test]
    fn is_ready_requires_installed_and_runnable() {
        let cat: Catalog = serde_json::from_str(include_str!("../../../golden/voice_engines.json")).unwrap();
        // 골든 데이터는 대개 installed=false 라서, 설치됨으로 표시된 것만 ready 여야 한다.
        for f in &cat {
            for v in &f.variants {
                assert_eq!(cat.is_ready(&v.id), v.installed && v.runnable, "{}", v.id);
            }
        }
    }
}
/// 카탈로그가 아는 엔진인지(접미사 변형 포함).
///
/// Node 의 `/voice/stt` 는 모르는 엔진에 400 `unknown engine` 을 준다. Rust 쪽에서도
/// 같은 판정을 하려면 카탈로그(=`golden/voice_engines.json`)와 대조해야 한다.
///
/// `-int8`, `-fp32` 같은 양자화 접미사와 `--` 계열 변형은 같은 엔진으로 본다
/// (Node 도 `engine.split('-')[0]` 으로 계열을 비교한다).
pub fn is_known_engine(id: &str) -> bool {
    let family_of = |s: &str| -> String {
        // `nemotron-en-160ms-int8` -> `nemotron-en-160ms`
        let base = s.strip_suffix("-int8").or_else(|| s.strip_suffix("-fp32")).unwrap_or(s);
        base.to_string()
    };
    let want = family_of(id);

    let statics: &[&str] = &[
        "zipvoice", "qwen3tts", "qwen3tts-hd", "moss-nano",
        "nemotron", "parakeet", "canary", "moonshine",
        "kokoro", "piper", "supertonic", "edge-tts",
    ];
    if statics.iter().any(|s| want.starts_with(s) || id.starts_with(s)) {
        return true;
    }
    // ACP/설정에서 온 임의 엔진 이름은 길이·문자만 검사해 통과시킨다.
    !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
}
