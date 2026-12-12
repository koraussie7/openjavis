// ⛔ OpenLive Rust 단일 거처: openlive-rs. 이 파일을 다른 저장소·폴더에 복사하지 마라.
//! TTS/STT fallback 사다리 — `issues/opencrabs-moltis-integration.md` §2-1.
//!
//! 이식 출처: OpenCrabs `src/channels/voice/service.rs` 의
//! `resolve_tts_fallback_chain` / `resolve_stt_fallback_chain`.
//! 그쪽 테스트(`tts_fallback_chain_test.rs`, `stt_fallback_chain_test.rs`)가 규칙을
//! 세 개로 못박고 있어 **그대로** 따른다:
//!
//! 1. 사용자가 정한 순서를 존중한다(정렬하지 않는다).
//! 2. primary 는 자기 자신의 fallback 에서 제외한다(같은 엔진 두 번 시도 금지).
//! 3. 지정이 비면 기본 우선순위를 쓴다.
//!
//! 쌍둥이 구현: OpenJavis `services/agent/src/voice/chain.ts`(같은 규칙 1/2/3).
//! **기본 체인은 의도적으로 다르다** —
//!   여기(Rust, 카탈로그): edge-tts-ko → supertonic-3
//!   TS(agent-native):    zipvoice → qwen3tts → qwen3tts-hd → moss-nano
//! 한쪽만 바꾸면 상대 테스트의 "드리프트 감지"가 실패한다.
//!
//! 이 모듈은 **순수 함수만** 둔다 — 네트워크·파일·프로세스 접근 없음.
//! 실제 합성은 호출측(TS 앱 `voice/chain.ts` 또는 ol-server)이 `run_chain` 에 콜백을 준다.

use crate::catalog::{Catalog, CatalogExt, EngineKind};

/// 한국어 TTS 기본 사다리 — **실제 설치돼 있을 때** 이 순서로 시도한다(네트워크 → 로컬).
///
/// 정정 1: `kokoro-multi-v1_0-int8` 은 이름이 "multilingual" 이지만
/// `golden/voice_engines.json` 의 `languages` 는 `[en, es, fr, hi, it, pt, zh]` — **한국어 없음**.
/// (TS 의 `KOKORO_V1_VOICES` 상수에는 한국어 화자가 있으나, 골든 카탈로그가 기준이다.)
///
/// 정정 2: `edge-tts-ko` 는 **골든 카탈로그에 없다**(`native-models.ts` 에만 있고
/// Edge 는 로컬 파일이 없어 카탈로그에서 빠진다). 그래도 사다리에는 둔다 —
/// `usable_in(.., strict=false)` 이면 허용되고, strict 면 자동으로 걸러진다.
///
/// 정정 3: 로컬 piper 는 한국어 음성이 없다(en/es/fr/de/it/pt/hi/zh/uk/ru).
pub const DEFAULT_TTS_CHAIN: &[&str] = &["edge-tts-ko", "supertonic-3"];

/// 영어 TTS 기본 사다리 — 한국어만 쓰지 않으므로 en 전용 로컬 모델을 둔다.
pub const DEFAULT_TTS_CHAIN_EN: &[&str] = &[
    "edge-tts-ko",
    "kokoro-en-v0_19-int8",
    "piper-en_US-lessac-medium-int8",
    "pocket-int8",
];

/// STT 기본 사다리 — 빠른 스트리밍 → 정확도 높은 배치.
///
/// 스트리밍은 사용자가 말하는 동안 자막이 필요하고, 실패하면 배치 모델로 넘어간다.
pub const DEFAULT_STT_CHAIN: &[&str] = &[
    "nemotron-en-160ms-int8",
    "parakeet-0.6b-v2-int8",
    "canary-180m-flash-int8",
    "moonshine-base-en-int8",
];

/// 한 엔진이 실패했을 때 기록. 로그·텔레메트리에 그대로 쓴다.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChainFailure {
    pub engine: String,
    pub error: String,
}

impl ChainFailure {
    pub fn new(engine: impl Into<String>, error: impl Into<String>) -> Self {
        Self { engine: engine.into(), error: error.into() }
    }
}

/// `run_chain` 이 모두 실패했을 때. "무엇을 다 시도했는지"를 남긴다.
///
/// 이 정보가 없으면 나중에 "왜 음성이 안 나오지"를 추적할 수 없다(원본 주석).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChainExhausted {
    pub failures: Vec<ChainFailure>,
}

impl std::fmt::Display for ChainExhausted {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.failures.is_empty() {
            return write!(f, "no engine available");
        }
        let tried = self
            .failures
            .iter()
            .map(|x| format!("{}: {}", x.engine, x.error))
            .collect::<Vec<_>>()
            .join("; ");
        write!(f, "all engines failed — {tried}")
    }
}

impl std::error::Error for ChainExhausted {}

/// 시도할 엔진 순서를 만든다. 첫 항목이 primary.
///
/// * `preferred` 가 `Some(&[])` 이거나 `None` 이면 `default` 를 쓴다(규칙 3).
/// * `is_usable` 이 false 인 엔진은 **조용히 건너뛴다**(설치 안 됨/네트워크 없음).
pub fn resolve_chain(
    primary: &str,
    preferred: Option<&[String]>,
    default: &[&str],
    is_usable: impl Fn(&str) -> bool,
) -> Vec<String> {
    let order: Vec<String> = match preferred {
        Some(p) if !p.is_empty() => p.to_vec(),
        _ => default.iter().map(|s| (*s).to_string()).collect(),
    };
    let mut seen: std::collections::BTreeSet<String> = Default::default();
    let mut chain = Vec::new();
    for id in std::iter::once(primary.to_string()).chain(order) {
        // 규칙 2: primary 는 두 번 나오지 않는다. 그리고 중복도 허용하지 않는다.
        if !seen.insert(id.clone()) {
            continue;
        }
        if !is_usable(&id) {
            continue;
        }
        chain.push(id);
    }
    chain
}

/// TTS 사다리 — 기본 순서를 쓰는 편의 함수.
pub fn resolve_tts_chain(
    primary: &str,
    preferred: Option<&[String]>,
    is_usable: impl Fn(&str) -> bool,
) -> Vec<String> {
    resolve_chain(primary, preferred, DEFAULT_TTS_CHAIN, is_usable)
}

/// STT 사다리(문서 §2-1 의 `resolve_stt_fallback_chain` 등가물).
pub fn resolve_stt_chain(
    primary: &str,
    preferred: Option<&[String]>,
    is_usable: impl Fn(&str) -> bool,
) -> Vec<String> {
    resolve_chain(primary, preferred, DEFAULT_STT_CHAIN, is_usable)
}

/// 사다리를 앞에서부터 시도하고, 첫 성공을 돌려준다.
///
/// 실패는 `on_failure` 로 즉시 통보된다(로그/텔레메트리). 모두 실패하면
/// [`ChainExhausted`] 를 반환하며, 메시지에 시도한 엔진과 에러가 전부 담긴다.
pub fn run_chain<T, E: std::fmt::Display>(
    chain: &[String],
    mut attempt: impl FnMut(&str) -> Result<T, E>,
    mut on_failure: impl FnMut(&ChainFailure),
) -> Result<(T, String, Vec<ChainFailure>), ChainExhausted> {
    let mut failures = Vec::new();
    for engine in chain {
        match attempt(engine) {
            Ok(value) => return Ok((value, engine.clone(), failures)),
            Err(e) => {
                let f = ChainFailure::new(engine.clone(), e.to_string());
                on_failure(&f);
                failures.push(f);
            }
        }
    }
    Err(ChainExhausted { failures })
}

/// 카탈로그에서 `kind` 에 해당하는 엔진만 통과시키는 `is_usable` 생성 헬퍼.
///
/// `strict = false` 면 **카탈로그에 없는 엔진**(예: `zipvoice` 처럼 클로닝 전용이거나
/// 아직 카탈로그에 안 실린 것)도 허용한다. 기본은 `false`(하위호환).
pub fn usable_in<'a>(catalog: &'a Catalog, kind: EngineKind, strict: bool) -> impl Fn(&str) -> bool + 'a {
    move |id: &str| match catalog.find(id) {
        Some((family, _)) => family.kind == kind,
        None => !strict,
    }
}
